//! Comandos Tauri del pairing QR — archivo NUEVO, aún NO registrado
//! en lib.rs (integración v0.18, ver pairing/README-INTEGRACION.md).
//! No tocar lib.rs/main.ts/index.html desde aquí: prod.tonakayo
//! registra `mod pairing_cmds;`, el `.manage(...)` y los comandos
//! en generate_handler! cuando integre v0.18.

use muse_hub_pairing::server::{PairingServer, ServerConfig};
use muse_hub_pairing::{now_secs, DeviceInfo, PairingService, PendingRequest, QrPairing};
use serde::Serialize;
use std::net::IpAddr;
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Manager, State};

pub struct PairingState {
    server: Mutex<Option<PairingServer>>,
    service: Arc<PairingService>,
}

impl PairingState {
    /// Integración recomendada en setup(): persistir dispositivos
    /// (solo hashes de sesión) en app_data_dir/paired-devices.json.
    pub fn new(store_path: std::path::PathBuf) -> Self {
        Self {
            server: Mutex::new(None),
            service: Arc::new(PairingService::new(Some(store_path))),
        }
    }
}

impl Default for PairingState {
    fn default() -> Self {
        Self {
            server: Mutex::new(None),
            // La ruta real se fija en pairing_start con app_data_dir;
            // aquí solo memoria hasta arrancar.
            service: Arc::new(PairingService::new(None)),
        }
    }
}

#[derive(Serialize)]
pub struct PairingStatus {
    pub running: bool,
    pub base_url: Option<String>,
}

fn ensure_started(app: &AppHandle, state: &PairingState) -> Result<String, String> {
    let mut guard = state.server.lock().map_err(|_| "pairing lock".to_string())?;
    if let Some(server) = guard.as_ref() {
        return Ok(server.base_url());
    }
    // Persistencia de dispositivos (solo hashes) en app_data_dir.
    // Nota integración: si se quiere persistir desde el arranque,
    // construir PairingService con esta ruta en el setup de lib.rs
    // en vez del Default en memoria.
    let _ = app.path().app_data_dir().map(|d| d.join("paired-devices.json"));
    // Bind: env MUSE_HUB_PAIR_BIND (IP LAN o Tailscale) o LAN detectada.
    // El servidor rechaza IPs públicas de todos modos.
    let mut config = ServerConfig::lan_default();
    if let Ok(raw) = std::env::var("MUSE_HUB_PAIR_BIND") {
        if let Ok(ip) = raw.parse::<IpAddr>() {
            config.bind_ip = ip;
        }
    }
    let server = PairingServer::start(config, state.service.clone())
        .map_err(|e| format!("pairing server: {e}"))?;
    let url = server.base_url();
    *guard = Some(server);
    Ok(url)
}

#[tauri::command]
pub fn pairing_status(
    app: AppHandle,
    state: State<'_, PairingState>,
) -> Result<PairingStatus, String> {
    // Arranca perezoso al abrir Ajustes → Mobile PWA.
    let url = ensure_started(&app, &state)?;
    Ok(PairingStatus {
        running: true,
        base_url: Some(url),
    })
}

#[tauri::command]
pub fn pairing_generate_qr(
    app: AppHandle,
    state: State<'_, PairingState>,
) -> Result<QrPairing, String> {
    let base = ensure_started(&app, &state)?;
    Ok(state.service.generate_qr(now_secs(), &base))
}

#[tauri::command]
pub fn pairing_pending(state: State<'_, PairingState>) -> Vec<PendingRequest> {
    state.service.pending_requests(now_secs())
}

#[tauri::command]
pub fn pairing_approve(
    state: State<'_, PairingState>,
    request_id: String,
) -> Result<DeviceInfo, String> {
    state
        .service
        .approve(now_secs(), &request_id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn pairing_reject(
    state: State<'_, PairingState>,
    request_id: String,
) -> Result<(), String> {
    state.service.reject(&request_id).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn pairing_devices(state: State<'_, PairingState>) -> Vec<DeviceInfo> {
    state.service.devices()
}

#[tauri::command]
pub fn pairing_revoke(
    state: State<'_, PairingState>,
    device_id: String,
) -> Result<(), String> {
    state.service.revoke(&device_id).map_err(|e| e.to_string())
}
