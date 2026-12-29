//! Muse Hub — pairing QR (PWA móvil) con servidor local embebido.
//!
//! Alcance mínimo y seguro (hasta auditar): la PWA pareada SOLO puede
//! ver estado/ping del Hub y su propia sesión. Ningún dato de cuentas
//! reales, sesiones de Muse, tokens ni contenido de contenedores pasa
//! por este servidor.
//!
//! Flujo:
//! 1. El Hub genera un token temporal de un solo uso (TTL 3 min). Solo
//!    se guarda su hash SHA-256. El QR lleva la URL con el token en el
//!    fragmento (`#t=...`), que nunca viaja al servidor ni a logs.
//! 2. El celular (misma WiFi o Tailscale) escanea, abre la PWA servida
//!    por este servidor y pide pairing. El token se invalida al usarse.
//! 3. El Hub muestra la solicitud (nombre/IP) y Damian aprueba o
//!    rechaza en la UI. Sin aprobación no hay sesión.
//! 4. Al aprobar se crea una sesión de dispositivo revocable: token
//!    aleatorio, guardado solo como hash, revocación inmediata.
//!
//! Red: bind configurable, por defecto la IP LAN detectada; se rechaza
//! bind a IP pública y cualquier cliente con IP no privada (RFC1918,
//! loopback, CGNAT 100.64/10 de Tailscale, link-local). Nunca internet
//! público. Ver README de integración para firewall de Windows.

pub mod pwa;
pub mod server;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr};
use std::path::PathBuf;
use std::sync::Mutex;

pub const DEFAULT_PORT: u16 = 47616;
pub const TOKEN_TTL_SECS: u64 = 180; // 3 minutos
pub const REQUEST_TTL_SECS: u64 = 300; // solicitud sin aprobar caduca
const MAX_ATTEMPTS_PER_IP_MIN: usize = 5;
const MAX_ATTEMPTS_GLOBAL_MIN: usize = 20;

// ---------- utilidades cripto / encoding (sin tokens en claro en disco) ----------

fn random_token() -> String {
    let mut buf = [0u8; 32];
    getrandom::fill(&mut buf).expect("OS RNG");
    base64url(&buf)
}

fn base64url(data: &[u8]) -> String {
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    for chunk in data.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        if chunk.len() > 1 {
            out.push(T[(n >> 6) as usize & 63] as char);
        }
        if chunk.len() > 2 {
            out.push(T[n as usize & 63] as char);
        }
    }
    out
}

pub fn hash_token(token: &str) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(token.as_bytes());
    h.finalize().into()
}

/// Comparación en tiempo constante sobre hashes de tamaño fijo.
pub fn ct_eq(a: &[u8; 32], b: &[u8; 32]) -> bool {
    let mut diff = 0u8;
    for i in 0..32 {
        diff |= a[i] ^ b[i];
    }
    diff == 0
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(s: &str) -> Option<[u8; 32]> {
    if s.len() != 64 {
        return None;
    }
    let mut out = [0u8; 32];
    for i in 0..32 {
        out[i] = u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(out)
}

/// ¿IP privada/local aceptable como cliente o bind? RFC1918, loopback,
/// CGNAT 100.64.0.0/10 (Tailscale), link-local. Nada público.
pub fn is_private_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let o = v4.octets();
            v4.is_private()
                || v4.is_loopback()
                || v4.is_link_local()
                || (o[0] == 100 && (64..128).contains(&o[1]))
        }
        IpAddr::V6(v6) => {
            v6.is_loopback()
                || (v6.segments()[0] & 0xfe00) == 0xfc00 // ULA fc00::/7 (incl. Tailscale fd7a:)
                || (v6.segments()[0] & 0xffc0) == 0xfe80 // link-local
        }
    }
}

/// Detecta la IP LAN principal sin enviar tráfico (connect UDP ficticio).
pub fn detect_lan_ip() -> Option<Ipv4Addr> {
    let sock = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    sock.connect("8.8.8.8:80").ok()?;
    match sock.local_addr().ok()?.ip() {
        IpAddr::V4(v4) if is_private_ip(IpAddr::V4(v4)) => Some(v4),
        _ => None,
    }
}

// ---------- tipos ----------

#[derive(Debug, Clone, Serialize)]
pub struct QrPairing {
    pub url: String,
    pub expires_at: u64,
    pub qr_svg: String,
    /// Módulos del QR (true = oscuro), sin quiet zone. Para render UI.
    pub qr_modules: Vec<Vec<bool>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PendingRequest {
    pub request_id: String,
    pub device_name: String,
    pub ip: String,
    pub created_at: u64,
    pub expires_at: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct DeviceInfo {
    pub device_id: String,
    pub device_name: String,
    pub ip: String,
    pub paired_at: u64,
    pub last_seen_at: u64,
    pub revoked: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub enum PairError {
    RateLimited,
    InvalidToken,
    ExpiredToken,
    UnknownRequest,
    NotApproved,
    Rejected,
    ExpiredRequest,
    InvalidSession,
    Revoked,
}

impl std::fmt::Display for PairError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for PairError {}

struct PendingToken {
    hash: [u8; 32],
    expires_at: u64,
}

#[derive(PartialEq)]
enum ReqStatus {
    Pending,
    Approved { session_token_once: Option<String> },
    Rejected,
}

struct PairRequest {
    id: String,
    device_name: String,
    ip: IpAddr,
    created_at: u64,
    claim_hash: [u8; 32],
    status: ReqStatus,
    device_id: Option<String>,
}

#[derive(Serialize, Deserialize, Clone)]
struct StoredDevice {
    device_id: String,
    device_name: String,
    ip: String,
    paired_at: u64,
    last_seen_at: u64,
    session_hash_hex: String,
    revoked: bool,
}

#[derive(Default)]
struct Inner {
    pending_token: Option<PendingToken>,
    requests: Vec<PairRequest>,
    devices: Vec<StoredDevice>,
    attempts: HashMap<IpAddr, Vec<u64>>,
    global_attempts: Vec<u64>,
    logs: Vec<String>,
}

pub struct PairingService {
    inner: Mutex<Inner>,
    store_path: Option<PathBuf>,
    pub token_ttl_secs: u64,
}

impl PairingService {
    pub fn new(store_path: Option<PathBuf>) -> Self {
        let mut inner = Inner::default();
        if let Some(path) = &store_path {
            if let Ok(text) = std::fs::read_to_string(path) {
                if let Ok(devices) = serde_json::from_str::<Vec<StoredDevice>>(&text) {
                    inner.devices = devices;
                }
            }
        }
        Self {
            inner: Mutex::new(inner),
            store_path,
            token_ttl_secs: TOKEN_TTL_SECS,
        }
    }

    fn log(inner: &mut Inner, msg: String) {
        // Los logs NUNCA llevan tokens/sesiones: solo eventos + IP.
        inner.logs.push(msg);
        if inner.logs.len() > 500 {
            inner.logs.drain(0..100);
        }
    }

    pub fn logs(&self) -> Vec<String> {
        self.inner.lock().unwrap().logs.clone()
    }

    fn persist(&self, inner: &Inner) {
        if let Some(path) = &self.store_path {
            if let Ok(text) = serde_json::to_string_pretty(&inner.devices) {
                let tmp = path.with_extension("json.tmp");
                if std::fs::write(&tmp, text).is_ok() {
                    let _ = std::fs::rename(&tmp, path);
                }
            }
        }
    }

    /// Genera token + QR. Regenerar invalida el token anterior.
    pub fn generate_qr(&self, now: u64, base_url: &str) -> QrPairing {
        let token = random_token();
        let expires_at = now + self.token_ttl_secs;
        {
            let mut inner = self.inner.lock().unwrap();
            inner.pending_token = Some(PendingToken {
                hash: hash_token(&token),
                expires_at,
            });
            Self::log(&mut inner, format!("qr_generated expires_at={expires_at}"));
        }
        // Token en fragmento: no se envía al servidor ni queda en logs.
        let url = format!("{}/pair#t={}", base_url.trim_end_matches('/'), token);
        let code = qrcode::QrCode::new(url.as_bytes()).expect("qr encode");
        let width = code.width();
        let modules: Vec<Vec<bool>> = code
            .to_colors()
            .chunks(width)
            .map(|row| row.iter().map(|c| *c == qrcode::Color::Dark).collect())
            .collect();
        QrPairing {
            url,
            expires_at,
            qr_svg: qr_svg(&modules),
            qr_modules: modules,
        }
    }

    fn rate_limit(inner: &mut Inner, now: u64, ip: IpAddr) -> Result<(), PairError> {
        inner.global_attempts.retain(|t| now.saturating_sub(*t) < 60);
        let per_ip = inner.attempts.entry(ip).or_default();
        per_ip.retain(|t| now.saturating_sub(*t) < 60);
        if per_ip.len() >= MAX_ATTEMPTS_PER_IP_MIN
            || inner.global_attempts.len() >= MAX_ATTEMPTS_GLOBAL_MIN
        {
            return Err(PairError::RateLimited);
        }
        per_ip.push(now);
        inner.global_attempts.push(now);
        Ok(())
    }

    /// El celular pide pairing. Token de un solo uso: se invalida aquí.
    /// Devuelve (request_id, claim_token) — el claim permite a la PWA
    /// consultar el resultado y recoger la sesión una sola vez.
    pub fn request_pair(
        &self,
        now: u64,
        ip: IpAddr,
        token: &str,
        device_name: &str,
    ) -> Result<(String, String), PairError> {
        let mut inner = self.inner.lock().unwrap();
        Self::rate_limit(&mut inner, now, ip)?;
        let pending = inner.pending_token.take().ok_or(PairError::InvalidToken)?;
        if now > pending.expires_at {
            Self::log(&mut inner, format!("pair_rejected reason=expired ip={ip}"));
            return Err(PairError::ExpiredToken);
        }
        if !ct_eq(&hash_token(token), &pending.hash) {
            // Token quemado también en intento fallido: un solo uso real.
            Self::log(&mut inner, format!("pair_rejected reason=bad_token ip={ip}"));
            return Err(PairError::InvalidToken);
        }
        let name: String = device_name.chars().take(64).collect();
        let name = if name.trim().is_empty() {
            "Dispositivo".to_string()
        } else {
            name.trim().to_string()
        };
        let request_id = base64url(&random_bytes16());
        let claim = random_token();
        inner.requests.retain(|r| now.saturating_sub(r.created_at) < REQUEST_TTL_SECS);
        inner.requests.push(PairRequest {
            id: request_id.clone(),
            device_name: name.clone(),
            ip,
            created_at: now,
            claim_hash: hash_token(&claim),
            status: ReqStatus::Pending,
            device_id: None,
        });
        Self::log(
            &mut inner,
            format!("pair_requested device={name:?} ip={ip} awaiting_approval"),
        );
        Ok((request_id, claim))
    }

    pub fn pending_requests(&self, now: u64) -> Vec<PendingRequest> {
        let inner = self.inner.lock().unwrap();
        inner
            .requests
            .iter()
            .filter(|r| r.status == ReqStatus::Pending)
            .filter(|r| now.saturating_sub(r.created_at) < REQUEST_TTL_SECS)
            .map(|r| PendingRequest {
                request_id: r.id.clone(),
                device_name: r.device_name.clone(),
                ip: r.ip.to_string(),
                created_at: r.created_at,
                expires_at: r.created_at + REQUEST_TTL_SECS,
            })
            .collect()
    }

    /// Damian aprueba en la UI del Hub: crea dispositivo + sesión.
    pub fn approve(&self, now: u64, request_id: &str) -> Result<DeviceInfo, PairError> {
        let mut inner = self.inner.lock().unwrap();
        let idx = inner
            .requests
            .iter()
            .position(|r| r.id == request_id)
            .ok_or(PairError::UnknownRequest)?;
        if now.saturating_sub(inner.requests[idx].created_at) >= REQUEST_TTL_SECS {
            return Err(PairError::ExpiredRequest);
        }
        if inner.requests[idx].status != ReqStatus::Pending {
            return Err(PairError::NotApproved);
        }
        let session = random_token();
        let device_id = base64url(&random_bytes16());
        let device = StoredDevice {
            device_id: device_id.clone(),
            device_name: inner.requests[idx].device_name.clone(),
            ip: inner.requests[idx].ip.to_string(),
            paired_at: now,
            last_seen_at: now,
            session_hash_hex: hex(&hash_token(&session)),
            revoked: false,
        };
        let info = device_info(&device);
        inner.devices.push(device);
        inner.requests[idx].status = ReqStatus::Approved {
            session_token_once: Some(session),
        };
        inner.requests[idx].device_id = Some(device_id);
        Self::log(
            &mut inner,
            format!("pair_approved device={:?} ip={}", info.device_name, info.ip),
        );
        self.persist(&inner);
        Ok(info)
    }

    pub fn reject(&self, request_id: &str) -> Result<(), PairError> {
        let mut inner = self.inner.lock().unwrap();
        let req = inner
            .requests
            .iter_mut()
            .find(|r| r.id == request_id)
            .ok_or(PairError::UnknownRequest)?;
        req.status = ReqStatus::Rejected;
        let (name, ip) = (req.device_name.clone(), req.ip);
        Self::log(&mut inner, format!("pair_rejected_by_hub device={name:?} ip={ip}"));
        Ok(())
    }

    /// La PWA consulta con su claim. Si fue aprobada, la sesión se
    /// entrega UNA sola vez; después el claim ya no sirve.
    pub fn claim_status(
        &self,
        now: u64,
        request_id: &str,
        claim: &str,
    ) -> Result<ClaimOutcome, PairError> {
        let mut inner = self.inner.lock().unwrap();
        let req = inner
            .requests
            .iter_mut()
            .find(|r| r.id == request_id)
            .ok_or(PairError::UnknownRequest)?;
        if !ct_eq(&hash_token(claim), &req.claim_hash) {
            return Err(PairError::InvalidToken);
        }
        match &mut req.status {
            ReqStatus::Pending => {
                if now.saturating_sub(req.created_at) >= REQUEST_TTL_SECS {
                    Err(PairError::ExpiredRequest)
                } else {
                    Ok(ClaimOutcome::Pending)
                }
            }
            ReqStatus::Rejected => Ok(ClaimOutcome::Rejected),
            ReqStatus::Approved { session_token_once } => match session_token_once.take() {
                Some(session) => Ok(ClaimOutcome::Approved {
                    session_token: session,
                    device_id: req.device_id.clone().unwrap_or_default(),
                }),
                None => Err(PairError::InvalidToken), // ya recogida
            },
        }
    }

    pub fn validate_session(&self, now: u64, session_token: &str) -> Result<DeviceInfo, PairError> {
        let mut inner = self.inner.lock().unwrap();
        let hash = hash_token(session_token);
        let mut found: Option<usize> = None;
        for (i, d) in inner.devices.iter().enumerate() {
            if let Some(stored) = unhex(&d.session_hash_hex) {
                if ct_eq(&hash, &stored) {
                    found = Some(i);
                }
            }
        }
        let idx = found.ok_or(PairError::InvalidSession)?;
        if inner.devices[idx].revoked {
            return Err(PairError::Revoked);
        }
        inner.devices[idx].last_seen_at = now;
        let info = device_info(&inner.devices[idx]);
        self.persist(&inner);
        Ok(info)
    }

    pub fn devices(&self) -> Vec<DeviceInfo> {
        self.inner
            .lock()
            .unwrap()
            .devices
            .iter()
            .map(device_info)
            .collect()
    }

    /// Revocación inmediata: la sesión deja de validar al instante.
    pub fn revoke(&self, device_id: &str) -> Result<(), PairError> {
        let mut inner = self.inner.lock().unwrap();
        let dev = inner
            .devices
            .iter_mut()
            .find(|d| d.device_id == device_id)
            .ok_or(PairError::UnknownRequest)?;
        dev.revoked = true;
        // Rotar el hash guardado: ni el token viejo puede revivir.
        dev.session_hash_hex = hex(&hash_token(&random_token()));
        let name = dev.device_name.clone();
        Self::log(&mut inner, format!("device_revoked device={name:?}"));
        self.persist(&inner);
        Ok(())
    }
}

#[derive(Debug, PartialEq)]
pub enum ClaimOutcome {
    Pending,
    Rejected,
    Approved {
        session_token: String,
        device_id: String,
    },
}

fn device_info(d: &StoredDevice) -> DeviceInfo {
    DeviceInfo {
        device_id: d.device_id.clone(),
        device_name: d.device_name.clone(),
        ip: d.ip.clone(),
        paired_at: d.paired_at,
        last_seen_at: d.last_seen_at,
        revoked: d.revoked,
    }
}

fn random_bytes16() -> [u8; 16] {
    let mut buf = [0u8; 16];
    getrandom::fill(&mut buf).expect("OS RNG");
    buf
}

pub fn qr_svg(modules: &[Vec<bool>]) -> String {
    let n = modules.len();
    let quiet = 4usize;
    let size = n + quiet * 2;
    let mut path = String::new();
    for (y, row) in modules.iter().enumerate() {
        for (x, dark) in row.iter().enumerate() {
            if *dark {
                path.push_str(&format!("M{} {}h1v1h-1z", x + quiet, y + quiet));
            }
        }
    }
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {size} {size}\" shape-rendering=\"crispEdges\"><rect width=\"{size}\" height=\"{size}\" fill=\"#fff\"/><path d=\"{path}\" fill=\"#111\"/></svg>"
    )
}

pub fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}
