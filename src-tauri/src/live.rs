//! Live (TonaLive integrado, v0.8.0): una sola entrada (RTMP local de
//! OBS, cámara, pantalla o archivo) se reparte con ffmpeg (muxer `tee`,
//! `onfail=ignore`) a varios destinos RTMP/RTMPS a la vez. Si un destino
//! cae, los demás siguen. Core portado de ~/workspace/tonalive.
//!
//! Las stream keys viven SOLO en `live.json` dentro de app-data (0600 en
//! Unix), archivo separado: nunca en state.json, nunca en el repo y
//! nunca en logs (todo log pasa por [`redact`]).

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Destination {
    pub id: String,
    pub name: String,
    /// Servidor RTMP(S), ej. `rtmp://a.rtmp.youtube.com/live2`.
    pub server: String,
    /// Stream key secreta. Nunca se registra en logs.
    pub key: String,
    pub enabled: bool,
    /// Nota honesta para la UI (requisitos de la plataforma).
    #[serde(default)]
    pub note: String,
}

impl Destination {
    pub fn url(&self) -> String {
        format!(
            "{}/{}",
            self.server.trim().trim_end_matches('/'),
            self.key.trim().trim_start_matches('/')
        )
    }
}

/// Los 7 destinos que pidió Damian, con su servidor conocido cuando la
/// plataforma lo publica fijo. TikTok y Tonakayo dan servidor+key por
/// cuenta/comunidad, así que van editables y vacíos.
pub fn presets() -> Vec<Destination> {
    let d = |id: &str, name: &str, server: &str, note: &str| Destination {
        id: id.into(),
        name: name.into(),
        server: server.into(),
        key: String::new(),
        enabled: false,
        note: note.into(),
    };
    vec![
        d(
            "kick",
            "Kick",
            "rtmps://fa723fc1b171.global-contribute.live-video.net/app",
            "Key en Kick > Ajustes > Stream. Si tu panel da otro servidor, pégalo aquí.",
        ),
        d(
            "twitch",
            "Twitch",
            "rtmp://live.twitch.tv/app",
            "Key en Twitch > Panel > Ajustes > Stream.",
        ),
        d(
            "tiktok",
            "TikTok",
            "",
            "TikTok da servidor+key solo con acceso LIVE (LIVE Center). Pega ambos aquí.",
        ),
        d(
            "facebook",
            "Facebook",
            "rtmps://live-api-s.facebook.com:443/rtmp",
            "Key en Facebook Live Producer. Key persistente o por sesión, tú eliges ahí.",
        ),
        d(
            "youtube",
            "YouTube",
            "rtmp://a.rtmp.youtube.com/live2",
            "Key en YouTube Studio > Crear > Emitir en directo.",
        ),
        d(
            "instagram",
            "Instagram",
            "rtmps://live-upload.instagram.com:443/rtmp",
            "Requiere cuenta elegible con Live Producer; la key sale de ahí y caduca.",
        ),
        d(
            "tonakayo",
            "Tonakayo (comunidad privada)",
            "",
            "Pega el servidor RTMP y la stream key de tu comunidad privada Tonakayo.",
        ),
    ]
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Source {
    /// OBS u otra app/Muse empuja a rtmp://127.0.0.1:<puerto>/live/<key local>.
    /// Es la ruta recomendada: cada Muse maneja su OBS y TonaLive reparte.
    RtmpLocal,
    /// Cámara + micrófono directo por ffmpeg (avfoundation/dshow/v4l2).
    Camera { video: String, audio: String },
    /// Pantalla elegida + micrófono (permiso de grabación en Mac).
    /// `display` es el nombre AVFoundation, ej. "Capture screen 1";
    /// perfiles viejos sin el campo abren en la pantalla 0.
    Screen {
        audio: String,
        #[serde(default = "default_display")]
        display: String,
    },
    /// Archivo de video en loop (pruebas / "ya volvemos").
    File { path: String },
}

fn default_display() -> String {
    "Capture screen 0".into()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Config {
    pub destinations: Vec<Destination>,
    pub source: Source,
    pub ingest_port: u16,
    /// Key local para la entrada RTMP (no es de ninguna plataforma).
    pub ingest_key: String,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub video_kbps: u32,
    pub audio_kbps: u32,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            destinations: presets(),
            source: Source::RtmpLocal,
            ingest_port: 1935,
            ingest_key: "tonalive".into(),
            width: 1920,
            height: 1080,
            fps: 30,
            video_kbps: 4500,
            audio_kbps: 160,
        }
    }
}

impl Config {
    pub fn ingest_url(&self) -> String {
        format!("rtmp://127.0.0.1:{}/live", self.ingest_port)
    }

    pub fn enabled(&self) -> Vec<&Destination> {
        self.destinations.iter().filter(|d| d.enabled).collect()
    }

    pub fn validate(&self) -> Result<(), String> {
        let on = self.enabled();
        if on.is_empty() {
            return Err("Activa al menos un destino.".into());
        }
        for d in on {
            if !(d.server.starts_with("rtmp://") || d.server.starts_with("rtmps://")) {
                return Err(format!("{}: falta el servidor rtmp:// o rtmps://.", d.name));
            }
            if d.key.trim().is_empty() {
                return Err(format!("{}: falta la stream key.", d.name));
            }
        }
        if self.width == 0 || self.height == 0 || self.fps == 0 {
            return Err("Resolución/FPS inválidos.".into());
        }
        Ok(())
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_string_pretty(self).unwrap())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600))?;
        }
        std::fs::rename(&tmp, path)
    }

    pub fn load(path: &Path) -> std::io::Result<Self> {
        let text = std::fs::read_to_string(path)?;
        serde_json::from_str(&text)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
    }
}

/// Escapa un URL para el muxer tee de ffmpeg (`|`, `:`, `'`, `\` son sintaxis).
fn tee_escape(url: &str) -> String {
    let mut out = String::new();
    for c in url.chars() {
        if matches!(c, '\\' | '|' | ':' | '\'') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

fn input_args(cfg: &Config) -> Vec<String> {
    let s = |v: &str| v.to_string();
    match &cfg.source {
        Source::RtmpLocal => vec![
            s("-listen"),
            s("1"),
            s("-timeout"),
            s("10000000"),
            s("-i"),
            format!("{}/{}", cfg.ingest_url(), cfg.ingest_key),
        ],
        Source::Camera { video, audio } => {
            #[cfg(target_os = "macos")]
            let mut a = vec![
                s("-f"),
                s("avfoundation"),
                s("-framerate"),
                cfg.fps.to_string(),
                s("-i"),
                format!("{video}:{audio}"),
            ];
            #[cfg(target_os = "windows")]
            let mut a = vec![
                s("-f"),
                s("dshow"),
                s("-i"),
                format!("video={video}:audio={audio}"),
            ];
            #[cfg(not(any(target_os = "macos", target_os = "windows")))]
            let mut a = vec![
                s("-f"),
                s("v4l2"),
                s("-framerate"),
                cfg.fps.to_string(),
                s("-i"),
                video.clone(),
                s("-f"),
                s("pulse"),
                s("-i"),
                audio.clone(),
            ];
            a.shrink_to_fit();
            a
        }
        Source::Screen {
            audio,
            display: _display,
        } => {
            #[cfg(target_os = "macos")]
            let a = vec![
                s("-f"),
                s("avfoundation"),
                s("-framerate"),
                cfg.fps.to_string(),
                s("-i"),
                format!(
                    "{}:{audio}",
                    if _display.trim().is_empty() {
                        "Capture screen 0"
                    } else {
                        _display.trim()
                    }
                ),
            ];
            #[cfg(target_os = "windows")]
            let a = vec![
                s("-f"),
                s("gdigrab"),
                s("-framerate"),
                cfg.fps.to_string(),
                s("-i"),
                s("desktop"),
                s("-f"),
                s("dshow"),
                s("-i"),
                format!("audio={audio}"),
            ];
            #[cfg(not(any(target_os = "macos", target_os = "windows")))]
            let a = vec![
                s("-f"),
                s("x11grab"),
                s("-framerate"),
                cfg.fps.to_string(),
                s("-i"),
                s(":0.0"),
                s("-f"),
                s("pulse"),
                s("-i"),
                audio.clone(),
            ];
            a
        }
        Source::File { path } => vec![s("-re"), s("-stream_loop"), s("-1"), s("-i"), path.clone()],
    }
}

/// Argumentos completos de ffmpeg: una entrada, un encode H.264/AAC,
/// salida tee a todos los destinos activos con `onfail=ignore`.
pub fn ffmpeg_args(cfg: &Config) -> Result<Vec<String>, String> {
    cfg.validate()?;
    let mut a: Vec<String> = vec!["-hide_banner".into(), "-loglevel".into(), "info".into()];
    a.extend(input_args(cfg));
    let gop = cfg.fps * 2;
    a.extend([
        "-vf".into(),
        format!(
            "scale={}:{}:force_original_aspect_ratio=decrease,pad={}:{}:(ow-iw)/2:(oh-ih)/2,fps={}",
            cfg.width, cfg.height, cfg.width, cfg.height, cfg.fps
        ),
        "-c:v".into(),
        "libx264".into(),
        "-preset".into(),
        "veryfast".into(),
        "-b:v".into(),
        format!("{}k", cfg.video_kbps),
        "-maxrate".into(),
        format!("{}k", cfg.video_kbps),
        "-bufsize".into(),
        format!("{}k", cfg.video_kbps * 2),
        "-pix_fmt".into(),
        "yuv420p".into(),
        "-g".into(),
        gop.to_string(),
        "-keyint_min".into(),
        gop.to_string(),
        "-sc_threshold".into(),
        "0".into(),
        "-c:a".into(),
        "aac".into(),
        "-b:a".into(),
        format!("{}k", cfg.audio_kbps),
        "-ar".into(),
        "48000".into(),
        "-ac".into(),
        "2".into(),
    ]);
    let tee = cfg
        .enabled()
        .iter()
        .map(|d| format!("[f=flv:onfail=ignore]{}", tee_escape(&d.url())))
        .collect::<Vec<_>>()
        .join("|");
    a.extend(["-f".into(), "tee".into(), tee]);
    Ok(a)
}

/// Quita todas las stream keys (y la key local) de cualquier texto de log.
pub fn redact(text: &str, cfg: &Config) -> String {
    let mut out = text.to_string();
    for d in &cfg.destinations {
        if d.key.trim().len() >= 4 {
            out = out.replace(d.key.trim(), "***KEY***");
        }
    }
    if cfg.ingest_key.len() >= 4 {
        out = out.replace(&cfg.ingest_key, "***KEY***");
    }
    out
}

/// Busca ffmpeg: $TONALIVE_FFMPEG, PATH y rutas típicas de Mac/Windows.
pub fn find_ffmpeg() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("TONALIVE_FFMPEG") {
        if Path::new(&p).exists() {
            return Some(PathBuf::from(p));
        }
    }
    let exe = if cfg!(windows) {
        "ffmpeg.exe"
    } else {
        "ffmpeg"
    };
    if let Ok(path) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path) {
            let cand = dir.join(exe);
            if cand.exists() {
                return Some(cand);
            }
        }
    }
    for cand in [
        "/opt/homebrew/bin/ffmpeg",
        "/usr/local/bin/ffmpeg",
        "/usr/bin/ffmpeg",
        "C:\\ffmpeg\\bin\\ffmpeg.exe",
    ] {
        if Path::new(cand).exists() {
            return Some(PathBuf::from(cand));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg_two_on() -> Config {
        let mut cfg = Config::default();
        for d in &mut cfg.destinations {
            if d.id == "youtube" || d.id == "tonakayo" {
                d.enabled = true;
                d.key = "secreto123".into();
            }
            if d.id == "tonakayo" {
                d.server = "rtmp://comunidad.tonakayo.com/live".into();
            }
        }
        cfg
    }

    #[test]
    fn presets_son_los_siete() {
        let ids: Vec<_> = presets().iter().map(|d| d.id.clone()).collect();
        assert_eq!(
            ids,
            [
                "kick",
                "twitch",
                "tiktok",
                "facebook",
                "youtube",
                "instagram",
                "tonakayo"
            ]
        );
    }

    #[test]
    fn tee_reparte_con_onfail_ignore() {
        let args = ffmpeg_args(&cfg_two_on()).unwrap();
        let tee = args.last().unwrap();
        assert_eq!(tee.matches("onfail=ignore").count(), 2);
        assert!(tee.contains("a.rtmp.youtube.com"));
        assert!(tee.contains("comunidad.tonakayo.com"));
        // El ':' del esquema va escapado para el muxer tee.
        assert!(tee.contains("rtmp\\://"));
    }

    #[test]
    fn redact_quita_keys() {
        let cfg = cfg_two_on();
        let log = redact("conectando rtmp://x/secreto123 ok", &cfg);
        assert!(!log.contains("secreto123"));
        assert!(log.contains("***KEY***"));
    }

    #[test]
    fn valida_destino_sin_key_o_servidor() {
        let mut cfg = Config::default();
        assert!(cfg.validate().is_err()); // ninguno activo
        cfg.destinations[2].enabled = true; // TikTok sin servidor ni key
        assert!(cfg.validate().unwrap_err().contains("TikTok"));
    }

    #[test]
    fn config_roundtrip() {
        let cfg = cfg_two_on();
        let dir = std::env::temp_dir().join("tonalive-test");
        let path = dir.join("config.json");
        cfg.save(&path).unwrap();
        assert_eq!(Config::load(&path).unwrap(), cfg);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
    }
}

// ---------------------------------------------------------------------------
// Perfiles de live por contenedor/bot (v0.8.0): cada Muse tiene su propio
// livestream — sus destinos+keys, su fuente, su calidad y su puerto/key
// local RTMP. Varios perfiles pueden transmitir a la vez: un proceso
// ffmpeg por perfil. Todo vive en live.json (0600), nunca en state.json.
// Las keys de un perfil jamás se mezclan con las de otro.
// ---------------------------------------------------------------------------

use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use tauri::{Manager, State};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LiveProfile {
    pub id: String,
    /// Nombre visible, ej. el del contenedor/bot.
    pub name: String,
    /// Label del contenedor origen (si se creó desde uno).
    #[serde(default)]
    pub container_label: String,
    pub config: Config,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct LiveProfiles {
    pub profiles: Vec<LiveProfile>,
}

impl LiveProfiles {
    fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_string_pretty(self).unwrap())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600))?;
        }
        std::fs::rename(&tmp, path)
    }

    /// Carga perfiles; migra el formato v0.8.0-temprano (una sola
    /// Config) a un perfil "Principal". Sin archivo: un perfil listo.
    fn load(path: &Path) -> Self {
        if let Ok(text) = std::fs::read_to_string(path) {
            if let Ok(mut all) = serde_json::from_str::<LiveProfiles>(&text) {
                if !all.profiles.is_empty() {
                    for p in &mut all.profiles {
                        for preset in presets() {
                            if !p.config.destinations.iter().any(|d| d.id == preset.id) {
                                p.config.destinations.push(preset);
                            }
                        }
                    }
                    return all;
                }
            }
            if let Ok(cfg) = serde_json::from_str::<Config>(&text) {
                return LiveProfiles {
                    profiles: vec![LiveProfile {
                        id: "principal".into(),
                        name: "Principal".into(),
                        container_label: String::new(),
                        config: cfg,
                    }],
                };
            }
        }
        LiveProfiles {
            profiles: vec![new_profile("Principal", "", &[])],
        }
    }
}

fn unique_suffix() -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("{:x}", nanos & 0xffff_ffff)
}

/// Perfil nuevo con puerto/key local RTMP propios (1935, 1936, … el
/// primero libre) para que varios lives corran a la vez sin chocar.
fn new_profile(name: &str, container_label: &str, existing: &[LiveProfile]) -> LiveProfile {
    let used: Vec<u16> = existing.iter().map(|p| p.config.ingest_port).collect();
    let mut port = 1935u16;
    while used.contains(&port) {
        port += 1;
    }
    let mut cfg = Config::default();
    cfg.ingest_port = port;
    cfg.ingest_key = format!("live-{}", unique_suffix());
    LiveProfile {
        id: format!("perfil-{}", unique_suffix()),
        name: if name.trim().is_empty() {
            "Sin nombre".into()
        } else {
            name.trim().into()
        },
        container_label: container_label.into(),
        config: cfg,
    }
}

struct RunningLive {
    child: Option<Child>,
    log: Vec<String>,
    running: bool,
    generation: u64,
}

#[derive(Default)]
pub struct LiveState(Mutex<HashMap<String, RunningLive>>);

fn live_config_path(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    Ok(app
        .path()
        .app_data_dir()
        .map_err(|e| e.to_string())?
        .join("live.json"))
}

#[tauri::command]
pub fn live_get_profiles(app: tauri::AppHandle) -> Result<LiveProfiles, String> {
    Ok(LiveProfiles::load(&live_config_path(&app)?))
}

#[tauri::command]
pub fn live_create_profile(
    app: tauri::AppHandle,
    name: String,
    container_label: String,
) -> Result<LiveProfiles, String> {
    let path = live_config_path(&app)?;
    let mut all = LiveProfiles::load(&path);
    let profile = new_profile(&name, &container_label, &all.profiles);
    all.profiles.push(profile);
    all.save(&path).map_err(|e| e.to_string())?;
    Ok(all)
}

/// Guarda UN perfil (sus keys quedan solo en live.json 0600).
#[tauri::command]
pub fn live_save_profile(app: tauri::AppHandle, profile: LiveProfile) -> Result<(), String> {
    let path = live_config_path(&app)?;
    let mut all = LiveProfiles::load(&path);
    if let Some(slot) = all.profiles.iter_mut().find(|p| p.id == profile.id) {
        *slot = profile;
    } else {
        all.profiles.push(profile);
    }
    all.save(&path).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn live_delete_profile(
    app: tauri::AppHandle,
    state: State<LiveState>,
    profile_id: String,
) -> Result<LiveProfiles, String> {
    // Borrar un perfil en vivo primero lo detiene.
    let _ = live_stop(state, profile_id.clone());
    let path = live_config_path(&app)?;
    let mut all = LiveProfiles::load(&path);
    all.profiles.retain(|p| p.id != profile_id);
    if all.profiles.is_empty() {
        all.profiles.push(new_profile("Principal", "", &[]));
    }
    all.save(&path).map_err(|e| e.to_string())?;
    Ok(all)
}

#[tauri::command]
pub fn live_ffmpeg_ok() -> bool {
    find_ffmpeg().is_some()
}

/// Busca Homebrew en rutas típicas de Mac (Apple Silicon e Intel).
pub fn find_brew() -> Option<PathBuf> {
    for cand in ["/opt/homebrew/bin/brew", "/usr/local/bin/brew"] {
        if Path::new(cand).exists() {
            return Some(PathBuf::from(cand));
        }
    }
    if let Ok(path) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path) {
            let cand = dir.join("brew");
            if cand.exists() {
                return Some(cand);
            }
        }
    }
    None
}

#[derive(Serialize)]
pub struct FfmpegInstallResult {
    ffmpeg_ok: bool,
    brew_ok: bool,
    message: String,
}

/// v0.8.2: instala ffmpeg con Homebrew tras confirmación visible en
/// la UI. Sin brew no ejecuta nada: devuelve instrucciones paso a
/// paso. Nunca pide contraseñas ni claves; si macOS/brew necesita
/// la contraseña de la Mac, la pide el sistema, no Muse Hub.
#[tauri::command]
pub async fn live_install_ffmpeg() -> FfmpegInstallResult {
    if find_ffmpeg().is_some() {
        return FfmpegInstallResult {
            ffmpeg_ok: true,
            brew_ok: find_brew().is_some(),
            message: "ffmpeg ya está instalado. Ya puedes iniciar el live.".into(),
        };
    }
    let Some(brew) = find_brew() else {
        return FfmpegInstallResult {
            ffmpeg_ok: false,
            brew_ok: false,
            message: "No tienes Homebrew, el instalador que usa Muse Hub. Paso a paso: 1) Abre Terminal en tu Mac. 2) Instala Homebrew desde brew.sh siguiendo su comando oficial. 3) En Terminal corre: brew install ffmpeg. 4) Vuelve aquí y pulsa \u{201c}Volver a comprobar\u{201d}. No necesitas reiniciar Muse Hub.".into(),
        };
    };
    let output = tauri::async_runtime::spawn_blocking(move || {
        Command::new(&brew).args(["install", "ffmpeg"]).output()
    })
    .await;
    let ffmpeg_ok = find_ffmpeg().is_some();
    let message = match output {
        Ok(Ok(out)) if ffmpeg_ok => {
            "ffmpeg instalado con Homebrew. Ya puedes iniciar el live.".to_string()
        }
        Ok(Ok(out)) => {
            let tail: String = String::from_utf8_lossy(&out.stderr)
                .lines()
                .rev()
                .take(3)
                .collect::<Vec<_>>()
                .join(" ");
            format!(
                "Homebrew terminó pero ffmpeg no aparece. Pulsa \u{201c}Volver a comprobar\u{201d} o corre en Terminal: brew install ffmpeg. Detalle: {tail}"
            )
        }
        Ok(Err(e)) => format!(
            "No se pudo ejecutar Homebrew ({e}). En Terminal corre: brew install ffmpeg y luego \u{201c}Volver a comprobar\u{201d}."
        ),
        Err(e) => format!("La instalación se interrumpió ({e}). Inténtalo de nuevo."),
    };
    FfmpegInstallResult {
        ffmpeg_ok,
        brew_ok: true,
        message,
    }
}

/* v0.9.5 dispositivos reales de Live: ffmpeg enumera cámaras,
pantallas y micrófonos; la UI ya no pide índices a ciegas. */
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LiveDevice {
    pub id: String,
    pub name: String,
    pub kind: String,
}
#[derive(Debug, Clone, Serialize)]
pub struct LiveDevices {
    pub ffmpeg_ok: bool,
    pub video: Vec<LiveDevice>,
    pub audio: Vec<LiveDevice>,
    pub message: String,
}

pub fn parse_avfoundation_devices(text: &str) -> (Vec<LiveDevice>, Vec<LiveDevice>) {
    let (mut video, mut audio, mut section) = (Vec::new(), Vec::new(), "");
    for line in text.lines() {
        if line.contains("AVFoundation video devices") {
            section = "video";
            continue;
        }
        if line.contains("AVFoundation audio devices") {
            section = "audio";
            continue;
        }
        let Some(open) = line.rfind('[') else {
            continue;
        };
        let Some(close_rel) = line[open..].find(']') else {
            continue;
        };
        let close = open + close_rel;
        let id = line[open + 1..close].trim();
        if id.is_empty() || !id.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        let name = line[close + 1..].trim().to_string();
        if name.is_empty() {
            continue;
        }
        if section == "video" {
            let kind = if name.to_lowercase().contains("capture screen") {
                "screen"
            } else {
                "camera"
            };
            video.push(LiveDevice {
                id: id.into(),
                name,
                kind: kind.into(),
            });
        } else if section == "audio" {
            audio.push(LiveDevice {
                id: id.into(),
                name,
                kind: "microphone".into(),
            });
        }
    }
    (video, audio)
}

#[tauri::command]
pub async fn live_list_devices() -> LiveDevices {
    let Some(ffmpeg) = find_ffmpeg() else {
        return LiveDevices {
            ffmpeg_ok: false,
            video: vec![],
            audio: vec![],
            message: "Falta ffmpeg: instálalo arriba y pulsa Actualizar dispositivos.".into(),
        };
    };
    let out = tauri::async_runtime::spawn_blocking(move || {
        #[cfg(target_os = "macos")]
        let args = [
            "-hide_banner",
            "-f",
            "avfoundation",
            "-list_devices",
            "true",
            "-i",
            "",
        ];
        #[cfg(target_os = "windows")]
        let args = [
            "-hide_banner",
            "-list_devices",
            "true",
            "-f",
            "dshow",
            "-i",
            "dummy",
        ];
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        let args = ["-hide_banner", "-sources", "pulse"];
        Command::new(ffmpeg).args(args).output()
    })
    .await;
    match out {
        Ok(Ok(o)) => {
            let text = format!(
                "{}\n{}",
                String::from_utf8_lossy(&o.stdout),
                String::from_utf8_lossy(&o.stderr)
            );
            #[cfg(target_os = "macos")]
            let (video, audio) = parse_avfoundation_devices(&text);
            #[cfg(not(target_os = "macos"))]
            let (video, audio) = {
                let mut v = Vec::new();
                if let Ok(rd) = std::fs::read_dir("/dev") {
                    for e in rd.flatten() {
                        let n = e.file_name().to_string_lossy().to_string();
                        if n.starts_with("video") {
                            v.push(LiveDevice {
                                id: format!("/dev/{n}"),
                                name: n,
                                kind: "camera".into(),
                            });
                        }
                    }
                }
                v.push(LiveDevice {
                    id: "desktop".into(),
                    name: "Pantalla completa".into(),
                    kind: "screen".into(),
                });
                (
                    v,
                    vec![LiveDevice {
                        id: "default".into(),
                        name: "Micrófono predeterminado".into(),
                        kind: "microphone".into(),
                    }],
                )
            };
            let message = if video.is_empty() && audio.is_empty() {
                "ffmpeg no enumeró dispositivos. Revisa permisos de Cámara/Micrófono/Grabación de pantalla para Muse Hub y pulsa Actualizar.".into()
            } else {
                format!(
                    "{} video/pantalla y {} micrófono(s) detectados.",
                    video.len(),
                    audio.len()
                )
            };
            LiveDevices {
                ffmpeg_ok: true,
                video,
                audio,
                message,
            }
        }
        _ => LiveDevices {
            ffmpeg_ok: true,
            video: vec![],
            audio: vec![],
            message: "No se pudieron enumerar dispositivos con ffmpeg.".into(),
        },
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct LiveTestResult {
    pub ok: bool,
    pub message: String,
}

/// Prueba real de 2 segundos a /dev/null: no transmite a ningún
/// destino. Sirve para disparar/confirmar permisos TCC de macOS.
#[tauri::command]
pub async fn live_test_source(profile: LiveProfile) -> LiveTestResult {
    if matches!(profile.config.source, Source::RtmpLocal) {
        return LiveTestResult { ok:false, message:"OBS no se prueba desde aquí: inicia transmisión en OBS y luego ▶ Iniciar live. Para una ventana concreta usa Captura de ventana en OBS.".into() };
    }
    if let Source::File { path } = &profile.config.source {
        if !Path::new(path).exists() {
            return LiveTestResult {
                ok: false,
                message: format!("No existe el archivo: {path}"),
            };
        }
    }
    let Some(ffmpeg) = find_ffmpeg() else {
        return LiveTestResult {
            ok: false,
            message: "Falta ffmpeg para probar la fuente.".into(),
        };
    };
    let cfg = profile.config.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let mut args = vec!["-hide_banner".to_string(), "-loglevel".into(), "warning".into()];
        args.extend(input_args(&cfg));
        args.extend(["-t".into(),"2".into(),"-f".into(),"null".into(),"-".into()]);
        let mut child = match Command::new(ffmpeg).args(&args).stdout(Stdio::null()).stderr(Stdio::piped()).spawn() {
            Ok(c)=>c, Err(e)=>return (false, format!("No se pudo ejecutar ffmpeg: {e}")),
        };
        let started = std::time::Instant::now();
        loop {
            match child.try_wait() {
                Ok(Some(_)) => break,
                Ok(None) if started.elapsed() > std::time::Duration::from_secs(12) => {
                    let _ = child.kill(); break;
                }
                Ok(None) => std::thread::sleep(std::time::Duration::from_millis(200)),
                Err(e) => return (false, format!("Prueba interrumpida: {e}")),
            }
        }
        match child.wait_with_output() {
            Ok(o) => {
                let text = redact(&String::from_utf8_lossy(&o.stderr), &cfg);
                if o.status.success() {
                    (true, "✅ Prueba OK: la fuente entrega video/audio durante 2 segundos. Ya puedes iniciar el live.".into())
                } else {
                    let lower = text.to_lowercase();
                    let hint = if lower.contains("not authorized") || lower.contains("permission") || lower.contains("operation not permitted") {
                        " Permiso denegado: abre el botón de permisos de abajo, activa Muse Hub y repite la prueba."
                    } else if lower.contains("no such") || lower.contains("invalid") {
                        " El dispositivo elegido ya no existe: pulsa Actualizar dispositivos y elige otro."
                    } else { "" };
                    let tail: Vec<&str> = text.lines().rev().take(3).collect();
                    (false, format!("❌ La fuente no entregó señal.{hint} Detalle: {}", tail.into_iter().rev().collect::<Vec<_>>().join(" ")))
                }
            }
            Err(e)=>(false, format!("No se pudo leer la prueba: {e}")),
        }
    }).await;
    match result {
        Ok((ok, message)) => LiveTestResult { ok, message },
        Err(e) => LiveTestResult {
            ok: false,
            message: format!("Prueba interrumpida: {e}"),
        },
    }
}

#[tauri::command]
pub fn live_open_privacy(kind: String) -> Result<String, String> {
    #[cfg(target_os = "macos")]
    {
        let pane = match kind.as_str() {
            "camera" => "Privacy_Camera",
            "microphone" => "Privacy_Microphone",
            "screen" => "Privacy_ScreenCapture",
            _ => return Err("Permiso desconocido.".into()),
        };
        let url = format!("x-apple.systempreferences:com.apple.preference.security?{pane}");
        Command::new("open")
            .arg(&url)
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok("Ajustes de Privacidad abierto. Activa Muse Hub y vuelve a probar la fuente.".into())
    }
    #[cfg(target_os = "windows")]
    {
        let url = match kind.as_str() {
            "camera" => "ms-settings:privacy-webcam",
            "microphone" => "ms-settings:privacy-microphone",
            _ => "ms-settings:privacy",
        };
        Command::new("cmd")
            .args(["/C", "start", "", url])
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok("Ajustes de privacidad abierto.".into())
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = kind;
        Err("Abre los permisos de cámara/micrófono/pantalla en los ajustes de tu sistema.".into())
    }
}

/// Arranca el live de UN perfil. Otros perfiles pueden estar en vivo
/// al mismo tiempo: cada uno es su propio proceso ffmpeg con su
/// propio puerto/key local y sus propias keys de destino.
#[tauri::command]
pub fn live_start(
    app: tauri::AppHandle,
    state: State<LiveState>,
    profile: LiveProfile,
) -> Result<(), String> {
    profile.config.validate()?;
    live_save_profile(app.clone(), profile.clone())?;
    let ffmpeg = find_ffmpeg().ok_or(
        "ffmpeg no encontrado. Instálalo (Mac: brew install ffmpeg) o define TONALIVE_FFMPEG.",
    )?;
    let cfg = profile.config.clone();
    let args = ffmpeg_args(&cfg)?;
    let profile_id = profile.id.clone();
    let generation = {
        let mut map = state.0.lock().unwrap();
        let entry = map.entry(profile_id.clone()).or_insert(RunningLive {
            child: None,
            log: Vec::new(),
            running: false,
            generation: 0,
        });
        if entry.running {
            return Err(format!("{} ya está en vivo. Detén primero.", profile.name));
        }
        let mut child = Command::new(&ffmpeg)
            .args(&args)
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| e.to_string())?;
        let stderr = child.stderr.take();
        entry.child = Some(child);
        entry.running = true;
        entry.generation += 1;
        entry.log.clear();
        entry.log.push(format!(
            "{} en vivo a: {}",
            profile.name,
            cfg.enabled()
                .iter()
                .map(|d| d.name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ));
        if matches!(cfg.source, Source::RtmpLocal) {
            entry.log.push(format!(
                "Esperando señal de OBS en {}/{} …",
                cfg.ingest_url(),
                cfg.ingest_key
            ));
        }
        let generation = entry.generation;
        drop(map);
        // Hilo lector: log redactado con las keys DE ESTE perfil.
        let handle = app.clone();
        let pid = profile_id.clone();
        std::thread::spawn(move || {
            if let Some(stderr) = stderr {
                for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                    let state = handle.state::<LiveState>();
                    let mut map = state.0.lock().unwrap();
                    let Some(entry) = map.get_mut(&pid) else {
                        return;
                    };
                    if entry.generation != generation {
                        return;
                    }
                    entry.log.push(redact(&line, &cfg));
                    if entry.log.len() > 300 {
                        entry.log.drain(0..100);
                    }
                }
            }
            let state = handle.state::<LiveState>();
            let mut map = state.0.lock().unwrap();
            if let Some(entry) = map.get_mut(&pid) {
                if entry.generation == generation {
                    entry.running = false;
                    entry.child = None;
                    entry.log.push("Stream detenido.".into());
                }
            }
        });
        generation
    };
    let _ = generation;
    Ok(())
}

#[tauri::command]
pub fn live_stop(state: State<LiveState>, profile_id: String) -> Result<(), String> {
    let mut map = state.0.lock().unwrap();
    if let Some(entry) = map.get_mut(&profile_id) {
        if let Some(mut child) = entry.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        entry.running = false;
    }
    Ok(())
}

#[derive(Serialize)]
pub struct LiveProfileStatus {
    profile_id: String,
    running: bool,
    log: Vec<String>,
}

#[derive(Serialize)]
pub struct LiveStatus {
    ffmpeg_ok: bool,
    brew_ok: bool,
    profiles: Vec<LiveProfileStatus>,
}

#[tauri::command]
pub fn live_status(state: State<LiveState>) -> LiveStatus {
    let mut map = state.0.lock().unwrap();
    let mut profiles = Vec::new();
    for (id, entry) in map.iter_mut() {
        if entry.running {
            if let Some(child) = entry.child.as_mut() {
                if let Ok(Some(_)) = child.try_wait() {
                    entry.running = false;
                    entry.child = None;
                }
            }
        }
        profiles.push(LiveProfileStatus {
            profile_id: id.clone(),
            running: entry.running,
            log: entry.log.clone(),
        });
    }
    LiveStatus {
        ffmpeg_ok: find_ffmpeg().is_some(),
        brew_ok: find_brew().is_some(),
        profiles,
    }
}

#[cfg(test)]
mod profile_tests {
    use super::*;

    #[test]
    fn brew_solo_rutas_conocidas() {
        // En el sandbox no hay brew de Mac: no debe inventar una ruta.
        if let Some(brew) = find_brew() {
            let p = brew.to_string_lossy().to_string();
            assert!(p.ends_with("/brew"), "ruta inesperada: {p}");
        }
    }

    #[test]
    fn parsea_dispositivos_avfoundation_v095() {
        let text = "[AVFoundation indev @ x] AVFoundation video devices:\n[AVFoundation indev @ x] [0] FaceTime HD Camera\n[AVFoundation indev @ x] [1] Capture screen 0\n[AVFoundation indev @ x] [2] Capture screen 1\n[AVFoundation indev @ x] AVFoundation audio devices:\n[AVFoundation indev @ x] [0] MacBook Pro Microphone\n";
        let (video, audio) = parse_avfoundation_devices(text);
        assert_eq!(video.len(), 3);
        assert_eq!(video[0].kind, "camera");
        assert_eq!(video[2].name, "Capture screen 1");
        assert_eq!(audio[0].kind, "microphone");
        // Perfil viejo de pantalla sin display sigue abriendo.
        let old: Source = serde_json::from_str(r#"{"kind":"screen","audio":"0"}"#).unwrap();
        assert!(matches!(old, Source::Screen { ref display, .. } if display == "Capture screen 0"));
    }

    #[test]
    fn perfiles_puertos_y_keys_distintos() {
        let a = new_profile("Bot A", "tab-a", &[]);
        let b = new_profile("Bot B", "tab-b", std::slice::from_ref(&a));
        assert_eq!(a.config.ingest_port, 1935);
        assert_eq!(b.config.ingest_port, 1936);
        assert_ne!(a.id, b.id);
        // Keys de destino nacen vacías y por perfil: nada compartido.
        assert!(a.config.destinations.iter().all(|d| d.key.is_empty()));
        assert!(b.config.destinations.iter().all(|d| d.key.is_empty()));
    }

    #[test]
    fn perfiles_roundtrip_0600_y_migracion() {
        let dir = std::env::temp_dir().join("musehub-live-test");
        let path = dir.join("live.json");
        let mut all = LiveProfiles {
            profiles: vec![new_profile("Tonakayo", "tab-1", &[])],
        };
        all.profiles[0].config.destinations[0].key = "key-solo-de-este".into();
        all.save(&path).unwrap();
        let loaded = LiveProfiles::load(&path);
        assert_eq!(loaded.profiles.len(), 1);
        assert_eq!(
            loaded.profiles[0].config.destinations[0].key,
            "key-solo-de-este"
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        // Migración: archivo con una sola Config -> perfil Principal.
        Config::default().save(&path).unwrap();
        let migrated = LiveProfiles::load(&path);
        assert_eq!(migrated.profiles.len(), 1);
        assert_eq!(migrated.profiles[0].name, "Principal");
    }
}
