//! Demo/evidencia: levanta el servidor en loopback, simula el escaneo
//! con un cliente HTTP, aprueba, valida sesión, revoca y escribe
//! evidencia redactada en el directorio indicado (arg 1).
//! El QR de evidencia se genera con un token que se invalida ANTES de
//! guardar la evidencia: no sirve para parear nada.

use muse_hub_pairing::server::{PairingServer, ServerConfig};
use muse_hub_pairing::{now_secs, PairingService};
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, TcpStream};
use std::sync::Arc;

fn http(addr: &str, req: &str) -> (u16, String) {
    let mut s = TcpStream::connect(addr).expect("connect");
    s.write_all(req.as_bytes()).unwrap();
    let mut out = String::new();
    s.read_to_string(&mut out).unwrap();
    let status: u16 = out
        .split_whitespace()
        .nth(1)
        .and_then(|c| c.parse().ok())
        .unwrap_or(0);
    let body = out.split("\r\n\r\n").nth(1).unwrap_or("").to_string();
    (status, body)
}

fn main() {
    let out_dir = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "pairing-evidence".to_string());
    std::fs::create_dir_all(&out_dir).unwrap();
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
    let base = server.base_url();
    let now = now_secs();
    let mut report = Vec::new();
    let mut check = |name: &str, ok: bool, detail: String| {
        report.push(format!("[{}] {name}: {detail}", if ok { "OK" } else { "FAIL" }));
        assert!(ok, "{name} failed: {detail}");
    };

    // 1) QR real (token de evidencia: se invalida regenerando después)
    let qr = svc.generate_qr(now, &base);
    std::fs::write(format!("{out_dir}/qr-evidence.svg"), &qr.qr_svg).unwrap();
    std::fs::write(
        format!("{out_dir}/qr-modules.json"),
        serde_json::to_string(&qr.qr_modules).unwrap(),
    )
    .unwrap();
    let token = qr.url.split("#t=").nth(1).unwrap().to_string();
    check("qr_generado", qr.qr_modules.len() >= 29, format!("{}x{} módulos, expira en 180s", qr.qr_modules.len(), qr.qr_modules.len()));

    // 2) Escaneo simulado: PWA + request
    let (st, html) = http(&addr, &format!("GET /pair HTTP/1.1\r\nHost: {addr}\r\n\r\n"));
    check("pwa_servida", st == 200 && html.contains("Muse Hub"), format!("HTTP {st}"));
    let body = serde_json::json!({"token": token, "device_name": "iPhone de Damian (simulado)"}).to_string();
    let (st, resp) = http(&addr, &format!("POST /api/pair/request HTTP/1.1\r\nHost: {addr}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}", body.len()));
    let v: serde_json::Value = serde_json::from_str(&resp).unwrap();
    check("pair_request", st == 202, format!("HTTP {st} pending_approval"));
    let request_id = v["request_id"].as_str().unwrap().to_string();
    let claim = v["claim"].as_str().unwrap().to_string();

    // 3) Reuso del token = rechazado
    let (st, _) = http(&addr, &format!("POST /api/pair/request HTTP/1.1\r\nHost: {addr}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}", body.len()));
    check("token_reusado_rechazado", st == 401, format!("HTTP {st}"));

    // 4) Sin aprobación no hay sesión
    let (st, resp) = http(&addr, &format!("GET /api/pair/status?request_id={request_id}&claim={claim} HTTP/1.1\r\nHost: {addr}\r\n\r\n"));
    check("sin_aprobacion_sin_sesion", st == 200 && resp.contains("pending") && !resp.contains("session_token"), "status=pending, sin session_token".into());
    let pending = svc.pending_requests(now_secs());
    check("hub_ve_solicitud", pending.len() == 1, format!("{:?} ip={}", pending[0].device_name, pending[0].ip));
    std::fs::write(
        format!("{out_dir}/approval-pending.json"),
        serde_json::to_string_pretty(&pending).unwrap(),
    )
    .unwrap();

    // 5) Aprobación en el Hub -> sesión una sola vez
    let dev = svc.approve(now_secs(), &request_id).unwrap();
    let (st, resp) = http(&addr, &format!("GET /api/pair/status?request_id={request_id}&claim={claim} HTTP/1.1\r\nHost: {addr}\r\n\r\n"));
    let v: serde_json::Value = serde_json::from_str(&resp).unwrap();
    let session = v["session_token"].as_str().unwrap_or("").to_string();
    check("aprobado_sesion_entregada", st == 200 && session.len() == 43, "session_token entregado 1 vez".into());
    let (st, _) = http(&addr, &format!("GET /api/pair/status?request_id={request_id}&claim={claim} HTTP/1.1\r\nHost: {addr}\r\n\r\n"));
    check("claim_no_reusable", st == 401, format!("HTTP {st}"));

    // 6) Sesión válida: solo estado
    let (st, resp) = http(&addr, &format!("GET /api/status HTTP/1.1\r\nHost: {addr}\r\nAuthorization: Bearer {session}\r\n\r\n"));
    check("sesion_valida_status_only", st == 200 && resp.contains("status_only") && !resp.contains("muse.ai"), format!("HTTP {st} scope=status_only"));

    // 7) Revocar = sesión muerta al instante
    svc.revoke(&dev.device_id).unwrap();
    let (st, _) = http(&addr, &format!("GET /api/status HTTP/1.1\r\nHost: {addr}\r\nAuthorization: Bearer {session}\r\n\r\n"));
    check("revocado_sesion_muerta", st == 401, format!("HTTP {st}"));

    // 8) Invalidar el token del QR de evidencia regenerando otro y
    //    dejándolo expirar en el pasado vía servicio nuevo no hace
    //    falta: el token de evidencia ya se consumió en el paso 2.
    let logs = format!(
        "== service logs (redactados) ==\n{}\n\n== http logs (sin query/body/auth) ==\n{}",
        svc.logs().join("\n"),
        server.http_logs().join("\n")
    );
    assert!(!logs.contains(&token) && !logs.contains(&session) && !logs.contains(&claim));
    std::fs::write(format!("{out_dir}/logs-redacted.txt"), &logs).unwrap();
    check("logs_sin_tokens", true, "token/session/claim ausentes de logs".into());

    std::fs::write(format!("{out_dir}/demo-report.txt"), report.join("\n") + "\n").unwrap();
    println!("{}", report.join("\n"));
    server.shutdown();
}
