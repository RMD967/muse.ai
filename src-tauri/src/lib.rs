//! Muse Hub v0.6.1: cuadrícula de pestañas por ventana, cada pestaña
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

const CONTROL_BAR_HEIGHT: f64 = 104.0;
const HEADER_HEIGHT: f64 = 36.0;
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
    if let Some(path) = state_path(app) {
        if let Ok(json) = serde_json::to_string_pretty(state) {
            let _ = std::fs::write(path, json);
        }
    }
}

fn load_state(app: &AppHandle) -> AppState {
    if let Some(path) = state_path(app) {
        if let Ok(text) = std::fs::read_to_string(&path) {
            if let Ok(mut state) = serde_json::from_str::<AppState>(&text) {
                if !state.windows.iter().any(|w| w.label == "main") {
                    state.windows.insert(0, WindowState::new("main", 1));
                }
                return state;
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
    static PENDING: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    let pending = PENDING.get_or_init(|| Mutex::new(HashSet::new()));
    {
        let Ok(mut guard) = pending.lock() else { return };
        if !guard.insert(window_label.to_string()) {
            return; // ya hay uno en cola: coalescer
        }
    }
    let handle = app.clone();
    let label = window_label.to_string();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(16));
        if let Ok(mut guard) = pending.lock() {
            guard.remove(&label);
        }
        let h = handle.clone();
        let l = label.clone();
        let _ = handle.run_on_main_thread(move || relayout(&h, &l));
    });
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
        let x = cx + GAP / 2.0;
        // Encabezado fijo: si la celda está parcial arriba, el webview
        // empieza debajo del encabezado pegado al borde (HEADER_HEIGHT).
        let header_top = (cell_top + GAP / 2.0).clamp(0.0, (area_height - HEADER_HEIGHT).max(0.0));
        let mut y = CONTROL_BAR_HEIGHT + header_top + HEADER_HEIGHT;
        // Ancho menos la franja de scroll individual de la celda.
        let w = (cw - GAP - CELL_SCROLL_W).max(1.0);
        let mut h = (CONTROL_BAR_HEIGHT + cell_bottom - GAP / 2.0 - y).max(1.0);
        if y < CONTROL_BAR_HEIGHT + HEADER_HEIGHT {
            h = (h - (CONTROL_BAR_HEIGHT + HEADER_HEIGHT - y)).max(1.0);
            y = CONTROL_BAR_HEIGHT + HEADER_HEIGHT;
        }
        if ![x, y, w, h].iter().all(|v| v.is_finite()) || w < 1.0 || h < 1.0 {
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
    let host = url.host_str().unwrap_or("");
    let path = url.path().to_ascii_lowercase();
    host == "accounts.google.com"
        || host.ends_with(".google.com") && path.contains("oauth")
        || host.contains("leadconnector")
        || host.contains("gohighlevel")
        || path.contains("/oauth")
        || path.contains("/authorize")
        || path.contains("/login")
        || path.contains("/signin")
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
    if url.scheme() != "http" && url.scheme() != "https" {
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
        let profile = profile_id(window_index, tab.slot);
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
            // Webview nuevo: su rect real es 100x100, no el cacheado.
            invalidate_layout_cache(Some(&tab.label));
            opened += 1;
            if (tab.zoom - 1.0).abs() > f64::EPSILON {
                if let Some(wv) = app.get_webview(&tab.label) {
                    let _ = wv.set_zoom(tab.zoom);
                }
            }
        }
    }
    relayout(app, window_label);
    opened
}

fn watch_resize(app: &AppHandle, window_label: &str) {
    if let Some(window) = app.get_window(window_label) {
        let handle = app.clone();
        let label = window_label.to_string();
        window.on_window_event(move |event| {
            if let WindowEvent::Resized(_) = event {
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
            let tab = TabInfo {
                slot,
                label: tab_label(&win.label, slot),
                zoom: 1.0,
                url: url.to_string(),
            };
            win.tabs.push(tab.clone());
            jobs.push(tab);
        }
        win.tabs.sort_by_key(|t| t.slot);
        (jobs, win.index)
    })?;
    if jobs.is_empty() {
        return Err(format!("Ya llegaste al límite de {MAX_TABS} pestañas en esta ventana."));
    }
    let opened = spawn_tabs(&app, &window_label, &jobs, index);
    if opened < jobs.len() as u32 {
        let failed: Vec<String> = jobs.iter().filter(|t| app.get_webview(&t.label).is_none()).map(|t| t.label.clone()).collect();
        let _ = with_window(&state, &window_label, |win| win.tabs.retain(|t| !failed.contains(&t.label)));
        if opened == 0 {
            return Err("No se pudo abrir la pestaña.".into());
        }
    }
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
            let tab = TabInfo { slot, label: tab_label(&label, slot), zoom: 1.0, url: url.to_string() };
            win.tabs.push(tab.clone());
            jobs.push(tab);
        }
        guard.windows.push(win);
        (label, index, jobs)
    };
    WebviewWindowBuilder::new(&app, &label, WebviewUrl::App("index.html".into()))
        .title(format!("Muse Hub — Grupo {index}"))
        .inner_size(1400.0, 900.0)
        .min_inner_size(800.0, 600.0)
        .build()
        .map_err(|e| format!("No se pudo crear la ventana del grupo: {e}"))?;
    watch_resize(&app, &label);
    spawn_tabs(&app, &label, &jobs, index);
    persist(&app);
    Ok(label)
}

/// Scroll individual de una celda (v0.6.0): desplaza solo la página de
/// esa pestaña. delta en píxeles de arrastre; se amplifica x3.
#[tauri::command]
async fn scroll_tab(app: AppHandle, label: String, delta_y: f64) -> Result<(), String> {
    let webview = app.get_webview(&label).ok_or_else(|| "Esa pestaña ya no existe.".to_string())?;
    let dy = (delta_y * 3.0).round();
    webview
        .eval(format!("window.scrollBy(0, {dy});"))
        .map_err(|e| format!("No se pudo desplazar la pestaña: {e}"))
}

#[tauri::command]
async fn close_tab(app: AppHandle, state: State<'_, Mutex<AppState>>, window_label: String, label: String) -> Result<(), String> {
    with_window(&state, &window_label, |win| {
        win.tabs.retain(|t| t.label != label);
        if win.focused_label.as_deref() == Some(label.as_str()) {
            win.focused_label = None;
        }
    })?;
    invalidate_layout_cache(Some(&label));
    if let Some(webview) = app.get_webview(&label) {
        webview.close().map_err(|e| format!("No se pudo cerrar la pestaña: {e}"))?;
    }
    relayout(&app, &window_label);
    persist(&app);
    Ok(())
}

#[tauri::command]
async fn refresh_tab(app: AppHandle, label: String) -> Result<(), String> {
    app.get_webview(&label)
        .ok_or_else(|| "Esa pestaña ya no existe.".to_string())?
        .reload()
        .map_err(|e| format!("No se pudo refrescar la pestaña: {e}"))
}

#[tauri::command]
async fn clear_tab_data(app: AppHandle, label: String) -> Result<(), String> {
    let webview = app.get_webview(&label).ok_or_else(|| "Esa pestaña ya no existe.".to_string())?;
    webview.clear_all_browsing_data().map_err(|e| format!("No se pudieron borrar los datos: {e}"))?;
    let _ = webview.reload();
    Ok(())
}

#[tauri::command]
async fn set_tab_zoom(app: AppHandle, state: State<'_, Mutex<AppState>>, window_label: String, label: String, zoom: f64) -> Result<f64, String> {
    let zoom = zoom.clamp(MIN_ZOOM, MAX_ZOOM);
    app.get_webview(&label)
        .ok_or_else(|| "Esa pestaña ya no existe.".to_string())?
        .set_zoom(zoom)
        .map_err(|e| format!("No se pudo ajustar el zoom: {e}"))?;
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
    invalidate_layout_cache(None);
    let mut closed = 0;
    for tab in tabs {
        if let Some(webview) = app.get_webview(&tab.label) {
            if webview.close().is_ok() {
                closed += 1;
            }
        }
    }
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
    relayout(&app, &window_label);
    Ok(focused)
}

#[tauri::command]
async fn get_layout(app: AppHandle, state: State<'_, Mutex<AppState>>, window_label: String) -> Result<LayoutInfo, String> {
    // Actualiza URLs guardadas con la navegación actual (persistencia).
    let mut changed = false;
    let layout = {
        let mut guard = state.lock().map_err(|_| "Estado bloqueado.".to_string())?;
        let win = guard
            .windows
            .iter_mut()
            .find(|w| w.label == window_label)
            .ok_or_else(|| "Esa ventana ya no existe.".to_string())?;
        for tab in win.tabs.iter_mut() {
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
    relayout(&app, &window_label);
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

/// Navegar una pestaña existente a otra URL (selector de links, v0.6.1).
#[tauri::command]
async fn navigate_tab(app: AppHandle, label: String, url: String) -> Result<(), String> {
    let url = normalize_url(&url)?;
    app.get_webview(&label)
        .ok_or_else(|| "Esa pestaña ya no existe.".to_string())?
        .navigate(url)
        .map_err(|e| format!("No se pudo navegar la pestaña: {e}"))
}

/// Ocultar/mostrar pestañas para que el diálogo de links se vea
/// (los webviews nativos tapan el HTML de la cuadrícula).
#[tauri::command]
async fn set_tabs_visible(app: AppHandle, state: State<'_, Mutex<AppState>>, window_label: String, visible: bool) -> Result<(), String> {
    let labels: Vec<String> = with_window(&state, &window_label, |win| {
        win.tabs.iter().map(|t| t.label.clone()).collect()
    })?;
    invalidate_layout_cache(None);
    for label in labels {
        if let Some(wv) = app.get_webview(&label) {
            if visible { let _ = wv.show(); } else { let _ = wv.hide(); }
        }
    }
    if visible {
        schedule_relayout(&app, &window_label);
    }
    Ok(())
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
                spawn_tabs(app.handle(), &win.label, &win.tabs, win.index);
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            open_tabs,
            open_group,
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
            set_tabs_visible,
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
        state.windows[0].tabs.push(TabInfo { slot: 1, label: "tab-1".into(), zoom: 1.0, url: "https://muse.ai/".into() });
        let json = serde_json::to_string(&state).unwrap();
        let back: AppState = serde_json::from_str(&json).unwrap();
        assert_eq!(back.windows[0].tabs.len(), 1);
        assert_eq!(back.next_group, 2);
    }
}
