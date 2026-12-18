//! API HTTP de control, solo en 127.0.0.1.
//!
//! Un asistente en la misma Mac lee `~/.muse-hub/control.json` (permisos
//! 0600) y habla con las pestañas abiertas. El archivo guarda el puerto
//! real y un token bearer que se reutiliza entre arranques. Cerrar una
//! pestaña desde aquí no borra su perfil: el slot sigue ligado al mismo
//! `profile_identifier`.

mod bridge;
mod http;
mod router;

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use http::read_request;
use router::Ctx;

/// Tiempo máximo esperando el callback nativo de `evaluateJavaScript`.
pub const EVAL_TIMEOUT_SECS: u64 = 12;
const PREFERRED_PORT: u16 = 17321;

#[derive(Debug)]
pub enum ControlError {
    NotFound(String),
    BadRequest(String),
    Timeout(String),
    Failed(String),
}

impl ControlError {
    pub fn status(&self) -> u16 {
        match self {
            Self::NotFound(_) => 404,
            Self::BadRequest(_) => 400,
            Self::Timeout(_) => 504,
            Self::Failed(_) => 502,
        }
    }

    pub fn message(&self) -> &str {
        match self {
            Self::NotFound(message)
            | Self::BadRequest(message)
            | Self::Timeout(message)
            | Self::Failed(message) => message,
        }
    }
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct GroupSnapshot {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct TabSnapshot {
    pub slot: u64,
    pub label: String,
    pub url: Option<String>,
    pub zoom: f64,
    pub focused: bool,
    pub name: Option<String>,
    pub group_id: Option<String>,
    pub group_name: Option<String>,
    pub in_view: bool,
}

impl TabSnapshot {
    pub fn basic(
        slot: u64,
        label: impl Into<String>,
        url: Option<String>,
        zoom: f64,
        focused: bool,
    ) -> Self {
        Self {
            slot,
            label: label.into(),
            url,
            zoom,
            focused,
            name: None,
            group_id: None,
            group_name: None,
            in_view: true,
        }
    }
}

pub trait TabControl: Send + Sync {
    fn list_tabs(&self) -> Result<Vec<TabSnapshot>, ControlError>;
    fn open_tabs(
        &self,
        url: &str,
        count: u32,
        slot: Option<u64>,
    ) -> Result<Vec<TabSnapshot>, ControlError>;
    fn refresh_tab(&self, slot: u64) -> Result<(), ControlError>;
    fn close_tab(&self, slot: u64) -> Result<(), ControlError>;
    /// Ejecuta el script ya envuelto y devuelve el JSON crudo del callback.
    fn eval_in_page(&self, slot: u64, javascript: &str) -> Result<String, ControlError>;
    fn groups(&self) -> Result<Vec<GroupSnapshot>, ControlError> {
        Ok(Vec::new())
    }
    fn active_group(&self) -> Result<Option<String>, ControlError> {
        Ok(None)
    }
    fn set_active_group(&self, _group_id: Option<String>) -> Result<(), ControlError> {
        Err(ControlError::BadRequest("Grupos no disponibles.".into()))
    }
    fn create_group(&self, _name: String) -> Result<GroupSnapshot, ControlError> {
        Err(ControlError::BadRequest("Grupos no disponibles.".into()))
    }
    fn rename_group(&self, _id: String, _name: String) -> Result<(), ControlError> {
        Err(ControlError::BadRequest("Grupos no disponibles.".into()))
    }
    fn delete_group(&self, _id: String) -> Result<(), ControlError> {
        Err(ControlError::BadRequest("Grupos no disponibles.".into()))
    }
    fn assign_group(&self, _slot: u64, _group_id: Option<String>) -> Result<(), ControlError> {
        Err(ControlError::BadRequest("Grupos no disponibles.".into()))
    }
    fn rename_tab(&self, _slot: u64, _name: Option<String>) -> Result<(), ControlError> {
        Err(ControlError::BadRequest("Grupos no disponibles.".into()))
    }
    fn split_groups(&self, _count: u32) -> Result<Vec<GroupSnapshot>, ControlError> {
        Err(ControlError::BadRequest("Grupos no disponibles.".into()))
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct ControlFile {
    host: String,
    port: u16,
    token: String,
    pid: u32,
}

pub struct Running {
    pub port: u16,
    pub token_path: PathBuf,
}

pub fn default_control_path() -> Result<PathBuf, String> {
    let home = std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .map_err(|_| "No se encontró el directorio del usuario.".to_string())?;
    Ok(PathBuf::from(home).join(".muse-hub").join("control.json"))
}

pub fn serve(controller: Arc<dyn TabControl>, token_path: PathBuf) -> Result<Running, String> {
    let listener = bind_loopback()?;
    let port = listener
        .local_addr()
        .map_err(|error| error.to_string())?
        .port();
    let addr = listener.local_addr().map_err(|error| error.to_string())?;
    if addr.ip() != std::net::IpAddr::V4(Ipv4Addr::LOCALHOST) {
        return Err("El socket de control no quedó en 127.0.0.1.".into());
    }
    let token = load_or_create_token(&token_path)?;
    write_control_file(
        &token_path,
        &ControlFile {
            host: "127.0.0.1".into(),
            port,
            token: token.clone(),
            pid: std::process::id(),
        },
    )?;
    let path = token_path.clone();
    std::thread::Builder::new()
        .name("muse-hub-control".into())
        .spawn(move || accept_loop(listener, controller, token, port))
        .map_err(|error| format!("No se pudo arrancar la API de control: {error}"))?;
    Ok(Running {
        port,
        token_path: path,
    })
}

fn bind_loopback() -> Result<TcpListener, String> {
    match TcpListener::bind((Ipv4Addr::LOCALHOST, PREFERRED_PORT)) {
        Ok(listener) => Ok(listener),
        Err(_) => TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .map_err(|error| format!("No se pudo abrir 127.0.0.1: {error}")),
    }
}

fn accept_loop(listener: TcpListener, controller: Arc<dyn TabControl>, token: String, port: u16) {
    let gate = Arc::new(Mutex::new(()));
    for connection in listener.incoming() {
        let Ok(stream) = connection else { continue };
        let controller = Arc::clone(&controller);
        let token = token.clone();
        let gate = Arc::clone(&gate);
        let _ = std::thread::Builder::new()
            .name("muse-hub-control-req".into())
            .spawn(move || {
                let _ = handle_connection(stream, controller, &token, port, &gate);
            });
    }
}

fn handle_connection(
    mut stream: TcpStream,
    controller: Arc<dyn TabControl>,
    token: &str,
    port: u16,
    gate: &Mutex<()>,
) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    stream.set_write_timeout(Some(Duration::from_secs(5)))?;
    let response = match read_request(&mut stream) {
        Ok(request) => {
            let _guard = gate.lock().unwrap_or_else(|poison| poison.into_inner());
            let ctx = Ctx {
                token,
                port,
                tabs: controller.as_ref(),
            };
            router::dispatch(&ctx, &request)
        }
        Err(response) => response,
    };
    stream.write_all(&response.to_http())?;
    let _ = stream.flush();
    Ok(())
}

fn load_or_create_token(path: &Path) -> Result<String, String> {
    if let Ok(text) = fs::read_to_string(path) {
        if let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) {
            if let Some(token) = value.get("token").and_then(|token| token.as_str()) {
                if valid_token(token) {
                    return Ok(token.to_string());
                }
            }
        }
    }
    random_token()
}

fn valid_token(token: &str) -> bool {
    token.len() >= 32 && token.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn random_token() -> Result<String, String> {
    let mut bytes = [0u8; 32];
    getrandom::getrandom(&mut bytes)
        .map_err(|error| format!("No hay entropía para el token: {error}"))?;
    Ok(to_hex(&bytes))
}

fn to_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0x0f) as usize] as char);
    }
    out
}

fn write_control_file(path: &Path, file: &ControlFile) -> Result<(), String> {
    let dir = path
        .parent()
        .ok_or_else(|| "Ruta de control inválida.".to_string())?;
    fs::create_dir_all(dir)
        .map_err(|error| format!("No se pudo crear {}: {error}", dir.display()))?;
    set_mode(dir, 0o700)?;
    let tmp = path.with_extension("json.tmp");
    let json = serde_json::to_vec_pretty(file).map_err(|error| error.to_string())?;
    {
        let mut options = OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut handle = options
            .open(&tmp)
            .map_err(|error| format!("No se pudo escribir el token: {error}"))?;
        handle.write_all(&json).map_err(|error| error.to_string())?;
        let _ = handle.sync_all();
    }
    set_mode(&tmp, 0o600)?;
    fs::rename(&tmp, path)
        .map_err(|error| format!("No se pudo guardar {}: {error}", path.display()))?;
    set_mode(path, 0o600)?;
    Ok(())
}

fn set_mode(path: &Path, mode: u32) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).map_err(|error| {
            format!(
                "No se pudieron ajustar permisos de {}: {error}",
                path.display()
            )
        })?;
    }
    #[cfg(not(unix))]
    {
        let _ = (path, mode);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpStream;
    use std::time::{SystemTime, UNIX_EPOCH};

    struct Empty;
    impl TabControl for Empty {
        fn list_tabs(&self) -> Result<Vec<TabSnapshot>, ControlError> {
            Ok(Vec::new())
        }
        fn open_tabs(
            &self,
            _url: &str,
            _count: u32,
            _slot: Option<u64>,
        ) -> Result<Vec<TabSnapshot>, ControlError> {
            Ok(Vec::new())
        }
        fn refresh_tab(&self, _slot: u64) -> Result<(), ControlError> {
            Ok(())
        }
        fn close_tab(&self, _slot: u64) -> Result<(), ControlError> {
            Ok(())
        }
        fn eval_in_page(&self, _slot: u64, _javascript: &str) -> Result<String, ControlError> {
            Ok(r#"{"ok":true,"value":null}"#.into())
        }
    }

    fn scratch(name: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir =
            std::env::temp_dir().join(format!("muse-hub-{name}-{}-{nanos}", std::process::id()));
        dir.join("control.json")
    }

    #[test]
    fn control_file_is_user_only_and_reuses_token() {
        let path = scratch("token");
        let token = "ab".repeat(32);
        write_control_file(
            &path,
            &ControlFile {
                host: "127.0.0.1".into(),
                port: 9,
                token: token.clone(),
                pid: 1,
            },
        )
        .unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let file_mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            let dir_mode = fs::metadata(path.parent().unwrap())
                .unwrap()
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(file_mode, 0o600);
            assert_eq!(dir_mode, 0o700);
        }
        assert_eq!(load_or_create_token(&path).unwrap(), token);
        fs::write(&path, r#"{"token":"short"}"#).unwrap();
        let replaced = load_or_create_token(&path).unwrap();
        assert_ne!(replaced, "short");
        assert!(valid_token(&replaced));
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn server_binds_loopback_and_checks_the_bearer() {
        let path = scratch("serve");
        let running = serve(Arc::new(Empty), path.clone()).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        let file: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(file["host"], "127.0.0.1");
        assert_eq!(file["port"], running.port);
        assert!(valid_token(file["token"].as_str().unwrap()));
        assert!(!text.contains("0.0.0.0"));

        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        assert_eq!(
            listener.local_addr().unwrap().ip(),
            std::net::IpAddr::V4(Ipv4Addr::LOCALHOST)
        );
        drop(listener);

        let (status, body) = http(running.port, "GET", "/health", None);
        assert_eq!(status, 200);
        assert!(body.contains("muse-hub-control"));
        assert!(!body.contains(file["token"].as_str().unwrap()));

        let (status, _) = http(running.port, "GET", "/tabs", None);
        assert_eq!(status, 401);
        let (status, body) = http(running.port, "GET", "/tabs", file["token"].as_str());
        assert_eq!(status, 200, "{body}");
        assert!(body.contains("\"tabs\":[]"));
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    fn http(port: u16, method: &str, path: &str, token: Option<&str>) -> (u16, String) {
        let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        stream
            .set_write_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        let mut request =
            format!("{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n");
        if let Some(token) = token {
            request.push_str(&format!("Authorization: Bearer {token}\r\n"));
        }
        request.push_str("\r\n");
        stream.write_all(request.as_bytes()).unwrap();
        let mut buffer = String::new();
        let _ = stream.read_to_string(&mut buffer);
        let status = buffer
            .split_whitespace()
            .nth(1)
            .unwrap_or("0")
            .parse()
            .unwrap_or(0);
        let body = buffer.split("\r\n\r\n").nth(1).unwrap_or("").to_string();
        (status, body)
    }
}
