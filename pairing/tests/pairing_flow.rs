use muse_hub_pairing::server::{PairingServer, ServerConfig};
use muse_hub_pairing::{is_private_ip, now_secs, ClaimOutcome, PairError, PairingService};
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, TcpStream};
use std::sync::Arc;

fn start() -> (PairingServer, Arc<PairingService>, String) {
    let svc = Arc::new(PairingService::new(None));
    let server = PairingServer::start(
        ServerConfig {
            bind_ip: IpAddr::V4(Ipv4Addr::LOCALHOST),
            port: 0,
        },
        svc.clone(),
    )
    .unwrap();
    let addr = server.addr.to_string();
    (server, svc, addr)
}

fn http(addr: &str, req: &str) -> (u16, String, String) {
    let mut s = TcpStream::connect(addr).unwrap();
    s.write_all(req.as_bytes()).unwrap();
    let mut out = String::new();
    s.read_to_string(&mut out).unwrap();
    let status: u16 = out.split_whitespace().nth(1).unwrap().parse().unwrap();
    let (head, body) = out.split_once("\r\n\r\n").unwrap();
    (status, head.to_string(), body.to_string())
}

fn post_pair(addr: &str, token: &str) -> (u16, serde_json::Value) {
    let body = serde_json::json!({"token": token, "device_name": "Test Phone"}).to_string();
    let (st, _, resp) = http(
        addr,
        &format!("POST /api/pair/request HTTP/1.1\r\nHost: {addr}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}", body.len()),
    );
    (st, serde_json::from_str(&resp).unwrap_or_default())
}

fn token_of(url: &str) -> String {
    url.split("#t=").nth(1).unwrap().to_string()
}

#[test]
fn full_flow_approve_session_revoke() {
    let (server, svc, addr) = start();
    let qr = svc.generate_qr(now_secs(), &server.base_url());
    assert!(qr.url.contains("/pair#t="));
    assert!(qr.qr_svg.starts_with("<svg"));
    let (st, v) = post_pair(&addr, &token_of(&qr.url));
    assert_eq!(st, 202);
    let (rid, claim) = (
        v["request_id"].as_str().unwrap().to_string(),
        v["claim"].as_str().unwrap().to_string(),
    );
    // Sin aprobación: pending, sin sesión.
    assert_eq!(
        svc.claim_status(now_secs(), &rid, &claim).unwrap(),
        ClaimOutcome::Pending
    );
    let pending = svc.pending_requests(now_secs());
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].device_name, "Test Phone");
    // Aprobar -> sesión válida -> revocar -> muerta.
    let dev = svc.approve(now_secs(), &rid).unwrap();
    let session = match svc.claim_status(now_secs(), &rid, &claim).unwrap() {
        ClaimOutcome::Approved { session_token, .. } => session_token,
        other => panic!("expected approved, got {other:?}"),
    };
    let (st, head, body) = http(
        &addr,
        &format!("GET /api/status HTTP/1.1\r\nHost: {addr}\r\nAuthorization: Bearer {session}\r\n\r\n"),
    );
    assert_eq!(st, 200);
    assert!(body.contains("status_only"));
    assert!(head.contains("Content-Security-Policy"));
    assert!(!head.to_ascii_lowercase().contains("access-control-allow-origin"));
    svc.revoke(&dev.device_id).unwrap();
    assert_eq!(
        svc.validate_session(now_secs(), &session).unwrap_err(),
        PairError::InvalidSession
    );
    let (st, _, _) = http(
        &addr,
        &format!("GET /api/status HTTP/1.1\r\nHost: {addr}\r\nAuthorization: Bearer {session}\r\n\r\n"),
    );
    assert_eq!(st, 401);
    server.shutdown();
}

#[test]
fn token_single_use_and_regenerate_invalidates() {
    let (server, svc, addr) = start();
    let qr1 = svc.generate_qr(now_secs(), &server.base_url());
    let qr2 = svc.generate_qr(now_secs(), &server.base_url());
    // El primero quedó invalidado al regenerar.
    let (st, _) = post_pair(&addr, &token_of(&qr1.url));
    assert_eq!(st, 401);
    // Regenerar tras el intento fallido (que quema el vigente) y usar.
    let qr3 = svc.generate_qr(now_secs(), &server.base_url());
    let _ = qr2;
    let (st, _) = post_pair(&addr, &token_of(&qr3.url));
    assert_eq!(st, 202);
    // Reuso rechazado.
    let (st, _) = post_pair(&addr, &token_of(&qr3.url));
    assert_eq!(st, 401);
    server.shutdown();
}

#[test]
fn expired_token_rejected() {
    let svc = PairingService::new(None);
    let qr = svc.generate_qr(1_000, "http://192.168.1.10:47616");
    let token = token_of(&qr.url);
    // 181 s después: expirado (TTL 180).
    let res = svc.request_pair(
        1_181,
        IpAddr::V4(Ipv4Addr::new(192, 168, 1, 50)),
        &token,
        "Phone",
    );
    assert_eq!(res.unwrap_err(), PairError::ExpiredToken);
}

#[test]
fn rejected_request_gets_no_session() {
    let svc = PairingService::new(None);
    let qr = svc.generate_qr(now_secs(), "http://192.168.1.10:47616");
    let (rid, claim) = svc
        .request_pair(
            now_secs(),
            IpAddr::V4(Ipv4Addr::new(192, 168, 1, 50)),
            &token_of(&qr.url),
            "Phone",
        )
        .unwrap();
    svc.reject(&rid).unwrap();
    assert_eq!(
        svc.claim_status(now_secs(), &rid, &claim).unwrap(),
        ClaimOutcome::Rejected
    );
    assert!(svc.devices().is_empty());
}

#[test]
fn rate_limit_blocks_brute_force() {
    let (server, _svc, addr) = start();
    let mut last = 0;
    for _ in 0..7 {
        last = post_pair(&addr, "token-invalido-de-prueba").0;
    }
    assert_eq!(last, 429);
    server.shutdown();
}

#[test]
fn public_bind_and_public_client_rejected() {
    assert!(!is_private_ip("8.8.8.8".parse().unwrap()));
    assert!(is_private_ip("192.168.1.5".parse().unwrap()));
    assert!(is_private_ip("100.101.102.103".parse().unwrap())); // Tailscale CGNAT
    assert!(is_private_ip("fd7a:115c:a1e0::1".parse().unwrap())); // Tailscale ULA
    let svc = Arc::new(PairingService::new(None));
    let res = PairingServer::start(
        ServerConfig {
            bind_ip: "8.8.8.8".parse().unwrap(),
            port: 0,
        },
        svc,
    );
    assert!(res.is_err());
}

#[test]
fn bad_host_rejected_and_pwa_served() {
    let (server, _svc, addr) = start();
    let (st, _, _) = http(&addr, "GET /pair HTTP/1.1\r\nHost: evil.example.com\r\n\r\n");
    assert_eq!(st, 403);
    let (st, head, body) = http(&addr, &format!("GET /pair HTTP/1.1\r\nHost: {addr}\r\n\r\n"));
    assert_eq!(st, 200);
    assert!(body.contains("Muse Hub"));
    assert!(head.contains("X-Frame-Options: DENY"));
    assert!(head.contains("Referrer-Policy: no-referrer"));
    let (st, _, body) = http(&addr, &format!("GET /manifest.webmanifest HTTP/1.1\r\nHost: {addr}\r\n\r\n"));
    assert_eq!(st, 200);
    assert!(body.contains("standalone"));
    server.shutdown();
}

#[test]
fn persistence_stores_hashes_only() {
    let dir = std::env::temp_dir().join(format!("hub-pair-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("paired-devices.json");
    let session;
    {
        let svc = PairingService::new(Some(path.clone()));
        let qr = svc.generate_qr(now_secs(), "http://192.168.1.10:47616");
        let (rid, claim) = svc
            .request_pair(
                now_secs(),
                IpAddr::V4(Ipv4Addr::new(192, 168, 1, 50)),
                &token_of(&qr.url),
                "Phone",
            )
            .unwrap();
        svc.approve(now_secs(), &rid).unwrap();
        session = match svc.claim_status(now_secs(), &rid, &claim).unwrap() {
            ClaimOutcome::Approved { session_token, .. } => session_token,
            other => panic!("{other:?}"),
        };
    }
    let on_disk = std::fs::read_to_string(&path).unwrap();
    assert!(!on_disk.contains(&session), "session token en claro en disco");
    assert!(on_disk.contains("session_hash_hex"));
    // Recarga: la sesión sigue válida tras reiniciar el Hub.
    let svc2 = PairingService::new(Some(path.clone()));
    assert!(svc2.validate_session(now_secs(), &session).is_ok());
    let _ = std::fs::remove_dir_all(&dir);
}
