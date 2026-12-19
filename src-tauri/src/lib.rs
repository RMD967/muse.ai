//! Muse Hub v0.6.9: cuadrícula de pestañas por ventana, cada pestaña
//! con cookies propias; grupos = ventanas nuevas independientes;
//! estado persistido en disco para restaurar al reabrir la app.
//!
//! - Ventana principal "main" + ventanas "grupo-N" (WebviewWindowBuilder),
//!   cada una con su barra de control, cuadrícula, preset y scroll general.
//! - Cada pestaña es un webview hijo nativo (add_child, API unstable)
//!   con profile_identifier ESTABLE por ventana+slot: sesiones persisten.
//! - Scroll individual por celda (v0.6.0): se reserva una franja derecha
//!   de CELL_SCROLL_W px en cada celda; el frontend dibuja ahí la barra
//!   de esa celda y al arrastrarla manda `scroll_tab`, que hace
//!   window.scrollBy dentro de esa página (eval). Limitación honesta:
//!   WKWebView no expone la posición/alto de scroll de la página a Tauri,
//!   así que el pulgar no refleja la posición exacta; arrastrar desplaza
//!   proporcional y la rueda sobre la página sigue funcionando nativa.
//! - Encabezado fijo (v0.6.0): el frontend lo pega al borde visible de
//!   la celda (sticky) para que nombre/botones nunca se pierdan.
//! - Persistencia (v0.6.0): state.json en app_data_dir guarda ventanas,
//!   pestañas (slot, URL actual, zoom) y preset. Cerrar la app o una
//!   ventana restaura todo al reabrir; cerrar una pestaña con ✕ o
//!   "Cerrar todas" sí la quita del guardado.

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use tauri::webview::{NewWindowResponse, WebviewBuilder};
use tauri::{
    AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, State, WebviewUrl,
    WebviewWindowBuilder, WindowEvent,
};

const CONTROL_BAR_HEIGHT: f64 = 150.0;
/// v0.6.9: dos filas por celda (título/controles + navegación/URL).
const HEADER_HEIGHT: f64 = 64.0;
const MAX_TABS: usize = 50;
const GAP: f64 = 6.0;
/// Franja derecha de cada celda para su barra de scroll individual.
const CELL_SCROLL_W: f64 = 14.0;
const MIN_ZOOM: f64 = 0.5;
const MAX_ZOOM: f64 = 2.0;

#[derive(Clone, Serialize, Deserialize)]
struct TabInfo {
    slot: u64,
    label: String,
    zoom: f64,
    #[serde(default)]
    url: String,
    /// Perfil original (ventana+slot) cuando la pestaña se movió a un
    /// grupo (v0.6.5): conserva cookies/sesión aunque cambie de ventana.
    /// 0 = usar la ventana y slot actuales.
    #[serde(default)]
    profile_index: u64,
    #[serde(default)]
    profile_slot: u64,
    /// Nombre visible (v0.6.6): correo detectado o nombre manual.
    #[serde(default)]
    name: String,
    #[serde(default)]
    tag: String,
    #[serde(default)]
    color: String,
    #[serde(default)]
    muted: bool,
    #[serde(default)]
    suspended: bool,
}

impl TabInfo {
    fn new(slot: u64, label: String, url: String) -> Self {
        Self { slot, label, zoom: 1.0, url, profile_index: 0, profile_slot: 0, name: String::new(), tag: String::new(), color: String::new(), muted: false, suspended: false }
    }
    fn effective_profile(&self, window_index: u64) -> (u64, u64) {
        if self.profile_index > 0 && self.profile_slot > 0 {
            (self.profile_index, self.profile_slot)
        } else {
            (window_index, self.slot)
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
struct WindowState {
    label: String,
    /// 1 = principal; 2.. = grupos. Define el rango de perfiles.
    index: u64,
    preset: String,
    #[serde(default)]
    tabs: Vec<TabInfo>,
    #[serde(skip)]
    focused_label: Option<String>,
    #[serde(skip)]
    scroll_y: f64,
}

impl WindowState {
    fn new(label: &str, index: u64) -> Self {
        Self {
            label: label.into(),
            index,
            preset: "libre".into(),
            tabs: Vec::new(),
            focused_label: None,
            scroll_y: 0.0,
        }
    }
    fn free_slot(&self) -> Option<u64> {
        (1..=MAX_TABS as u64).find(|s| !self.tabs.iter().any(|t| t.slot == *s))
    }
}

#[derive(Serialize, Deserialize)]
struct AppState {
    windows: Vec<WindowState>,
    next_group: u64,
}

impl Default for AppState {
    fn default() -> Self {
        Self { windows: vec![WindowState::new("main", 1)], next_group: 2 }
    }
}

#[derive(Serialize)]
struct LayoutInfo {
    tabs: Vec<TabInfo>,
    focused_label: Option<String>,
    preset: String,
    scroll_y: f64,
    control_bar_height: f64,
    header_height: f64,
    gap: f64,
    cell_scroll_w: f64,
    max_tabs: usize,
    window_label: String,
}

fn state_path(app: &AppHandle) -> Option<std::path::PathBuf> {
    let dir = app.path().app_data_dir().ok()?;
    let _ = std::fs::create_dir_all(&dir);
    Some(dir.join("state.json"))
}

fn save_state(app: &AppHandle, state: &AppState) {
    // Escritura atómica (v0.6.5): si la app crashea a mitad de guardar,
    // state.json no queda corrupto y no entra en loop de crash al abrir.
    if let Some(path) = state_path(app) {
        if let Ok(json) = serde_json::to_string_pretty(state) {
            let tmp = path.with_extension("json.tmp");
            if std::fs::write(&tmp, json).is_ok() {
                let _ = std::fs::rename(&tmp, &path);
            }
        }
    }
}

/// Limpia un estado restaurado (v0.6.5): duplicados, slots fuera de
/// rango, zoom NaN o presets inválidos tumbaban el relayout al abrir.
fn sanitize_state(mut state: AppState) -> AppState {
    let mut seen_windows = HashSet::new();
    state.windows.retain(|w| seen_windows.insert(w.label.clone()));
    if !state.windows.iter().any(|w| w.label == "main") {
        state.windows.insert(0, WindowState::new("main", 1));
    }
    let mut max_index = 1u64;
    for win in state.windows.iter_mut() {
        if win.index == 0 { win.index = max_index + 1; }
        max_index = max_index.max(win.index);
        if !matches!(win.preset.as_str(), "16:9" | "9:16" | "1:1") {
            win.preset = "libre".into();
        }
        let mut seen_slots = HashSet::new();
        let mut seen_labels = HashSet::new();
        win.tabs.retain(|t| {
            t.slot >= 1 && t.slot <= MAX_TABS as u64
                && seen_slots.insert(t.slot)
                && seen_labels.insert(t.label.clone())
                && (t.url.starts_with("http://") || t.url.starts_with("https://"))
        });
        win.tabs.truncate(MAX_TABS);
        for tab in win.tabs.iter_mut() {
            if !tab.zoom.is_finite() { tab.zoom = 1.0; }
            tab.zoom = tab.zoom.clamp(MIN_ZOOM, MAX_ZOOM);
            tab.name.truncate(120);
            tab.tag.truncate(60);
            if !tab.color.starts_with('#') || tab.color.len() > 9 { tab.color.clear(); }
        }
        win.tabs.sort_by_key(|t| t.slot);
        win.focused_label = None;
        win.scroll_y = 0.0;
    }
    state.next_group = state.next_group.max(max_index + 1).max(2);
    state
}

fn load_state(app: &AppHandle) -> AppState {
    if let Some(path) = state_path(app) {
        if let Ok(text) = std::fs::read_to_string(&path) {
            if let Ok(state) = serde_json::from_str::<AppState>(&text) {
                return sanitize_state(state);
            }
        }
    }
    AppState::default()
}

/// Perfil estable por ventana+slot. Principal: slot (como v0.3-v0.5,
/// sesiones intactas). Grupo N: (N-1)*50+slot, rango propio.
fn profile_id(window_index: u64, slot: u64) -> [u8; 16] {
    fn splitmix64(mut x: u64) -> u64 {
        x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = x;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    const SEED: u64 = 0x4D55_5345_4855_4231;
    let global = (window_index.saturating_sub(1)) * MAX_TABS as u64 + slot;
    let a = splitmix64(SEED ^ global.wrapping_mul(0xA259_FF00_0000_0001));
    let b = splitmix64(a ^ SEED.rotate_left(17));
    let mut id = [0u8; 16];
    id[..8].copy_from_slice(&a.to_le_bytes());
    id[8..].copy_from_slice(&b.to_le_bytes());
    id
}

fn tab_label(window_label: &str, slot: u64) -> String {
    if window_label == "main" {
        format!("tab-{slot}")
    } else {
        format!("tab-{window_label}-{slot}")
    }
}

fn normalize_url(raw: &str) -> Result<tauri::Url, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Escribe una URL, por ejemplo https://ejemplo.com".into());
    }
    let with_scheme = if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        trimmed.to_string()
    } else {
        format!("https://{trimmed}")
    };
    let url: tauri::Url = with_scheme.parse().map_err(|_| "Esa URL no es válida.".to_string())?;
    if url.scheme() != "http" && url.scheme() != "https" {
        return Err("Solo se pueden abrir URLs http o https.".into());
    }
    Ok(url)
}

fn grid_dims(n: usize) -> (usize, usize) {
    if n == 0 {
        return (0, 0);
    }
    let cols = (n as f64).sqrt().ceil() as usize;
    (cols, n.div_ceil(cols))
}

fn cell_rects(n: usize, focused: Option<usize>, width: f64, area_height: f64, preset: &str) -> Vec<(f64, f64, f64, f64)> {
    if n == 0 {
        return Vec::new();
    }
    if let Some(f) = focused.filter(|&f| f < n && n > 1) {
        let big_w = width * 0.72;
        let small_h = area_height / (n - 1) as f64;
        let mut small_i = 0usize;
        return (0..n)
            .map(|i| {
                if i == f {
                    (0.0, 0.0, big_w, area_height)
                } else {
                    let r = (big_w, small_i as f64 * small_h, width - big_w, small_h);
                    small_i += 1;
                    r
                }
            })
            .collect();
    }
    let (cols, rows) = grid_dims(n);
    let cell_w = width / cols as f64;
    let cell_h = match preset {
        "16:9" => cell_w * 9.0 / 16.0,
        "9:16" => cell_w * 16.0 / 9.0,
        "1:1" => cell_w,
        _ => area_height / rows as f64,
    };
    (0..n)
        .map(|i| ((i % cols) as f64 * cell_w, (i / cols) as f64 * cell_h, cell_w, cell_h))
        .collect()
}

fn content_height(n: usize, focused: Option<usize>, width: f64, area_height: f64, preset: &str) -> f64 {
    cell_rects(n, focused, width, area_height, preset)
        .iter()
        .map(|r| r.1 + r.3)
        .fold(0.0, f64::max)
}

/// Relayout diferido y coalescido (fix crashes macOS de Cursor, PR #2):
/// aplicar bounds de webviews hijos sincrónicamente dentro del callback
/// de resize/rueda tumba AppKit. Se espera al siguiente turno del hilo
/// principal y se juntan ráfagas por ventana.
fn schedule_relayout(app: &AppHandle, window_label: &str) {
    use std::sync::OnceLock;
    // v0.6.10: sin sleeps. Antes dormía 16+16ms por ciclo (~30fps con
    // lag): los headers HTML se movían al instante y las webviews
    // llegaban tarde = scroll a brincos/desalineado. Ahora corre en el
    // siguiente turno del hilo principal y coalesce ráfagas; si llega
    // otro scroll mientras corre, se repite una vez con el último valor.
    static PENDING: OnceLock<Mutex<HashMap<String, bool>>> = OnceLock::new();
    let pending = PENDING.get_or_init(|| Mutex::new(HashMap::new()));
    {
        let Ok(mut guard) = pending.lock() else { return };
        if let Some(dirty) = guard.get_mut(window_label) {
            *dirty = true;
            return;
        }
        guard.insert(window_label.to_string(), false);
    }
    let handle = app.clone();
    let label = window_label.to_string();
    let _ = app.run_on_main_thread(move || {
        loop {
            relayout(&handle, &label);
            let Ok(mut guard) = pending.lock() else { return };
            match guard.get(&label) {
                Some(true) => { guard.insert(label.clone(), false); }
                _ => { guard.remove(&label); return; }
            }
        }
    });
}

/// Ejecuta trabajo de UI en el hilo principal y espera el resultado
/// (v0.6.5, anti-crash): los comandos async corren fuera del hilo
/// principal y AppKit/WKWebView crashea si add_child/close/set_position
/// se llaman desde otro hilo con muchas pestañas. TODO lo que toca
/// ventanas/webviews pasa por aquí (o por schedule_relayout).
fn on_main<T: Send + 'static>(
    app: &AppHandle,
    f: impl FnOnce(AppHandle) -> T + Send + 'static,
) -> Result<T, String> {
    let (tx, rx) = std::sync::mpsc::channel();
    let handle = app.clone();
    app.run_on_main_thread(move || {
        let _ = tx.send(f(handle));
    })
    .map_err(|e| format!("No se pudo usar el hilo principal: {e}"))?;
    rx.recv_timeout(std::time::Duration::from_secs(15))
        .map_err(|_| "La ventana no respondió; inténtalo otra vez.".to_string())
}

/// Suavidad (v0.6.4): último rect/visibilidad aplicado a cada webview.
/// relayout corre en cada scroll/resize; sin esto mandaba
/// set_position+set_size+show a TODAS las pestañas (25-50 llamadas a
/// AppKit) aunque nada hubiera cambiado para la mayoría.
fn layout_cache() -> &'static Mutex<HashMap<String, (i64, i64, i64, i64, bool)>> {
    use std::sync::OnceLock;
    static CACHE: OnceLock<Mutex<HashMap<String, (i64, i64, i64, i64, bool)>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn invalidate_layout_cache(label: Option<&str>) {
    if let Ok(mut cache) = layout_cache().lock() {
        match label {
            Some(l) => {
                cache.remove(l);
            }
            None => cache.clear(),
        }
    }
}

fn relayout(app: &AppHandle, window_label: &str) {
    let Some(window) = app.get_window(window_label) else { return };
    let win: WindowState = {
        let state = app.state::<Mutex<AppState>>();
        let Ok(guard) = state.lock() else { return };
        match guard.windows.iter().find(|w| w.label == window_label) {
            Some(w) => w.clone(),
            None => return,
        }
    };
    if win.tabs.is_empty() {
        return;
    }
    let (Ok(inner), Ok(scale)) = (window.inner_size(), window.scale_factor()) else { return };
    let width = inner.width as f64 / scale;
    let height = inner.height as f64 / scale;
    // Frames inválidos fuera (fix PR #2): nada de NaN/cero a AppKit.
    if !width.is_finite() || !height.is_finite() || width < 50.0 || height < CONTROL_BAR_HEIGHT + 50.0 {
        return;
    }
    let area_height = (height - CONTROL_BAR_HEIGHT).max(0.0);
    let focused = win
        .focused_label
        .as_ref()
        .and_then(|label| win.tabs.iter().position(|t| &t.label == label));
    let rects = cell_rects(win.tabs.len(), focused, width, area_height, &win.preset);
    let max_scroll = (content_height(win.tabs.len(), focused, width, area_height, &win.preset) - area_height).max(0.0);
    let scroll = if focused.is_some() { 0.0 } else { win.scroll_y.clamp(0.0, max_scroll) };

    for (tab, (cx, cy, cw, ch)) in win.tabs.iter().zip(rects) {
        let Some(webview) = app.get_webview(&tab.label) else { continue };
        let cell_top = cy - scroll;
        let cell_bottom = cell_top + ch;
        if cell_bottom <= 0.0 || cell_top >= area_height {
            // Solo ocultar si antes estaba visible (v0.6.4).
            let was_visible = layout_cache()
                .lock()
                .map(|c| c.get(&tab.label).map(|v| v.4).unwrap_or(true))
                .unwrap_or(true);
            if was_visible {
                let _ = webview.hide();
                if let Ok(mut cache) = layout_cache().lock() {
                    cache.insert(tab.label.clone(), (0, 0, 0, 0, false));
                }
            }
            continue;
        }
        // Recorte a los bordes (v0.6.5): el webview NUNCA tapa la barra
        // superior ni se sale por derecha/abajo, y su encabezado (HTML,
        // debajo del webview nativo) siempre queda en la franja libre
        // encima de él. Encabezado pegado solo si la celda está parcial
        // arriba; si la celda aún no entra por abajo, se oculta (antes
        // el clamp lo pegaba al borde inferior y tapaba otras celdas).
        let header_top = if cell_top < 0.0 { 0.0 } else { cell_top + GAP / 2.0 };
        // v0.6.10: header compacto en celdas bajas (laterales del modo
        // enfocado ~35px): con 64px fijos los headers se encimaban.
        // Misma fórmula que headerHeightFor en main.ts.
        let header_h = if ch >= 110.0 { HEADER_HEIGHT } else { (ch - GAP).max(30.0) };
        // Clamp duro, la webview JAMÁS entra a la barra (150px).
        let y = (CONTROL_BAR_HEIGHT + header_top + header_h).max(CONTROL_BAR_HEIGHT + header_h);
        let bottom = (CONTROL_BAR_HEIGHT + cell_bottom - GAP / 2.0)
            .min(height);
        let x = (cx + GAP / 2.0).max(0.0);
        let right = (cx + cw - GAP / 2.0 - CELL_SCROLL_W).min(width);
        let w = right - x;
        let h = bottom - y;
        if ![x, y, w, h].iter().all(|v| v.is_finite()) || w < 8.0 || h < 8.0 {
            let was_visible = layout_cache()
                .lock()
                .map(|c| c.get(&tab.label).map(|v| v.4).unwrap_or(true))
                .unwrap_or(true);
            if was_visible {
                let _ = webview.hide();
                if let Ok(mut cache) = layout_cache().lock() {
                    cache.insert(tab.label.clone(), (0, 0, 0, 0, false));
                }
            }
            continue;
        }
        // Saltar pestañas cuyo rect no cambió (v0.6.4): en un scroll
        // solo se mueven las visibles; el resto no toca AppKit.
        let key = (
            (x * 2.0).round() as i64,
            (y * 2.0).round() as i64,
            (w * 2.0).round() as i64,
            (h * 2.0).round() as i64,
            true,
        );
        let unchanged = layout_cache()
            .lock()
            .map(|c| c.get(&tab.label) == Some(&key))
            .unwrap_or(false);
        if unchanged {
            continue;
        }
        let _ = webview.show();
        let _ = webview.set_position(LogicalPosition::new(x, y));
        let _ = webview.set_size(LogicalSize::new(w, h));
        if let Ok(mut cache) = layout_cache().lock() {
            cache.insert(tab.label.clone(), key);
        }
    }
}

fn with_window<R>(state: &State<'_, Mutex<AppState>>, label: &str, f: impl FnOnce(&mut WindowState) -> R) -> Result<R, String> {
    let mut guard = state.lock().map_err(|_| "Estado bloqueado.".to_string())?;
    let win = guard
        .windows
        .iter_mut()
        .find(|w| w.label == label)
        .ok_or_else(|| "Esa ventana ya no existe.".to_string())?;
    Ok(f(win))
}

fn persist(app: &AppHandle) {
    let state = app.state::<Mutex<AppState>>();
    // Fix v0.6.4 (E0597): el temporal de `state.lock()` en un `if let`
    // vivía hasta el fin de la función y `state` se soltaba antes.
    match state.lock() {
        Ok(guard) => save_state(app, &guard),
        Err(_) => {}
    };
}

/// Crea los webviews de pestañas ya registradas en el estado.

/// ¿Es un popup de login/OAuth? Esos deben abrirse DENTRO de la app
/// (misma sesión/perfil de la pestaña) para que el login complete y
/// no salga "Please enable pop-ups". El resto va al selector.
fn is_oauth_popup(url: &tauri::Url) -> bool {
    // Popups de conexión/OAuth (fix v0.6.6, bug Damian 21:56): al
    // conectar Gmail/Drive/Sheets/Docs en Connectors de una Muse,
    // muse.ai abre popup a su página de conexión (muse.ai o
    // agent.meta.ai/connectors/connect/...) y de ahí a Google. Antes
    // eso caía en el selector/Deny y salía "Couldn't open the
    // connection page. Please allow pop-ups and try again."
    // Estos popups se abren DENTRO de la app con el mismo
    // profile_identifier de la pestaña, sin selector.
    if url.as_str() == "about:blank" {
        return true; // patrón OAuth: popup vacío que luego navega
    }
    let host = url.host_str().unwrap_or("");
    let path = url.path().to_ascii_lowercase();
    let connector_host = host == "muse.ai"
        || host.ends_with(".muse.ai")
        || host == "agent.meta.ai"
        || host.ends_with(".meta.ai")
        || host == "accounts.google.com"
        || host.ends_with(".google.com")
        || host.contains("leadconnector")
        || host.contains("gohighlevel")
        || host == "login.microsoftonline.com"
        || host == "github.com";
    let connector_path = path.contains("connector")
        || path.contains("/connect")
        || path.contains("/oauth")
        || path.contains("/authorize")
        || path.contains("/login")
        || path.contains("/signin")
        || path.contains("/auth");
    connector_host && connector_path
        || host == "accounts.google.com"
        || path.contains("/oauth")
        || path.contains("/authorize")
}

/// Respuesta a window.open (v0.6.1): OAuth = ventana popup en la app
/// con el mismo perfil de la pestaña; link normal = selector en la
/// barra de control (navegador / pestaña existente / pestaña nueva).
fn popup_response(
    app: &AppHandle,
    window_label: &str,
    profile: [u8; 16],
    url: tauri::Url,
    features: tauri::webview::NewWindowFeatures,
) -> NewWindowResponse<tauri::Wry> {
    if url.as_str() != "about:blank" && url.scheme() != "http" && url.scheme() != "https" {
        return NewWindowResponse::Deny;
    }
    if is_oauth_popup(&url) {
        use std::sync::atomic::{AtomicU64, Ordering};
        static POPUP_SEQ: AtomicU64 = AtomicU64::new(1);
        let label = format!("popup-{}", POPUP_SEQ.fetch_add(1, Ordering::Relaxed));
        let app2 = app.clone();
        let win2 = window_label.to_string();
        let built = WebviewWindowBuilder::new(app, &label, WebviewUrl::External(url.clone()))
            .title("Inicio de sesión")
            .inner_size(560.0, 720.0)
            .profile_identifier(profile)
            .window_features(features)
            .on_new_window(move |u, f| popup_response(&app2, &win2, profile, u, f))
            .build();
        if let Ok(window) = built {
            return NewWindowResponse::Create { window };
        }
    }
    let _ = app.emit_to(
        window_label,
        "external-link",
        serde_json::json!({ "url": url.to_string() }),
    );
    NewWindowResponse::Deny
}

fn spawn_tabs(app: &AppHandle, window_label: &str, tabs: &[TabInfo], window_index: u64) -> u32 {
    let Some(window) = app.get_window(window_label) else { return 0 };
    let mut opened = 0;
    for tab in tabs {
        if app.get_webview(&tab.label).is_some() {
            continue;
        }
        let Ok(url) = normalize_url(&tab.url) else { continue };
        let url = if tab.suspended {
            tauri::Url::parse("about:blank").unwrap_or(url)
        } else { url };
        let (p_index, p_slot) = tab.effective_profile(window_index);
        let profile = profile_id(p_index, p_slot);
        let app_for_link = app.clone();
        let win_for_link = window_label.to_string();
        let result = window.add_child(
            WebviewBuilder::new(&tab.label, WebviewUrl::External(url))
                .profile_identifier(profile)
                // Popups / window.open (v0.6.1): no abrir ventana nativa;
                // preguntar en la barra de control dónde abrir el link
                // (navegador predeterminado / pestaña existente / nueva).
                // La navegación interna normal no pasa por aquí.
                .on_new_window(move |url, features| {
                    popup_response(&app_for_link, &win_for_link, profile, url, features)
                }),
            LogicalPosition::new(0.0, CONTROL_BAR_HEIGHT + HEADER_HEIGHT),
            LogicalSize::new(100.0, 100.0),
        );
        if result.is_ok() {
            // Oculta hasta que relayout la ponga en su celda (v0.6.7):
            // si no, nace visible en (0,186) tapando barra/celdas.
            if let Some(wv) = app.get_webview(&tab.label) { let _ = wv.hide(); }
            // Webview nuevo: su rect real es 100x100, no el cacheado.
            invalidate_layout_cache(Some(&tab.label));
            opened += 1;
            if let Some(wv) = app.get_webview(&tab.label) {
                if (tab.zoom - 1.0).abs() > f64::EPSILON {
                    let _ = wv.set_zoom(tab.zoom);
                }
                if tab.muted {
                    let _ = wv.eval(MUTE_JS);
                }
            }
        }
    }
    relayout(app, window_label);
    opened
}

/// Crea pestañas en tandas de 5 (v0.6.5, anti-crash/suavidad): abrir
/// 25-50 WKWebView de golpe al restaurar o con +20 congela/crashea
/// AppKit. Cada tanda va al hilo principal con una pausa corta.
fn spawn_tabs_staggered(app: &AppHandle, window_label: &str, tabs: &[TabInfo], window_index: u64) {
    for (i, chunk) in tabs.chunks(3).enumerate() {
        let handle = app.clone();
        let label = window_label.to_string();
        let chunk: Vec<TabInfo> = chunk.to_vec();
        std::thread::spawn(move || {
            if i > 0 {
                std::thread::sleep(std::time::Duration::from_millis(300 * i as u64));
            }
            let h = handle.clone();
            let _ = handle.run_on_main_thread(move || {
                spawn_tabs(&h, &label, &chunk, window_index);
            });
        });
    }
    if tabs.is_empty() {
        schedule_relayout(app, window_label);
    }
}

fn watch_resize(app: &AppHandle, window_label: &str) {
    if let Some(window) = app.get_window(window_label) {
        let handle = app.clone();
        let label = window_label.to_string();
        window.on_window_event(move |event| {
            if matches!(event, WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. }) {
                schedule_relayout(&handle, &label);
            }
        });
    }
}

#[tauri::command]
async fn open_tabs(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    window_label: String,
    url: String,
    count: u32,
) -> Result<u32, String> {
    if count == 0 || count > MAX_TABS as u32 {
        return Err(format!("La cantidad debe estar entre 1 y {MAX_TABS}."));
    }
    let url = normalize_url(&url)?;
    let (jobs, index) = with_window(&state, &window_label, |win| {
        let room = MAX_TABS.saturating_sub(win.tabs.len());
        let to_open = (count as usize).min(room);
        let mut jobs = Vec::new();
        for _ in 0..to_open {
            let Some(slot) = win.free_slot() else { break };
            let tab = TabInfo::new(slot, tab_label(&win.label, slot), url.to_string());
            win.tabs.push(tab.clone());
            jobs.push(tab);
        }
        win.tabs.sort_by_key(|t| t.slot);
        (jobs, win.index)
    })?;
    if jobs.is_empty() {
        return Err(format!("Ya llegaste al límite de {MAX_TABS} pestañas en esta ventana."));
    }
    let opened = jobs.len() as u32;
    spawn_tabs_staggered(&app, &window_label, &jobs, index);
    persist(&app);
    Ok(opened)
}

/// Grupo = ventana nueva independiente (v0.6.0), para llevarla a otra
/// pantalla, con `count` pestañas iniciales. Ahí se agregan más con los
/// botones normales de esa ventana.
#[tauri::command]
async fn open_group(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    url: String,
    count: u32,
) -> Result<String, String> {
    let url = normalize_url(&url)?;
    let count = count.clamp(1, MAX_TABS as u32);
    let (label, index, jobs) = {
        let mut guard = state.lock().map_err(|_| "Estado bloqueado.".to_string())?;
        let index = guard.next_group;
        guard.next_group += 1;
        let label = format!("grupo-{index}");
        let mut win = WindowState::new(&label, index);
        let mut jobs = Vec::new();
        for slot in 1..=count as u64 {
            let tab = TabInfo::new(slot, tab_label(&label, slot), url.to_string());
            win.tabs.push(tab.clone());
            jobs.push(tab);
        }
        guard.windows.push(win);
        (label, index, jobs)
    };
    let label2 = label.clone();
    on_main(&app, move |app| {
        WebviewWindowBuilder::new(&app, &label2, WebviewUrl::App("index.html".into()))
            .title(format!("Muse Hub — Grupo {index}"))
            .inner_size(1400.0, 900.0)
            .min_inner_size(800.0, 600.0)
            .build()
            .map(|_| ())
            .map_err(|e| format!("No se pudo crear la ventana del grupo: {e}"))
    })??;
    watch_resize(&app, &label);
    spawn_tabs_staggered(&app, &label, &jobs, index);
    persist(&app);
    Ok(label)
}

/// Grupo con pestañas existentes elegidas (v0.6.5): Damian escoge cuáles
/// pestañas de esta ventana se lleva al grupo. Se MUEVEN (salen de aquí)
/// conservando su perfil original, o sea cookies y sesión intactas.
/// `count` = pestañas nuevas además de las movidas.
#[tauri::command]
async fn open_group_with_tabs(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    source_window_label: String,
    labels: Vec<String>,
    url: String,
    count: u32,
) -> Result<String, String> {
    let url = normalize_url(&url)?;
    // 1) Validar origen y reservar label/índice del grupo.
    let (label, index, source_index) = {
        let guard = state.lock().map_err(|_| "Estado bloqueado.".to_string())?;
        let source = guard.windows.iter().find(|w| w.label == source_window_label)
            .ok_or_else(|| "Esa ventana ya no existe.".to_string())?;
        (format!("grupo-{}", guard.next_group), guard.next_group, source.index)
    };
    // 2) Crear la ventana del grupo en el hilo principal.
    let label2 = label.clone();
    on_main(&app, move |app| {
        WebviewWindowBuilder::new(&app, &label2, WebviewUrl::App("index.html".into()))
            .title(format!("Muse Hub — Grupo {index}"))
            .inner_size(1400.0, 900.0)
            .min_inner_size(800.0, 600.0)
            .build()
            .map(|_| ())
            .map_err(|e| format!("No se pudo crear la ventana del grupo: {e}"))
    })??;
    // 3) Mover las elegidas en el estado + crear las nuevas.
    let (jobs, moved_labels) = {
        let mut guard = state.lock().map_err(|_| "Estado bloqueado.".to_string())?;
        guard.next_group = guard.next_group.max(index + 1);
        let mut moved: Vec<TabInfo> = Vec::new();
        if let Some(source) = guard.windows.iter_mut().find(|w| w.label == source_window_label) {
            let mut keep = Vec::new();
            for tab in source.tabs.drain(..) {
                if labels.contains(&tab.label) && moved.len() < MAX_TABS {
                    moved.push(tab);
                } else {
                    keep.push(tab);
                }
            }
            source.tabs = keep;
            if let Some(f) = &source.focused_label {
                if labels.contains(f) { source.focused_label = None; }
            }
        }
        let moved_labels: Vec<String> = moved.iter().map(|t| t.label.clone()).collect();
        let mut win = WindowState::new(&label, index);
        let mut jobs = Vec::new();
        for (i, old) in moved.into_iter().enumerate() {
            let slot = i as u64 + 1;
            let (p_index, p_slot) = old.effective_profile(source_index);
            let tab = TabInfo {
                slot,
                label: tab_label(&label, slot),
                zoom: old.zoom,
                url: old.url,
                profile_index: p_index,
                profile_slot: p_slot,
                name: old.name,
                tag: old.tag,
                color: old.color,
                muted: old.muted,
                suspended: old.suspended,
            };
            win.tabs.push(tab.clone());
            jobs.push(tab);
        }
        let extra = if jobs.is_empty() { count.clamp(1, MAX_TABS as u32) } else { count.min(MAX_TABS as u32) };
        for _ in 0..extra {
            if win.tabs.len() >= MAX_TABS { break; }
            let Some(slot) = win.free_slot() else { break };
            let tab = TabInfo::new(slot, tab_label(&label, slot), url.to_string());
            win.tabs.push(tab.clone());
            jobs.push(tab);
        }
        win.tabs.sort_by_key(|t| t.slot);
        guard.windows.push(win);
        (jobs, moved_labels)
    };
    // 4) Cerrar los webviews viejos (hilo principal) y crear los del
    // grupo con el mismo perfil: la sesión sigue adentro.
    let moved2 = moved_labels.clone();
    let _ = on_main(&app, move |app| {
        for l in &moved2 {
            invalidate_layout_cache(Some(l));
            if let Some(wv) = app.get_webview(l) {
                let _ = wv.close();
            }
        }
    });
    watch_resize(&app, &label);
    spawn_tabs_staggered(&app, &label, &jobs, index);
    schedule_relayout(&app, &source_window_label);
    persist(&app);
    Ok(label)
}

/// Scroll individual de una celda (v0.6.0): desplaza solo la página de
/// esa pestaña. delta en píxeles de arrastre; se amplifica x3.
#[tauri::command]
async fn scroll_tab(app: AppHandle, label: String, delta_y: f64) -> Result<(), String> {
    let dy = (delta_y * 3.0).round();
    on_main(&app, move |app| {
        app.get_webview(&label)
            .ok_or_else(|| "Esa pestaña ya no existe.".to_string())?
            .eval(format!("window.scrollBy(0, {dy});"))
            .map_err(|e| format!("No se pudo desplazar la pestaña: {e}"))
    })?
}

#[tauri::command]
async fn close_tab(app: AppHandle, state: State<'_, Mutex<AppState>>, window_label: String, label: String) -> Result<(), String> {
    with_window(&state, &window_label, |win| {
        win.tabs.retain(|t| t.label != label);
        if win.focused_label.as_deref() == Some(label.as_str()) {
            win.focused_label = None;
        }
    })?;
    let label2 = label.clone();
    on_main(&app, move |app| {
        invalidate_layout_cache(Some(&label2));
        if let Some(webview) = app.get_webview(&label2) {
            webview.close().map_err(|e| format!("No se pudo cerrar la pestaña: {e}"))?;
        }
        Ok::<(), String>(())
    })??;
    schedule_relayout(&app, &window_label);
    persist(&app);
    Ok(())
}

#[tauri::command]
async fn refresh_tab(app: AppHandle, label: String) -> Result<(), String> {
    on_main(&app, move |app| {
        app.get_webview(&label)
            .ok_or_else(|| "Esa pestaña ya no existe.".to_string())?
            .reload()
            .map_err(|e| format!("No se pudo refrescar la pestaña: {e}"))
    })?
}

#[tauri::command]
async fn clear_tab_data(app: AppHandle, label: String) -> Result<(), String> {
    on_main(&app, move |app| {
        let webview = app.get_webview(&label).ok_or_else(|| "Esa pestaña ya no existe.".to_string())?;
        webview.clear_all_browsing_data().map_err(|e| format!("No se pudieron borrar los datos: {e}"))?;
        let _ = webview.reload();
        Ok::<(), String>(())
    })?
}

#[tauri::command]
async fn set_tab_zoom(app: AppHandle, state: State<'_, Mutex<AppState>>, window_label: String, label: String, zoom: f64) -> Result<f64, String> {
    let zoom = zoom.clamp(MIN_ZOOM, MAX_ZOOM);
    let label2 = label.clone();
    on_main(&app, move |app| {
        app.get_webview(&label2)
            .ok_or_else(|| "Esa pestaña ya no existe.".to_string())?
            .set_zoom(zoom)
            .map_err(|e| format!("No se pudo ajustar el zoom: {e}"))
    })??;
    let _ = with_window(&state, &window_label, |win| {
        if let Some(tab) = win.tabs.iter_mut().find(|t| t.label == label) {
            tab.zoom = zoom;
        }
    });
    persist(&app);
    Ok(zoom)
}

#[tauri::command]
async fn close_all(app: AppHandle, state: State<'_, Mutex<AppState>>, window_label: String) -> Result<u32, String> {
    let tabs = with_window(&state, &window_label, |win| {
        win.focused_label = None;
        std::mem::take(&mut win.tabs)
    })?;
    let closed = on_main(&app, move |app| {
        invalidate_layout_cache(None);
        let mut closed = 0;
        for tab in &tabs {
            if let Some(webview) = app.get_webview(&tab.label) {
                if webview.close().is_ok() {
                    closed += 1;
                }
            }
        }
        closed
    })?;
    persist(&app);
    Ok(closed)
}

#[tauri::command]
async fn set_focus(app: AppHandle, state: State<'_, Mutex<AppState>>, window_label: String, label: Option<String>) -> Result<Option<String>, String> {
    let focused = with_window(&state, &window_label, |win| {
        win.focused_label = match label {
            Some(l) if win.focused_label.as_deref() == Some(l.as_str()) => None,
            Some(l) if win.tabs.iter().any(|t| t.label == l) => Some(l),
            _ => None,
        };
        win.focused_label.clone()
    })?;
    schedule_relayout(&app, &window_label);
    Ok(focused)
}

#[tauri::command]
async fn get_layout(app: AppHandle, state: State<'_, Mutex<AppState>>, window_label: String, force_url_sync: Option<bool>) -> Result<LayoutInfo, String> {
    // Actualiza URLs guardadas con la navegación actual (persistencia),
    // pero no en cada sondeo (v0.6.5): preguntar la URL a 25-50
    // webviews cada 4 s + escribir disco trababa la app. Máximo cada
    // 15 s, o forzado al abrir el selector de grupo.
    use std::sync::atomic::{AtomicU64, Ordering};
    static LAST_URL_SYNC: AtomicU64 = AtomicU64::new(0);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let sync_urls = force_url_sync.unwrap_or(false)
        || now.saturating_sub(LAST_URL_SYNC.load(Ordering::Relaxed)) >= 60;
    if sync_urls {
        LAST_URL_SYNC.store(now, Ordering::Relaxed);
    }
    let mut changed = false;
    let layout = {
        let mut guard = state.lock().map_err(|_| "Estado bloqueado.".to_string())?;
        let win = guard
            .windows
            .iter_mut()
            .find(|w| w.label == window_label)
            .ok_or_else(|| "Esa ventana ya no existe.".to_string())?;
        for tab in win.tabs.iter_mut() {
            if !sync_urls { break; }
            if let Some(wv) = app.get_webview(&tab.label) {
                if let Ok(current) = wv.url() {
                    let current = current.to_string();
                    if current != tab.url && (current.starts_with("http://") || current.starts_with("https://")) {
                        tab.url = current;
                        changed = true;
                    }
                }
            }
        }
        LayoutInfo {
            tabs: win.tabs.clone(),
            focused_label: win.focused_label.clone(),
            preset: win.preset.clone(),
            scroll_y: win.scroll_y,
            control_bar_height: CONTROL_BAR_HEIGHT,
            header_height: HEADER_HEIGHT,
            gap: GAP,
            cell_scroll_w: CELL_SCROLL_W,
            max_tabs: MAX_TABS,
            window_label: win.label.clone(),
        }
    };
    if changed {
        persist(&app);
    }
    Ok(layout)
}

#[tauri::command]
async fn set_preset(app: AppHandle, state: State<'_, Mutex<AppState>>, window_label: String, preset: String) -> Result<String, String> {
    let preset = match preset.as_str() {
        "16:9" | "9:16" | "1:1" => preset,
        _ => "libre".to_string(),
    };
    with_window(&state, &window_label, |win| {
        win.preset = preset.clone();
        win.scroll_y = 0.0;
    })?;
    schedule_relayout(&app, &window_label);
    persist(&app);
    Ok(preset)
}

#[tauri::command]
async fn set_scroll(app: AppHandle, state: State<'_, Mutex<AppState>>, window_label: String, scroll_y: f64) -> Result<f64, String> {
    let (applied, changed) = with_window(&state, &window_label, |win| {
        let next = scroll_y.max(0.0);
        let changed = (win.scroll_y - next).abs() > 0.5;
        win.scroll_y = next;
        (win.scroll_y, changed)
    })?;
    if changed {
        schedule_relayout(&app, &window_label);
    }
    Ok(applied)
}

/// Abrir link en el navegador predeterminado de la Mac (v0.6.1).
#[tauri::command]
async fn open_external(url: String) -> Result<(), String> {
    let url = normalize_url(&url)?;
    std::process::Command::new("open")
        .arg(url.as_str())
        .spawn()
        .map_err(|e| format!("No se pudo abrir el navegador: {e}"))?;
    Ok(())
}

/// Navegar una pestaña existente a otra URL (selector de links, v0.6.1;
/// URL editable por celda, v0.6.9: también actualiza la URL guardada).
#[tauri::command]
async fn navigate_tab(app: AppHandle, state: State<'_, Mutex<AppState>>, window_label: String, label: String, url: String) -> Result<String, String> {
    let url = normalize_url(&url)?;
    let url_text = url.to_string();
    let label2 = label.clone();
    on_main(&app, move |app| {
        app.get_webview(&label2)
            .ok_or_else(|| "Esa pestaña ya no existe.".to_string())?
            .navigate(url)
            .map_err(|e| format!("No se pudo navegar la pestaña: {e}"))
    })??;
    let _ = with_window(&state, &window_label, |win| {
        if let Some(tab) = win.tabs.iter_mut().find(|t| t.label == label) {
            tab.url = url_text.clone();
        }
    });
    persist(&app);
    Ok(url_text)
}

/// Atrás/adelante por celda (v0.6.9). Tauri/WKWebView no expone
/// historial nativo; history.back()/forward() de la página sí.
#[tauri::command]
async fn tab_history(app: AppHandle, label: String, direction: String) -> Result<(), String> {
    let js = if direction == "back" { "history.back();" } else { "history.forward();" };
    on_main(&app, move |app| {
        app.get_webview(&label)
            .ok_or_else(|| "Esa pestaña ya no existe.".to_string())?
            .eval(js)
            .map_err(|e| format!("No se pudo navegar el historial: {e}"))
    })?
}

/// URL actual real de una pestaña (v0.6.9), sin esperar al sync de 60 s.
#[tauri::command]
async fn get_tab_url(app: AppHandle, label: String) -> Result<String, String> {
    on_main(&app, move |app| {
        let wv = app.get_webview(&label).ok_or_else(|| "Esa pestaña ya no existe.".to_string())?;
        wv.url().map(|u| u.to_string()).map_err(|e| format!("No se pudo leer la URL: {e}"))
    })?
}

#[derive(Serialize)]
struct TabSessionInfo {
    slot: u64,
    profile_window: u64,
    profile_slot: u64,
    url: String,
    host: String,
    name: String,
    suspended: bool,
}

/// Estado de sesión/cookies de una pestaña (v0.6.9): solo metadatos del
/// perfil persistente (ventana+slot). NUNCA valores de cookies.
#[tauri::command]
async fn tab_session_info(app: AppHandle, state: State<'_, Mutex<AppState>>, window_label: String, label: String) -> Result<TabSessionInfo, String> {
    let (tab, window_index) = {
        let guard = state.lock().map_err(|_| "Estado bloqueado.".to_string())?;
        let win = guard.windows.iter().find(|w| w.label == window_label)
            .ok_or_else(|| "Esa ventana ya no existe.".to_string())?;
        let tab = win.tabs.iter().find(|t| t.label == label).cloned()
            .ok_or_else(|| "Esa pestaña ya no existe.".to_string())?;
        (tab, win.index)
    };
    let (profile_window, profile_slot) = tab.effective_profile(window_index);
    let url = app.get_webview(&label)
        .and_then(|wv| wv.url().ok())
        .map(|u| u.to_string())
        .unwrap_or_else(|| tab.url.clone());
    let host = tauri::Url::parse(&url).ok()
        .and_then(|u| u.host_str().map(|h| h.to_string()))
        .unwrap_or_default();
    Ok(TabSessionInfo {
        slot: tab.slot,
        profile_window,
        profile_slot,
        url,
        host,
        name: tab.name.clone(),
        suspended: tab.suspended,
    })
}

/// Ocultar/mostrar pestañas para que el diálogo de links se vea
/// (los webviews nativos tapan el HTML de la cuadrícula).
#[tauri::command]
async fn set_tabs_visible(app: AppHandle, state: State<'_, Mutex<AppState>>, window_label: String, visible: bool) -> Result<(), String> {
    let labels: Vec<String> = with_window(&state, &window_label, |win| {
        win.tabs.iter().map(|t| t.label.clone()).collect()
    })?;
    if !visible {
        on_main(&app, move |app| {
            for label in &labels {
                invalidate_layout_cache(Some(label));
                if let Some(wv) = app.get_webview(label) {
                    let _ = wv.hide();
                }
            }
        })?;
    } else {
        // v0.6.10: relayout SÍNCRONO en hilo principal al cerrar modal.
        // Antes era diferido con sleep y las celdas quedaban en blanco
        // (headers sí, webviews ocultas) hasta el siguiente ciclo.
        // NO show() a todas: relayout muestra solo visibles recortadas.
        let label = window_label.clone();
        on_main(&app, move |app| {
            for l in &labels {
                invalidate_layout_cache(Some(l));
            }
            relayout(&app, &label);
        })?;
    }
    Ok(())
}

/// Silenciar pestaña (v0.6.6): WKWebView no expone mute nativo a Tauri;
/// se silencian los <audio>/<video> actuales y los que aparezcan
/// (MutationObserver). Mejor esfuerzo, documentado.
const MUTE_JS: &str = r#"
(() => {
  const apply = () => document.querySelectorAll('audio,video').forEach(m => { m.muted = true; });
  apply();
  if (!window.__museHubMuteObserver) {
    window.__museHubMuteObserver = new MutationObserver(apply);
    window.__museHubMuteObserver.observe(document.documentElement, { childList: true, subtree: true });
  }
  return 'muted';
})()
"#;

const UNMUTE_JS: &str = r#"
(() => {
  if (window.__museHubMuteObserver) { window.__museHubMuteObserver.disconnect(); window.__museHubMuteObserver = null; }
  document.querySelectorAll('audio,video').forEach(m => { m.muted = false; });
  return 'unmuted';
})()
"#;

fn is_muse_url(url: &tauri::Url) -> bool {
    matches!(url.host_str(), Some("muse.ai")) || url.host_str().map(|h| h.ends_with(".muse.ai")).unwrap_or(false)
}

#[derive(Serialize)]
struct BroadcastResult {
    total: usize,
    sent: usize,
    skipped: usize,
    details: Vec<String>,
}

/// JS de broadcast (v0.6.7): solo muse.ai. Busca el composer real
/// (textarea/contenteditable/role=textbox con placeholder Message),
/// inserta con execCommand+eventos, clic al botón send cercano o
/// Enter, y VERIFICA que el composer se limpió. El estado queda en
/// window.__museHubBroadcast para que Rust lo confirme en una segunda
/// pasada (eval_with_callback no espera promesas).
fn broadcast_js(message: &str, broadcast_id: &str) -> String {
    let msg = serde_json::to_string(message).unwrap_or_else(|_| "\"\"".into());
    let id = serde_json::to_string(broadcast_id).unwrap_or_else(|_| "\"\"".into());
    format!(r#"
(() => {{
  const ID = {id};
  const setState = (state, detail) => {{ window.__museHubBroadcast = {{ id: ID, state, detail: detail || '' }}; return state + (detail ? ':' + detail : ''); }};
  try {{
    if (!(location.hostname === 'muse.ai' || location.hostname.endsWith('.muse.ai'))) return setState('skip', 'no-muse');
    if (window.__museHubBroadcast && window.__museHubBroadcast.id === ID) return setState('skip', 'duplicado');
    const text = {msg};
    const visible = el => {{
      if (!el) return false;
      const r = el.getBoundingClientRect();
      const st = getComputedStyle(el);
      return r.width > 60 && r.height > 16 && st.display !== 'none' && st.visibility !== 'hidden' && st.opacity !== '0';
    }};
    const hintOf = el => [el.getAttribute('placeholder'), el.getAttribute('aria-label'),
      el.getAttribute('aria-placeholder'), el.getAttribute('data-placeholder'),
      el.getAttribute('data-testid')].filter(Boolean).join(' ').toLowerCase();
    const candidates = [...document.querySelectorAll('textarea, input[type="text"], [contenteditable="true"], [contenteditable=""], [role="textbox"]')]
      .filter(el => visible(el) && !el.disabled && !el.readOnly)
      .map(el => {{
        const hint = hintOf(el);
        const r = el.getBoundingClientRect();
        let score = r.bottom;
        if (hint.includes('message') || hint.includes('mensaje') || hint.includes('composer') || hint.includes('chat')) score += 100000;
        if (el.isContentEditable) score += 5000;
        if (el.tagName === 'TEXTAREA') score += 1000;
        if (hint.includes('search') || hint.includes('buscar')) score -= 200000;
        return {{ el, score }};
      }})
      .sort((a, b) => b.score - a.score);
    if (!candidates.length) return setState('error', 'sin-composer');
    const el = candidates[0].el;
    const readText = () => (el.tagName === 'TEXTAREA' || el.tagName === 'INPUT')
      ? el.value : (el.innerText || el.textContent || '');
    const current = readText().trim();
    if (current && current !== text.trim()) return setState('skip', 'composer-ocupado');
    el.focus();
    el.click();
    if (current !== text.trim()) {{
      if (el.tagName === 'TEXTAREA' || el.tagName === 'INPUT') {{
        const proto = el.tagName === 'TEXTAREA' ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
        const setter = Object.getOwnPropertyDescriptor(proto, 'value')?.set;
        if (setter) setter.call(el, text); else el.value = text;
        el.dispatchEvent(new InputEvent('beforeinput', {{ bubbles: true, cancelable: true, inputType: 'insertText', data: text }}));
        el.dispatchEvent(new InputEvent('input', {{ bubbles: true, inputType: 'insertText', data: text }}));
        el.dispatchEvent(new Event('change', {{ bubbles: true }}));
      }} else {{
        const sel = window.getSelection();
        sel.removeAllRanges();
        const range = document.createRange();
        range.selectNodeContents(el);
        sel.addRange(range);
        let inserted = false;
        try {{ inserted = document.execCommand('insertText', false, text); }} catch (e) {{}}
        if (!inserted || !readText().includes(text.slice(0, 20))) {{
          el.textContent = text;
          el.dispatchEvent(new InputEvent('beforeinput', {{ bubbles: true, cancelable: true, inputType: 'insertText', data: text }}));
          el.dispatchEvent(new InputEvent('input', {{ bubbles: true, inputType: 'insertText', data: text }}));
        }}
      }}
    }}
    if (!readText().includes(text.slice(0, 20))) return setState('error', 'composer-no-acepto-texto');
    setState('pending', 'escrito');
    const findSend = () => {{
      let node = el;
      for (let depth = 0; depth < 8 && node; depth++, node = node.parentElement) {{
        const btns = [...node.querySelectorAll('button')].filter(b => !b.disabled && visible(b));
        const send = btns.find(b => {{
          const hint = [b.getAttribute('aria-label'), b.title, b.getAttribute('data-testid'), b.textContent]
            .filter(Boolean).join(' ').toLowerCase();
          return (hint.includes('send') || hint.includes('enviar')) && !hint.includes('attach');
        }});
        if (send) return send;
      }}
      return null;
    }};
    const pressEnter = () => {{
      for (const type of ['keydown', 'keypress', 'keyup']) {{
        el.dispatchEvent(new KeyboardEvent(type, {{ key: 'Enter', code: 'Enter', keyCode: 13, which: 13, bubbles: true, cancelable: true, composed: true }}));
      }}
    }};
    const attempt = (n) => {{
      if (!readText().trim()) {{ setState('ok', 'enviado'); return; }}
      const send = findSend();
      if (send) send.click(); else pressEnter();
      setTimeout(() => {{
        if (!readText().trim()) setState('ok', send ? 'enviado-boton' : 'enviado-enter');
        else if (n < 3) attempt(n + 1);
        else setState('error', 'no-se-envio-composer-sigue-con-texto');
      }}, 450);
    }};
    setTimeout(() => attempt(0), 150);
    return 'pending:escrito';
  }} catch (e) {{
    return setState('error', String(e && e.message || e));
  }}
}})()
"#)
}

fn broadcast_check_js(broadcast_id: &str) -> String {
    let id = serde_json::to_string(broadcast_id).unwrap_or_else(|_| "\"\"".into());
    format!(
        "(() => {{ const b = window.__museHubBroadcast; if (!b || b.id !== {id}) return 'error:sin-estado'; return b.state + (b.detail ? ':' + b.detail : ''); }})()"
    )
}

fn parse_eval_string(raw: &str) -> String {
    match serde_json::from_str::<serde_json::Value>(raw) {
        Ok(serde_json::Value::String(s)) => s,
        Ok(v) => v.to_string(),
        Err(_) => raw.to_string(),
    }
}

/// Enviar a todas / seleccionadas (v0.6.6). Solo pestañas muse.ai de
/// ESTA ventana; `labels` vacío/None = todas. Reporta enviadas y
/// saltadas con motivo por pestaña.
static BROADCAST_CANCEL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static BROADCAST_RUNNING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static BROADCAST_PAUSED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Tiempo entre pestañas del drip, en ms (v0.6.8, ajustable en vivo).
static BROADCAST_DELAY_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(2000);

fn clamp_delay_ms(delay_secs: f64) -> u64 {
    if !delay_secs.is_finite() { return 2000; }
    (delay_secs.clamp(0.0, 60.0) * 1000.0) as u64
}

#[tauri::command]
async fn broadcast_pause(paused: bool) -> Result<(), String> {
    BROADCAST_PAUSED.store(paused, std::sync::atomic::Ordering::Relaxed);
    Ok(())
}

#[tauri::command]
async fn broadcast_set_delay(delay_secs: f64) -> Result<(), String> {
    BROADCAST_DELAY_MS.store(clamp_delay_ms(delay_secs), std::sync::atomic::Ordering::Relaxed);
    Ok(())
}

#[tauri::command]
async fn broadcast_cancel() -> Result<(), String> {
    BROADCAST_CANCEL.store(true, std::sync::atomic::Ordering::Relaxed);
    Ok(())
}

/// Broadcast gota a gota (v0.6.7, pedido Damian tras crash): UNA
/// pestaña cada ~1-2 s, nunca eval simultáneos en 25-50 webviews.
/// Corre en hilo propio, emite progreso y se puede cancelar. Si una
/// pestaña falla, sigue con las demás.
#[tauri::command]
async fn broadcast_message(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    window_label: String,
    message: String,
    labels: Option<Vec<String>>,
    delay_secs: Option<f64>,
) -> Result<BroadcastResult, String> {
    let message = message.trim().to_string();
    if message.is_empty() { return Err("Escribe el mensaje primero.".into()); }
    if message.chars().count() > 4000 { return Err("Mensaje demasiado largo (máx. 4000 caracteres).".into()); }
    if BROADCAST_RUNNING.swap(true, std::sync::atomic::Ordering::Relaxed) {
        return Err("Ya hay un envío en curso; cancélalo o espera a que termine.".into());
    }
    BROADCAST_CANCEL.store(false, std::sync::atomic::Ordering::Relaxed);
    BROADCAST_PAUSED.store(false, std::sync::atomic::Ordering::Relaxed);
    if let Some(secs) = delay_secs {
        BROADCAST_DELAY_MS.store(clamp_delay_ms(secs), std::sync::atomic::Ordering::Relaxed);
    }
    let tabs: Vec<TabInfo> = with_window(&state, &window_label, |win| win.tabs.clone())?;
    let selected: Vec<TabInfo> = match &labels {
        Some(list) if !list.is_empty() => tabs.into_iter().filter(|t| list.contains(&t.label)).collect(),
        _ => tabs,
    };
    let total = selected.len();
    if total == 0 {
        BROADCAST_RUNNING.store(false, std::sync::atomic::Ordering::Relaxed);
        return Err("No hay pestañas seleccionadas.".into());
    }
    use std::sync::atomic::{AtomicU64, Ordering};
    static BROADCAST_SEQ: AtomicU64 = AtomicU64::new(1);
    let broadcast_id = format!("b{}-{}",
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0),
        BROADCAST_SEQ.fetch_add(1, Ordering::Relaxed));
    let js = broadcast_js(&message, &broadcast_id);
    let check_js = broadcast_check_js(&broadcast_id);
    let handle = app.clone();
    std::thread::spawn(move || {
        let mut sent = 0usize;
        let mut details: Vec<String> = Vec::new();
        let mut cancelled = false;
        for (i, tab) in selected.iter().enumerate() {
            // Pausa (v0.6.8): espera sin enviar; cancelar sigue funcionando.
            let mut announced_pause = false;
            while BROADCAST_PAUSED.load(Ordering::Relaxed) && !BROADCAST_CANCEL.load(Ordering::Relaxed) {
                if !announced_pause {
                    announced_pause = true;
                    let _ = handle.emit_to(&window_label, "broadcast-progress", serde_json::json!({
                        "done": i, "total": total, "sent": sent,
                        "detail": "pausado", "finished": false, "cancelled": false,
                    }));
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            if BROADCAST_CANCEL.load(Ordering::Relaxed) { cancelled = true; break; }
            let detail = drip_one(&handle, tab, &js, &check_js);
            if detail.contains(": ok:") { sent += 1; }
            details.push(detail.clone());
            let _ = handle.emit_to(&window_label, "broadcast-progress", serde_json::json!({
                "done": i + 1, "total": total, "sent": sent,
                "detail": detail, "finished": false, "cancelled": false,
            }));
            // Gota a gota: tiempo intermedio configurable en vivo
            // (v0.6.8); pausar congela la cuenta, cancelar corta.
            if i + 1 < total {
                let mut waited_ms: u64 = 0;
                loop {
                    if BROADCAST_CANCEL.load(Ordering::Relaxed) { break; }
                    if waited_ms >= BROADCAST_DELAY_MS.load(Ordering::Relaxed) { break; }
                    std::thread::sleep(std::time::Duration::from_millis(100));
                    if !BROADCAST_PAUSED.load(Ordering::Relaxed) { waited_ms += 100; }
                }
            }
        }
        BROADCAST_RUNNING.store(false, Ordering::Relaxed);
        let _ = handle.emit_to(&window_label, "broadcast-progress", serde_json::json!({
            "done": details.len(), "total": total, "sent": sent,
            "detail": if cancelled { "cancelado".to_string() } else { "terminado".to_string() },
            "details": details, "finished": true, "cancelled": cancelled,
        }));
    });
    Ok(BroadcastResult { total, sent: 0, skipped: total, details: vec!["iniciado".into()] })
}

fn drip_one(app: &AppHandle, tab: &TabInfo, js: &str, check_js: &str) -> String {
    if tab.suspended { return format!("Pestaña {}: skip:suspendida", tab.slot); }
    let (tx, rx) = std::sync::mpsc::channel::<String>();
    let label = tab.label.clone();
    let js = js.to_string();
    let injected = on_main(app, move |app| {
        let Some(wv) = app.get_webview(&label) else { return "error:no-existe".to_string() };
        match wv.url() {
            Ok(url) if is_muse_url(&url) => {}
            Ok(url) => return format!("skip:no-muse-{}", url.host_str().unwrap_or("")),
            Err(_) => return "error:url-desconocida".to_string(),
        }
        match wv.eval_with_callback(js, move |raw| { let _ = tx.send(parse_eval_string(&raw)); }) {
            Ok(()) => "injected".to_string(),
            Err(_) => "error:no-se-pudo-inyectar".to_string(),
        }
    });
    match injected {
        Ok(s) if s == "injected" => {}
        Ok(s) => return format!("Pestaña {}: {s}", tab.slot),
        Err(e) => return format!("Pestaña {}: error:{e}", tab.slot),
    }
    let first = rx.recv_timeout(std::time::Duration::from_secs(3))
        .unwrap_or_else(|_| "error:timeout-inyeccion".to_string());
    if !first.starts_with("pending") {
        return format!("Pestaña {}: {first}", tab.slot);
    }
    // Esperar a que el JS intente enviar (botón/Enter + verificación).
    std::thread::sleep(std::time::Duration::from_millis(1400));
    let (tx2, rx2) = std::sync::mpsc::channel::<String>();
    let label = tab.label.clone();
    let check_js = check_js.to_string();
    let _ = on_main(app, move |app| {
        if let Some(wv) = app.get_webview(&label) {
            let _ = wv.eval_with_callback(check_js, move |raw| { let _ = tx2.send(parse_eval_string(&raw)); });
        }
    });
    let result = rx2.recv_timeout(std::time::Duration::from_secs(3))
        .unwrap_or_else(|_| "error:timeout-verificacion".to_string());
    format!("Pestaña {}: {result}", tab.slot)
}

#[derive(Serialize)]
struct TabStatus {
    slot: u64,
    label: String,
    name: String,
    url: String,
    host: String,
    is_muse: bool,
    composer: bool,
    busy: bool,
    expired: bool,
    email: String,
    suspended: bool,
    muted: bool,
    detail: String,
}

const STATUS_JS: &str = r#"
(() => {
  try {
    const text = (document.body && document.body.innerText || '').slice(0, 20000);
    const lower = text.toLowerCase();
    const emailMatch = text.match(/[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}/);
    const composer = !!document.querySelector('textarea, [contenteditable="true"], [role="textbox"]');
    const busy = lower.includes('stop task') || lower.includes('detener tarea') || !!document.querySelector('[aria-label*="Stop" i]');
    const expired = !composer && (lower.includes('sign in') || lower.includes('log in') || lower.includes('iniciar sesión') || lower.includes('inicia sesión'));
    return JSON.stringify({ composer, busy, expired, email: emailMatch ? emailMatch[0] : '', title: document.title || '' });
  } catch (e) {
    return JSON.stringify({ composer: false, busy: false, expired: false, email: '', title: '', error: String(e) });
  }
})()
"#;

/// Panel de estado (v0.6.6): composer, ocupada, sesión caducada
/// (heurística) y correo visible para nombrar la pestaña sola.
#[tauri::command]
async fn check_tabs_status(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    window_label: String,
) -> Result<Vec<TabStatus>, String> {
    let tabs: Vec<TabInfo> = with_window(&state, &window_label, |win| win.tabs.clone())?;
    let (tx, rx) = std::sync::mpsc::channel::<(u64, String)>();
    let mut statuses: Vec<TabStatus> = on_main(&app, move |app| {
        let mut out: Vec<TabStatus> = Vec::new();
        for tab in &tabs {
            let mut st = TabStatus {
                slot: tab.slot,
                label: tab.label.clone(),
                name: tab.name.clone(),
                url: tab.url.clone(),
                host: String::new(),
                is_muse: false,
                composer: false,
                busy: false,
                expired: false,
                email: String::new(),
                suspended: tab.suspended,
                muted: tab.muted,
                detail: String::new(),
            };
            if tab.suspended {
                st.detail = "suspendida".into();
                out.push(st);
                continue;
            }
            let Some(wv) = app.get_webview(&tab.label) else {
                st.detail = "no existe".into();
                out.push(st);
                continue;
            };
            if let Ok(url) = wv.url() {
                st.url = url.to_string();
                st.host = url.host_str().unwrap_or("").to_string();
                st.is_muse = is_muse_url(&url);
            }
            let sender = tx.clone();
            let slot = tab.slot;
            let _ = wv.eval_with_callback(STATUS_JS, move |raw| {
                let _ = sender.send((slot, parse_eval_string(&raw)));
            });
            out.push(st);
        }
        out
    })?;
    let expected = statuses.iter().filter(|s| !s.suspended && s.detail.is_empty()).count();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(4);
    let mut received = 0usize;
    while received < expected {
        let Some(remaining) = deadline.checked_duration_since(std::time::Instant::now()) else { break };
        match rx.recv_timeout(remaining) {
            Ok((slot, raw)) => {
                received += 1;
                if let Some(st) = statuses.iter_mut().find(|s| s.slot == slot) {
                    if let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) {
                        st.composer = v.get("composer").and_then(|x| x.as_bool()).unwrap_or(false);
                        st.busy = v.get("busy").and_then(|x| x.as_bool()).unwrap_or(false);
                        st.expired = v.get("expired").and_then(|x| x.as_bool()).unwrap_or(false);
                        st.email = v.get("email").and_then(|x| x.as_str()).unwrap_or("").to_string();
                    } else {
                        st.detail = "sin datos".into();
                    }
                }
            }
            Err(_) => break,
        }
    }
    // Nombre automático por correo detectado.
    let mut changed = false;
    let _ = with_window(&state, &window_label, |win| {
        for st in &statuses {
            if !st.email.is_empty() {
                if let Some(tab) = win.tabs.iter_mut().find(|t| t.label == st.label) {
                    if tab.name != st.email {
                        tab.name = st.email.clone();
                        changed = true;
                    }
                }
            }
        }
    });
    if changed {
        persist(&app);
        for st in statuses.iter_mut() {
            if !st.email.is_empty() {
                st.name = st.email.clone();
            }
        }
    }
    Ok(statuses)
}

#[tauri::command]
async fn reload_all(app: AppHandle, state: State<'_, Mutex<AppState>>, window_label: String) -> Result<u32, String> {
    let tabs: Vec<TabInfo> = with_window(&state, &window_label, |win| win.tabs.clone())?;
    on_main(&app, move |app| {
        let mut n = 0;
        for tab in &tabs {
            if tab.suspended { continue; }
            if let Some(wv) = app.get_webview(&tab.label) {
                if wv.reload().is_ok() { n += 1; }
            }
        }
        n
    })
}

#[tauri::command]
async fn open_url_all(app: AppHandle, state: State<'_, Mutex<AppState>>, window_label: String, url: String) -> Result<u32, String> {
    let url = normalize_url(&url)?;
    let tabs: Vec<TabInfo> = with_window(&state, &window_label, |win| win.tabs.clone())?;
    let url2 = url.clone();
    let n = on_main(&app, move |app| {
        let mut n = 0;
        for tab in &tabs {
            if let Some(wv) = app.get_webview(&tab.label) {
                if wv.navigate(url2.clone()).is_ok() { n += 1; }
            }
        }
        n
    })?;
    let _ = with_window(&state, &window_label, |win| {
        for tab in win.tabs.iter_mut() {
            tab.url = url.to_string();
            tab.suspended = false;
        }
    });
    persist(&app);
    Ok(n)
}

/// Cerrar duplicadas (v0.6.6): SOLO misma URL + mismo nombre/correo.
/// Nunca por URL sola: 25 cuentas Muse comparten muse.ai.
#[tauri::command]
async fn close_duplicates(app: AppHandle, state: State<'_, Mutex<AppState>>, window_label: String) -> Result<u32, String> {
    let removed: Vec<TabInfo> = with_window(&state, &window_label, |win| {
        let mut seen: HashSet<(String, String)> = HashSet::new();
        let mut keep = Vec::new();
        let mut removed = Vec::new();
        for tab in win.tabs.drain(..) {
            let key = (tab.url.clone(), tab.name.to_lowercase());
            if !tab.name.is_empty() && !seen.insert(key) {
                removed.push(tab);
            } else {
                keep.push(tab);
            }
        }
        win.tabs = keep;
        removed
    })?;
    let count = removed.len() as u32;
    if count > 0 {
        on_main(&app, move |app| {
            for tab in &removed {
                invalidate_layout_cache(Some(&tab.label));
                if let Some(wv) = app.get_webview(&tab.label) {
                    let _ = wv.close();
                }
            }
        })?;
        schedule_relayout(&app, &window_label);
        persist(&app);
    }
    Ok(count)
}

#[tauri::command]
async fn duplicate_tab(app: AppHandle, state: State<'_, Mutex<AppState>>, window_label: String, label: String) -> Result<u64, String> {
    let (tab, index) = with_window(&state, &window_label, |win| {
        let source = win.tabs.iter().find(|t| t.label == label).cloned();
        match (source, win.free_slot()) {
            (Some(src), Some(slot)) => {
                let tab = TabInfo {
                    slot,
                    label: tab_label(&win.label, slot),
                    zoom: src.zoom,
                    url: src.url,
                    profile_index: 0,
                    profile_slot: 0,
                    name: String::new(),
                    tag: src.tag,
                    color: src.color,
                    muted: src.muted,
                    suspended: false,
                };
                win.tabs.push(tab.clone());
                win.tabs.sort_by_key(|t| t.slot);
                Ok((tab, win.index))
            }
            (None, _) => Err("Esa pestaña ya no existe.".to_string()),
            (_, None) => Err(format!("Ya llegaste al límite de {MAX_TABS} pestañas.")),
        }
    })??;
    let slot = tab.slot;
    spawn_tabs_staggered(&app, &window_label, &[tab], index);
    persist(&app);
    Ok(slot)
}

#[tauri::command]
async fn set_tab_meta(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    window_label: String,
    label: String,
    name: String,
    tag: String,
    color: String,
) -> Result<(), String> {
    with_window(&state, &window_label, |win| {
        if let Some(tab) = win.tabs.iter_mut().find(|t| t.label == label) {
            tab.name = name.chars().take(120).collect();
            tab.tag = tag.chars().take(60).collect();
            tab.color = if color.starts_with('#') && color.len() <= 9 { color } else { String::new() };
        }
    })?;
    persist(&app);
    Ok(())
}

#[tauri::command]
async fn suspend_tab(app: AppHandle, state: State<'_, Mutex<AppState>>, window_label: String, label: String, suspend: bool) -> Result<(), String> {
    let url = with_window(&state, &window_label, |win| {
        let mut url = String::new();
        if let Some(tab) = win.tabs.iter_mut().find(|t| t.label == label) {
            tab.suspended = suspend;
            url = tab.url.clone();
        }
        url
    })?;
    let label2 = label.clone();
    on_main(&app, move |app| {
        if let Some(wv) = app.get_webview(&label2) {
            let target = if suspend {
                tauri::Url::parse("about:blank").map_err(|e| e.to_string())?
            } else {
                normalize_url(&url)?
            };
            wv.navigate(target).map_err(|e| format!("No se pudo suspender/reanudar: {e}"))?;
        }
        Ok::<(), String>(())
    })??;
    persist(&app);
    Ok(())
}

#[tauri::command]
async fn suspend_inactive(app: AppHandle, state: State<'_, Mutex<AppState>>, window_label: String) -> Result<u32, String> {
    let labels: Vec<String> = with_window(&state, &window_label, |win| {
        let keep = win.focused_label.clone()
            .or_else(|| win.tabs.first().map(|t| t.label.clone()));
        let mut labels = Vec::new();
        for tab in win.tabs.iter_mut() {
            if Some(&tab.label) != keep.as_ref() && !tab.suspended {
                tab.suspended = true;
                labels.push(tab.label.clone());
            }
        }
        labels
    })?;
    let count = labels.len() as u32;
    if count > 0 {
        on_main(&app, move |app| {
            if let Ok(blank) = tauri::Url::parse("about:blank") {
                for label in &labels {
                    if let Some(wv) = app.get_webview(label) {
                        let _ = wv.navigate(blank.clone());
                    }
                }
            }
        })?;
        persist(&app);
    }
    Ok(count)
}

#[tauri::command]
async fn set_tab_muted(app: AppHandle, state: State<'_, Mutex<AppState>>, window_label: String, label: String, muted: bool) -> Result<(), String> {
    with_window(&state, &window_label, |win| {
        if let Some(tab) = win.tabs.iter_mut().find(|t| t.label == label) {
            tab.muted = muted;
        }
    })?;
    let label2 = label.clone();
    on_main(&app, move |app| {
        if let Some(wv) = app.get_webview(&label2) {
            let _ = wv.eval(if muted { MUTE_JS } else { UNMUTE_JS });
        }
    })?;
    persist(&app);
    Ok(())
}

#[tauri::command]
async fn open_tabs_with_urls(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    window_label: String,
    urls: Vec<String>,
    names: Option<Vec<String>>,
) -> Result<u32, String> {
    let names = names.unwrap_or_default();
    let (jobs, index) = with_window(&state, &window_label, |win| {
        let mut jobs = Vec::new();
        for (i, raw) in urls.iter().enumerate() {
            if win.tabs.len() >= MAX_TABS { break; }
            let Ok(url) = normalize_url(raw) else { continue };
            let Some(slot) = win.free_slot() else { break };
            let mut tab = TabInfo::new(slot, tab_label(&win.label, slot), url.to_string());
            if let Some(name) = names.get(i) {
                tab.name = name.chars().take(120).collect();
            }
            win.tabs.push(tab.clone());
            jobs.push(tab);
        }
        win.tabs.sort_by_key(|t| t.slot);
        (jobs, win.index)
    })?;
    let opened = jobs.len() as u32;
    if opened > 0 {
        spawn_tabs_staggered(&app, &window_label, &jobs, index);
        persist(&app);
    }
    Ok(opened)
}

/// Grupo guardado (v0.6.6): ventana nueva con URLs/nombres guardados.
#[tauri::command]
async fn open_group_urls(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    urls: Vec<String>,
    names: Option<Vec<String>>,
    preset: Option<String>,
) -> Result<String, String> {
    let names = names.unwrap_or_default();
    let (label, index) = {
        let guard = state.lock().map_err(|_| "Estado bloqueado.".to_string())?;
        (format!("grupo-{}", guard.next_group), guard.next_group)
    };
    let label2 = label.clone();
    on_main(&app, move |app| {
        WebviewWindowBuilder::new(&app, &label2, WebviewUrl::App("index.html".into()))
            .title(format!("Muse Hub — Grupo {index}"))
            .inner_size(1400.0, 900.0)
            .min_inner_size(800.0, 600.0)
            .build()
            .map(|_| ())
            .map_err(|e| format!("No se pudo crear la ventana del grupo: {e}"))
    })??;
    let jobs = {
        let mut guard = state.lock().map_err(|_| "Estado bloqueado.".to_string())?;
        guard.next_group = guard.next_group.max(index + 1);
        let mut win = WindowState::new(&label, index);
        if let Some(p) = preset {
            if matches!(p.as_str(), "16:9" | "9:16" | "1:1") {
                win.preset = p;
            }
        }
        let mut jobs = Vec::new();
        for (i, raw) in urls.iter().take(MAX_TABS).enumerate() {
            let Ok(url) = normalize_url(raw) else { continue };
            let slot = jobs.len() as u64 + 1;
            let mut tab = TabInfo::new(slot, tab_label(&label, slot), url.to_string());
            if let Some(name) = names.get(i) {
                tab.name = name.chars().take(120).collect();
            }
            win.tabs.push(tab.clone());
            jobs.push(tab);
        }
        guard.windows.push(win);
        jobs
    };
    watch_resize(&app, &label);
    spawn_tabs_staggered(&app, &label, &jobs, index);
    persist(&app);
    Ok(label)
}

#[cfg(test)]
mod broadcast_tests {
    use super::*;

    #[test]
    fn muse_host_check() {
        assert!(is_muse_url(&tauri::Url::parse("https://muse.ai/chat").unwrap()));
        assert!(is_muse_url(&tauri::Url::parse("https://app.muse.ai/").unwrap()));
        assert!(!is_muse_url(&tauri::Url::parse("https://muse.ai.evil.com/").unwrap()));
        assert!(!is_muse_url(&tauri::Url::parse("https://example.com/").unwrap()));
    }

    #[test]
    fn connector_popups_allowed_in_app() {
        for u in [
            "about:blank",
            "https://agent.meta.ai/connectors/connect/gmail",
            "https://muse.ai/connectors/connect/google_drive",
            "https://accounts.google.com/o/oauth2/v2/auth?client_id=x",
            "https://accounts.google.com/signin",
        ] {
            assert!(is_oauth_popup(&tauri::Url::parse(u).unwrap()), "{u}");
        }
        assert!(!is_oauth_popup(&tauri::Url::parse("https://example.com/articulo").unwrap()));
        assert!(!is_oauth_popup(&tauri::Url::parse("https://youtube.com/watch?v=x").unwrap()));
    }

    #[test]
    fn broadcast_js_escapes_message() {
        let js = broadcast_js("hola \"mundo\"\n</script>", "b1");
        assert!(js.contains("\\\"mundo\\\""));
        assert!(js.contains("sin-composer"));
        assert!(js.contains("composer-no-acepto-texto"));
        assert!(js.contains("composer-ocupado"));
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .manage(Mutex::new(AppState::default()))
        .setup(|app| {
            // Restaurar estado guardado (v0.6.0): ventanas y pestañas.
            let restored = load_state(app.handle());
            let windows = restored.windows.clone();
            *app.state::<Mutex<AppState>>().lock().unwrap() = restored;
            for win in &windows {
                if win.label != "main" && app.get_window(&win.label).is_none() {
                    let _ = WebviewWindowBuilder::new(app.handle(), &win.label, WebviewUrl::App("index.html".into()))
                        .title(format!("Muse Hub — Grupo {}", win.index))
                        .inner_size(1400.0, 900.0)
                        .min_inner_size(800.0, 600.0)
                        .build();
                }
                watch_resize(app.handle(), &win.label);
                spawn_tabs_staggered(app.handle(), &win.label, &win.tabs, win.index);
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            open_tabs,
            open_group,
            open_group_with_tabs,
            scroll_tab,
            close_tab,
            refresh_tab,
            clear_tab_data,
            set_tab_zoom,
            close_all,
            set_focus,
            set_preset,
            set_scroll,
            open_external,
            navigate_tab,
            tab_history,
            get_tab_url,
            tab_session_info,
            set_tabs_visible,
            broadcast_message,
            broadcast_cancel,
            broadcast_pause,
            broadcast_set_delay,
            check_tabs_status,
            reload_all,
            open_url_all,
            close_duplicates,
            duplicate_tab,
            set_tab_meta,
            suspend_tab,
            suspend_inactive,
            set_tab_muted,
            open_tabs_with_urls,
            open_group_urls,
            get_layout
        ])
        .run(tauri::generate_context!())
        .expect("error al iniciar Muse Hub");
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use super::*;

    #[test]
    fn profile_ids_stable_and_unique() {
        assert_eq!(profile_id(1, 1), profile_id(1, 1));
        // Principal conserva los perfiles de v0.3-v0.5 (slot directo).
        let mut seen = HashSet::new();
        for index in 1..=4u64 {
            for slot in 1..=MAX_TABS as u64 {
                assert!(seen.insert(profile_id(index, slot)));
            }
        }
    }

    #[test]
    fn normalize_url_accepts_and_rejects() {
        assert_eq!(normalize_url("ejemplo.com").unwrap().as_str(), "https://ejemplo.com/");
        assert!(normalize_url("  ").is_err());
        assert!(normalize_url("javascript:alert(1)").is_err());
    }

    #[test]
    fn grid_and_presets() {
        assert_eq!(grid_dims(50), (8, 7));
        assert!(content_height(20, None, 1000.0, 800.0, "9:16") > 800.0);
        let rects = cell_rects(4, Some(1), 1000.0, 800.0, "libre");
        assert_eq!(rects[1], (0.0, 0.0, 720.0, 800.0));
    }

    #[test]
    fn state_roundtrip() {
        let mut state = AppState::default();
        state.windows[0].tabs.push(TabInfo::new(1, "tab-1".into(), "https://muse.ai/".into()));
        let json = serde_json::to_string(&state).unwrap();
        let back: AppState = serde_json::from_str(&json).unwrap();
        assert_eq!(back.windows[0].tabs.len(), 1);
        assert_eq!(back.next_group, 2);
    }
}
