//! Servidor HTTP mínimo (std, sin framework) para la PWA de pairing.
//! - Bind solo a IP privada/loopback (configurable; default LAN).
//! - Clientes con IP pública rechazados. Host no-IP rechazado
//!   (anti DNS-rebinding). Sin CORS. Headers seguros. Logs sin
//!   query/body/Authorization: ningún token toca el log.

use crate::{is_private_ip, now_secs, pwa, ClaimOutcome, PairError, PairingService, DEFAULT_PORT};
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct ServerConfig {
    pub bind_ip: IpAddr,
    pub port: u16,
}

impl ServerConfig {
    /// Default: IP LAN detectada (o loopback si no hay LAN privada).
    pub fn lan_default() -> Self {
        let ip = crate::detect_lan_ip()
            .map(IpAddr::V4)
            .unwrap_or(IpAddr::V4(Ipv4Addr::LOCALHOST));
        Self {
            bind_ip: ip,
            port: DEFAULT_PORT,
        }
    }
}

pub struct PairingServer {
    pub addr: SocketAddr,
    pub service: Arc<PairingService>,
    stop: Arc<AtomicBool>,
    handle: Option<std::thread::JoinHandle<()>>,
    logs: Arc<std::sync::Mutex<Vec<String>>>,
}

impl PairingServer {
    pub fn start(
        config: ServerConfig,
        service: Arc<PairingService>,
    ) -> std::io::Result<PairingServer> {
        if !is_private_ip(config.bind_ip) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "bind a IP pública rechazado: solo LAN/Tailscale/loopback",
            ));
        }
        let listener = TcpListener::bind((config.bind_ip, config.port))?;
        listener.set_nonblocking(true)?;
        let addr = listener.local_addr()?;
        let stop = Arc::new(AtomicBool::new(false));
        let logs = Arc::new(std::sync::Mutex::new(Vec::new()));
        let (stop2, logs2, svc) = (stop.clone(), logs.clone(), service.clone());
        let handle = std::thread::spawn(move || {
            while !stop2.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((stream, peer)) => {
                        let (svc, logs) = (svc.clone(), logs2.clone());
                        std::thread::spawn(move || handle_conn(stream, peer, svc, logs));
                    }
                    Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(30));
                    }
                    Err(_) => break,
                }
            }
        });
        Ok(PairingServer {
            addr,
            service,
            stop,
            handle: Some(handle),
            logs,
        })
    }

    pub fn base_url(&self) -> String {
        format!("http://{}", self.addr)
    }

    pub fn http_logs(&self) -> Vec<String> {
        self.logs.lock().unwrap().clone()
    }

    pub fn shutdown(mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

fn handle_conn(
    mut stream: TcpStream,
    peer: SocketAddr,
    svc: Arc<PairingService>,
    logs: Arc<std::sync::Mutex<Vec<String>>>,
) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));
    let mut buf = Vec::with_capacity(8192);
    let mut chunk = [0u8; 4096];
    // Leer hasta fin de headers; luego body según Content-Length (tope 8 KB).
    let header_end = loop {
        if buf.len() > 16384 {
            return respond(&mut stream, 431, "text/plain", b"headers too large", &logs, peer, "-", "-");
        }
        match stream.read(&mut chunk) {
            Ok(0) => return,
            Ok(n) => {
                buf.extend_from_slice(&chunk[..n]);
                if let Some(pos) = find(&buf, b"\r\n\r\n") {
                    break pos + 4;
                }
            }
            Err(_) => return,
        }
    };
    let head = String::from_utf8_lossy(&buf[..header_end]).to_string();
    let mut lines = head.lines();
    let request_line = lines.next().unwrap_or("");
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("").to_string();
    let target = parts.next().unwrap_or("/").to_string();
    let (path, query) = match target.split_once('?') {
        Some((p, q)) => (p.to_string(), q.to_string()),
        None => (target.clone(), String::new()),
    };
    let mut host = String::new();
    let mut auth = String::new();
    let mut content_length = 0usize;
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            match k.trim().to_ascii_lowercase().as_str() {
                "host" => host = v.trim().to_string(),
                "authorization" => auth = v.trim().to_string(),
                "content-length" => content_length = v.trim().parse().unwrap_or(0),
                _ => {}
            }
        }
    }
    if content_length > 8192 {
        return respond(&mut stream, 413, "text/plain", b"body too large", &logs, peer, &method, &path);
    }
    let mut body = buf[header_end..].to_vec();
    while body.len() < content_length {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => body.extend_from_slice(&chunk[..n]),
            Err(_) => break,
        }
    }
    body.truncate(content_length);

    // Cliente solo desde red privada (LAN/Tailscale/loopback).
    if !is_private_ip(peer.ip()) {
        return respond(&mut stream, 403, "text/plain", b"forbidden network", &logs, peer, &method, &path);
    }
    // Anti DNS-rebinding: Host debe ser IP privada o localhost.
    let host_port = host.rsplit(':').next().unwrap_or("");
    let host_name = host.strip_suffix(&format!(":{host_port}")).unwrap_or(&host);
    let host_ok = host_name == "localhost"
        || host_name
            .trim_matches(|c| c == '[' || c == ']')
            .parse::<IpAddr>()
            .map(is_private_ip)
            .unwrap_or(false);
    if !host_ok {
        return respond(&mut stream, 403, "text/plain", b"bad host", &logs, peer, &method, &path);
    }

    let now = now_secs();
    let (status, ctype, payload): (u16, &str, Vec<u8>) = route(
        &method, &path, &query, &body, &auth, peer.ip(), now, &svc,
    );
    respond(&mut stream, status, ctype, &payload, &logs, peer, &method, &path);
}

fn route(
    method: &str,
    path: &str,
    query: &str,
    body: &[u8],
    auth: &str,
    ip: IpAddr,
    now: u64,
    svc: &PairingService,
) -> (u16, &'static str, Vec<u8>) {
    let json = |status: u16, v: serde_json::Value| {
        (status, "application/json", v.to_string().into_bytes())
    };
    let err = |status: u16, msg: &str| json(status, serde_json::json!({"error": msg}));
    match (method, path) {
        ("GET", "/") | ("GET", "/pair") => (200, "text/html; charset=utf-8", pwa::INDEX_HTML.into()),
        ("GET", "/app.css") => (200, "text/css", pwa::APP_CSS.into()),
        ("GET", "/app.js") => (200, "text/javascript", pwa::APP_JS.into()),
        ("GET", "/manifest.webmanifest") => (200, "application/manifest+json", pwa::MANIFEST.into()),
        ("GET", "/sw.js") => (200, "text/javascript", pwa::SW_JS.into()),
        ("GET", "/icon.svg") => (200, "image/svg+xml", pwa::ICON_SVG.into()),
        ("GET", "/api/ping") => json(200, serde_json::json!({"ok": true})),
        ("POST", "/api/pair/request") => {
            let v: serde_json::Value = match serde_json::from_slice(body) {
                Ok(v) => v,
                Err(_) => return err(400, "json inválido"),
            };
            let token = v.get("token").and_then(|t| t.as_str()).unwrap_or("");
            let name = v.get("device_name").and_then(|t| t.as_str()).unwrap_or("");
            if token.is_empty() || token.len() > 128 {
                return err(400, "token inválido");
            }
            match svc.request_pair(now, ip, token, name) {
                Ok((request_id, claim)) => {
                    json(202, serde_json::json!({"request_id": request_id, "claim": claim, "status": "pending_approval"}))
                }
                Err(PairError::RateLimited) => err(429, "demasiados intentos, espera un minuto"),
                Err(PairError::ExpiredToken) => err(410, "código expirado"),
                Err(_) => err(401, "código inválido o ya usado"),
            }
        }
        ("GET", "/api/pair/status") => {
            let params: std::collections::HashMap<&str, &str> = query
                .split('&')
                .filter_map(|kv| kv.split_once('='))
                .collect();
            let request_id = params.get("request_id").copied().unwrap_or("");
            let claim = params.get("claim").copied().unwrap_or("");
            match svc.claim_status(now, request_id, claim) {
                Ok(ClaimOutcome::Pending) => json(200, serde_json::json!({"status": "pending"})),
                Ok(ClaimOutcome::Rejected) => json(200, serde_json::json!({"status": "rejected"})),
                Ok(ClaimOutcome::Approved { session_token, device_id }) => json(
                    200,
                    serde_json::json!({"status": "approved", "session_token": session_token, "device_id": device_id}),
                ),
                Err(PairError::ExpiredRequest) => err(410, "solicitud expirada"),
                Err(_) => err(401, "claim inválido"),
            }
        }
        ("GET", "/api/status") => {
            let token = auth.strip_prefix("Bearer ").unwrap_or("");
            if token.is_empty() {
                return err(401, "sin sesión");
            }
            match svc.validate_session(now, token) {
                Ok(dev) => json(
                    200,
                    serde_json::json!({
                        "hub": "Muse Hub",
                        "status": "ok",
                        "server_time": now,
                        "scope": "status_only",
                        "device": {"device_id": dev.device_id, "device_name": dev.device_name, "paired_at": dev.paired_at}
                    }),
                ),
                Err(PairError::Revoked) => err(401, "sesión revocada"),
                Err(_) => err(401, "sesión inválida"),
            }
        }
        _ => err(404, "no encontrado"),
    }
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

#[allow(clippy::too_many_arguments)]
fn respond(
    stream: &mut TcpStream,
    status: u16,
    ctype: &str,
    body: &[u8],
    logs: &Arc<std::sync::Mutex<Vec<String>>>,
    peer: SocketAddr,
    method: &str,
    path: &str,
) {
    // Log redactado: método + ruta SIN query + status + IP. Nunca
    // tokens, claims, Authorization ni body.
    if let Ok(mut l) = logs.lock() {
        l.push(format!("{method} {path} {status} ip={}", peer.ip()));
        if l.len() > 500 {
            l.drain(0..100);
        }
    }
    let reason = match status {
        200 => "OK",
        202 => "Accepted",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        410 => "Gone",
        413 => "Payload Too Large",
        429 => "Too Many Requests",
        431 => "Request Header Fields Too Large",
        _ => "Error",
    };
    let head = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nX-Frame-Options: DENY\r\nReferrer-Policy: no-referrer\r\nContent-Security-Policy: default-src 'self'; script-src 'self'; style-src 'self'; img-src 'self' data:; connect-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(body);
    let _ = stream.flush();
}
