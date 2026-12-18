//! Muse Hub: un solo contenedor con una cuadrícula de pestañas, cada una
//! con sus propias cookies persistentes.
//!
//! Diseño (Tauri v2 multi-webview, API `unstable`):
//! - Una única ventana principal. Arriba, la barra de control (el webview
//!   `main`). Debajo, cada pestaña es un webview hijo nativo agregado con
//!   `Window::add_child`, posicionado por Rust en una cuadrícula.
//! - Cada celda reserva arriba una franja de encabezado (HEADER_HEIGHT)
//!   que dibuja el frontend en la capa de control ("Pestaña N", refrescar,
//!   zoom, limpiar, cerrar); el webview hijo se posiciona DEBAJO de esa
//!   franja, así el encabezado nunca queda tapado por la capa nativa.
//! - Separación y persistencia de cookies (Tauri desde 2.13):
//!   `WebviewBuilder::profile_identifier([u8; 16])` aísla los datos de
//!   navegación de cada pestaña. Desde v0.3.0 el identificador es ESTABLE
//!   y determinista por slot (slot 1..50 -> siempre el mismo perfil), así
//!   las sesiones sobreviven cerrar/reabrir la app y actualizar el código.
//!   - macOS >= 14 / iOS >= 17: `WKWebsiteDataStore` propio por perfil.
//!   - Windows: perfil nombrado de WebView2 (Runtime 101+).
//!   - Linux / Android: no soportado; compartirían datos.
//! - Sincronización Rust<->frontend: el comando `get_layout` devuelve la
//!   lista de pestañas (slot, zoom) y las constantes de layout; el
//!   frontend dibuja los encabezados con la misma matemática de
//!   cuadrícula y sondea `get_layout` periódicamente y tras cada acción.

use std::sync::Mutex;

use serde::Serialize;
use tauri::webview::WebviewBuilder;
use tauri::{AppHandle, LogicalPosition, LogicalSize, Manager, State, WebviewUrl, WindowEvent};

/// Alto de la barra de control en píxeles lógicos. Debe coincidir con
/// `--control-bar-height` en `src/styles.css`. En v0.2.0 eran 88px y el
/// subtítulo de la marca quedaba pegado al borde inferior, tapado por la
/// primera fila de pestañas; 104px le da aire y la cuadrícula empieza
/// completamente debajo.
const CONTROL_BAR_HEIGHT: f64 = 104.0;
/// Alto de la franja de encabezado de cada celda. Debe coincidir con
/// `HEADER_HEIGHT` en `src/main.ts`.
const HEADER_HEIGHT: f64 = 36.0;
/// Máximo de pestañas simultáneas (slots 1..=MAX_TABS).
const MAX_TABS: usize = 50;
/// Separación visual entre celdas (píxeles lógicos).
const GAP: f64 = 6.0;
const MIN_ZOOM: f64 = 0.5;
const MAX_ZOOM: f64 = 2.0;

#[derive(Clone, Serialize)]
struct TabInfo {
    /// Slot estable 1..=50. También es el número visible "Pestaña N".
    slot: u64,
    label: String,
    zoom: f64,
}

#[derive(Serialize)]
struct LayoutInfo {
    tabs: Vec<TabInfo>,
    /// Label de la pestaña enfocada (v0.4.0) o None = cuadrícula normal.
    focused_label: Option<String>,
    /// Preset de aspecto por celda (v0.5.0): "libre" | "16:9" | "9:16" | "1:1".
    preset: String,
    /// Desplazamiento vertical de la cuadrícula (scroll, v0.5.0).
    scroll_y: f64,
    control_bar_height: f64,
    header_height: f64,
    gap: f64,
    max_tabs: usize,
}

struct Pestanas {
    tabs: Vec<TabInfo>,
    focused_label: Option<String>,
    preset: String,
    scroll_y: f64,
}

impl Pestanas {
    fn new() -> Self {
        Self { tabs: Vec::new(), focused_label: None, preset: "libre".into(), scroll_y: 0.0 }
    }
    /// Slot libre más bajo: reabrir un slot recupera su sesión guardada.
    fn free_slot(&self) -> Option<u64> {
        (1..=MAX_TABS as u64).find(|s| !self.tabs.iter().any(|t| t.slot == *s))
    }
}

/// Identificador de perfil ESTABLE por slot. Semilla fija (no tiempo ni
/// PID): el mismo slot produce siempre los mismos 16 bytes, entre
/// reinicios y actualizaciones, para que cookies y sesiones persistan.
/// No cambiar estas constantes o se perdería el acceso a los perfiles ya
/// guardados en disco.
fn profile_id(slot: u64) -> [u8; 16] {
    fn splitmix64(mut x: u64) -> u64 {
        x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = x;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    // "MUSEHUB1" como semilla fija de la app.
    const SEED: u64 = 0x4D55_5345_4855_4231;
    let a = splitmix64(SEED ^ slot.wrapping_mul(0xA259_FF00_0000_0001));
    let b = splitmix64(a ^ SEED.rotate_left(17));
    let mut id = [0u8; 16];
    id[..8].copy_from_slice(&a.to_le_bytes());
    id[8..].copy_from_slice(&b.to_le_bytes());
    id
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
    let url: tauri::Url = with_scheme
        .parse()
        .map_err(|_| "Esa URL no es válida.".to_string())?;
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
    let rows = n.div_ceil(cols);
    (cols, rows)
}

/// Rectángulos de celda (x, y, w, h) en el área bajo la barra, uno por
/// pestaña y en el mismo orden. Sin enfoque: cuadrícula normal. Con
/// enfoque (v0.4.0): la enfocada ocupa el 72% izquierdo a todo el alto y
/// las demás se apilan en la columna derecha (28%). El frontend usa la
/// misma matemática (`cellRects` en src/main.ts) para encabezados y
/// bordes morados; si cambias una, cambia la otra.
fn cell_rects(n: usize, focused: Option<usize>, width: f64, area_height: f64, preset: &str) -> Vec<(f64, f64, f64, f64)> {
    if n == 0 {
        return Vec::new();
    }
    if let Some(f) = focused.filter(|&f| f < n && n > 1) {
        let big_w = width * 0.72;
        let small_w = width - big_w;
        let small_h = area_height / (n - 1) as f64;
        let mut rects = Vec::with_capacity(n);
        let mut small_i = 0usize;
        for i in 0..n {
            if i == f {
                rects.push((0.0, 0.0, big_w, area_height));
            } else {
                rects.push((big_w, small_i as f64 * small_h, small_w, small_h));
                small_i += 1;
            }
        }
        return rects;
    }
    let (cols, rows) = grid_dims(n);
    let cell_w = width / cols as f64;
    // v0.5.0: con preset, el alto de celda sale del aspecto y la
    // cuadrícula puede exceder el alto visible (scroll). "libre"
    // reparte el alto visible como antes.
    let cell_h = match preset {
        "16:9" => cell_w * 9.0 / 16.0,
        "9:16" => cell_w * 16.0 / 9.0,
        "1:1" => cell_w,
        _ => area_height / rows as f64,
    };
    (0..n)
        .map(|i| {
            (
                (i % cols) as f64 * cell_w,
                (i / cols) as f64 * cell_h,
                cell_w,
                cell_h,
            )
        })
        .collect()
}

/// Alto total del contenido de la cuadrícula (para acotar el scroll).
fn content_height(n: usize, focused: Option<usize>, width: f64, area_height: f64, preset: &str) -> f64 {
    cell_rects(n, focused, width, area_height, preset)
        .iter()
        .map(|r| r.1 + r.3)
        .fold(0.0, f64::max)
}

/// Reposiciona los webviews hijos debajo de su encabezado, en el área
/// bajo la barra de control. Misma matemática que usa el frontend.
fn relayout(app: &AppHandle) {
    let Some(window) = app.get_window("main") else {
        return;
    };
    let (tabs, focused_label, preset, scroll_y): (Vec<TabInfo>, Option<String>, String, f64) = {
        let state = app.state::<Mutex<Pestanas>>();
        let Ok(guard) = state.lock() else {
            return;
        };
        (
            guard.tabs.clone(),
            guard.focused_label.clone(),
            guard.preset.clone(),
            guard.scroll_y,
        )
    };
    if tabs.is_empty() {
        return;
    }
    let (Ok(inner), Ok(scale)) = (window.inner_size(), window.scale_factor()) else {
        return;
    };
    let width = inner.width as f64 / scale;
    let height = inner.height as f64 / scale;
    let area_height = (height - CONTROL_BAR_HEIGHT).max(0.0);
    let focused = focused_label
        .as_ref()
        .and_then(|label| tabs.iter().position(|t| &t.label == label));
    let rects = cell_rects(tabs.len(), focused, width, area_height, &preset);
    let max_scroll = (content_height(tabs.len(), focused, width, area_height, &preset)
        - area_height)
        .max(0.0);
    let scroll = if focused.is_some() {
        0.0
    } else {
        scroll_y.clamp(0.0, max_scroll)
    };

    for (tab, (cx, cy, cw, ch)) in tabs.iter().zip(rects) {
        let Some(webview) = app.get_webview(&tab.label) else {
            continue;
        };
        // v0.5.0 scroll: la celda se desplaza -scroll; si queda
        // totalmente fuera del área visible se oculta el webview, y si
        // queda parcial arriba se recorta para no tapar la barra.
        let cell_top = cy - scroll;
        let cell_bottom = cell_top + ch;
        if cell_bottom <= 0.0 || cell_top >= area_height {
            let _ = webview.hide();
            continue;
        }
        let _ = webview.show();
        let x = cx + GAP / 2.0;
        let mut y = CONTROL_BAR_HEIGHT + cell_top + HEADER_HEIGHT + GAP / 2.0;
        let w = (cw - GAP).max(1.0);
        let mut h = (ch - HEADER_HEIGHT - GAP).max(1.0);
        if y < CONTROL_BAR_HEIGHT {
            h = (h - (CONTROL_BAR_HEIGHT - y)).max(1.0);
            y = CONTROL_BAR_HEIGHT;
        }
        let _ = webview.set_position(LogicalPosition::new(x, y));
        let _ = webview.set_size(LogicalSize::new(w, h));
    }
}

/// Abre `count` pestañas en los slots libres más bajos. Cada slot tiene
/// perfil estable: si ese slot ya tenía sesión guardada, la recupera.
/// Es `async` por el bloqueo conocido de WebView2 en Windows.
#[tauri::command]
async fn open_tabs(
    app: AppHandle,
    state: State<'_, Mutex<Pestanas>>,
    url: String,
    count: u32,
) -> Result<u32, String> {
    if count == 0 || count > MAX_TABS as u32 {
        return Err(format!("La cantidad debe estar entre 1 y {MAX_TABS}."));
    }
    let url = normalize_url(&url)?;
    let window = app
        .get_window("main")
        .ok_or_else(|| "No se encontró la ventana principal.".to_string())?;

    let jobs: Vec<TabInfo> = {
        let mut guard = state.lock().map_err(|_| "Estado bloqueado.".to_string())?;
        let room = MAX_TABS.saturating_sub(guard.tabs.len());
        if room == 0 {
            return Err(format!(
                "Ya llegaste al límite de {MAX_TABS} pestañas. Cierra alguna para abrir otra."
            ));
        }
        let to_open = (count as usize).min(room);
        let mut jobs = Vec::with_capacity(to_open);
        for _ in 0..to_open {
            let Some(slot) = guard.free_slot() else { break };
            let tab = TabInfo {
                slot,
                label: format!("tab-{slot}"),
                zoom: 1.0,
            };
            guard.tabs.push(tab.clone());
            jobs.push(tab);
        }
        guard.tabs.sort_by_key(|t| t.slot);
        jobs
    };

    let mut opened = 0u32;
    for tab in jobs {
        let result = window.add_child(
            WebviewBuilder::new(&tab.label, WebviewUrl::External(url.clone()))
                .profile_identifier(profile_id(tab.slot)),
            LogicalPosition::new(0.0, CONTROL_BAR_HEIGHT + HEADER_HEIGHT),
            LogicalSize::new(100.0, 100.0),
        );
        match result {
            Ok(_) => opened += 1,
            Err(error) => {
                if let Ok(mut guard) = state.lock() {
                    guard.tabs.retain(|t| t.label != tab.label);
                }
                if opened == 0 {
                    return Err(format!("No se pudo abrir la pestaña: {error}"));
                }
            }
        }
    }
    relayout(&app);
    Ok(opened)
}

/// Cierra solo la pestaña indicada y reacomoda las demás. Cerrar NO
/// borra el perfil: al reabrir ese slot, la sesión sigue ahí.
#[tauri::command]
async fn close_tab(
    app: AppHandle,
    state: State<'_, Mutex<Pestanas>>,
    label: String,
) -> Result<(), String> {
    {
        let mut guard = state.lock().map_err(|_| "Estado bloqueado.".to_string())?;
        guard.tabs.retain(|t| t.label != label);
        if guard.focused_label.as_deref() == Some(label.as_str()) {
            guard.focused_label = None;
        }
    }
    if let Some(webview) = app.get_webview(&label) {
        webview
            .close()
            .map_err(|e| format!("No se pudo cerrar la pestaña: {e}"))?;
    }
    relayout(&app);
    Ok(())
}

/// Refresca (recarga) solo la pestaña indicada.
#[tauri::command]
async fn refresh_tab(app: AppHandle, label: String) -> Result<(), String> {
    let webview = app
        .get_webview(&label)
        .ok_or_else(|| "Esa pestaña ya no existe.".to_string())?;
    webview
        .reload()
        .map_err(|e| format!("No se pudo refrescar la pestaña: {e}"))
}

/// Borra cookies y datos guardados de esa pestaña (su perfil) y la
/// recarga, para empezar limpio en ese slot. El borrado es asíncrono en
/// la plataforma; la recarga inmediata puede conservar estado en memoria
/// de la página hasta que navegue.
#[tauri::command]
async fn clear_tab_data(app: AppHandle, label: String) -> Result<(), String> {
    let webview = app
        .get_webview(&label)
        .ok_or_else(|| "Esa pestaña ya no existe.".to_string())?;
    webview
        .clear_all_browsing_data()
        .map_err(|e| format!("No se pudieron borrar los datos: {e}"))?;
    let _ = webview.reload();
    Ok(())
}

/// Ajusta el zoom de una pestaña (0.5 a 2.0). Devuelve el zoom aplicado.
#[tauri::command]
async fn set_tab_zoom(
    app: AppHandle,
    state: State<'_, Mutex<Pestanas>>,
    label: String,
    zoom: f64,
) -> Result<f64, String> {
    let zoom = zoom.clamp(MIN_ZOOM, MAX_ZOOM);
    let webview = app
        .get_webview(&label)
        .ok_or_else(|| "Esa pestaña ya no existe.".to_string())?;
    webview
        .set_zoom(zoom)
        .map_err(|e| format!("No se pudo ajustar el zoom: {e}"))?;
    if let Ok(mut guard) = state.lock() {
        if let Some(tab) = guard.tabs.iter_mut().find(|t| t.label == label) {
            tab.zoom = zoom;
        }
    }
    Ok(zoom)
}

/// Cierra todas las pestañas. No borra perfiles ni sesiones guardadas.
#[tauri::command]
async fn close_all(app: AppHandle, state: State<'_, Mutex<Pestanas>>) -> Result<u32, String> {
    let tabs: Vec<TabInfo> = {
        let mut guard = state.lock().map_err(|_| "Estado bloqueado.".to_string())?;
        guard.focused_label = None;
        std::mem::take(&mut guard.tabs)
    };
    let mut closed = 0u32;
    for tab in tabs {
        if let Some(webview) = app.get_webview(&tab.label) {
            if webview.close().is_ok() {
                closed += 1;
            }
        }
    }
    Ok(closed)
}

#[tauri::command]
async fn tab_count(state: State<'_, Mutex<Pestanas>>) -> Result<u32, String> {
    let guard = state.lock().map_err(|_| "Estado bloqueado.".to_string())?;
    Ok(guard.tabs.len() as u32)
}

/// Enfoca una pestaña (v0.4.0): se hace grande (72% izquierdo) y las
/// demás quedan chicas en columna derecha. Clic otra vez en la misma, o
/// label None, restaura la cuadrícula. Devuelve el label enfocado.
#[tauri::command]
async fn set_focus(
    app: AppHandle,
    state: State<'_, Mutex<Pestanas>>,
    label: Option<String>,
) -> Result<Option<String>, String> {
    let focused = {
        let mut guard = state.lock().map_err(|_| "Estado bloqueado.".to_string())?;
        guard.focused_label = match label {
            Some(l) if guard.focused_label.as_deref() == Some(l.as_str()) => None,
            Some(l) if guard.tabs.iter().any(|t| t.label == l) => Some(l),
            _ => None,
        };
        guard.focused_label.clone()
    };
    relayout(&app);
    Ok(focused)
}

/// Estado para que el frontend dibuje encabezados alineados con la
/// cuadrícula que Rust posiciona.
#[tauri::command]
async fn get_layout(state: State<'_, Mutex<Pestanas>>) -> Result<LayoutInfo, String> {
    let guard = state.lock().map_err(|_| "Estado bloqueado.".to_string())?;
    Ok(LayoutInfo {
        tabs: guard.tabs.clone(),
        focused_label: guard.focused_label.clone(),
        preset: guard.preset.clone(),
        scroll_y: guard.scroll_y,
        control_bar_height: CONTROL_BAR_HEIGHT,
        header_height: HEADER_HEIGHT,
        gap: GAP,
        max_tabs: MAX_TABS,
    })
}

/// Preset de aspecto por celda (v0.5.0). Al cambiar, scroll a 0.
#[tauri::command]
async fn set_preset(
    app: AppHandle,
    state: State<'_, Mutex<Pestanas>>,
    preset: String,
) -> Result<String, String> {
    let preset = match preset.as_str() {
        "16:9" | "9:16" | "1:1" => preset,
        _ => "libre".to_string(),
    };
    {
        let mut guard = state.lock().map_err(|_| "Estado bloqueado.".to_string())?;
        guard.preset = preset.clone();
        guard.scroll_y = 0.0;
    }
    relayout(&app);
    Ok(preset)
}

/// Scroll vertical de la cuadrícula (v0.5.0). El frontend manda el
/// desplazamiento; Rust reposiciona/oculta los webviews hijos.
#[tauri::command]
async fn set_scroll(
    app: AppHandle,
    state: State<'_, Mutex<Pestanas>>,
    scroll_y: f64,
) -> Result<f64, String> {
    let applied = {
        let mut guard = state.lock().map_err(|_| "Estado bloqueado.".to_string())?;
        guard.scroll_y = scroll_y.max(0.0);
        guard.scroll_y
    };
    relayout(&app);
    Ok(applied)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .manage(Mutex::new(Pestanas::new()))
        .setup(|app| {
            if let Some(window) = app.get_window("main") {
                let handle = app.handle().clone();
                window.on_window_event(move |event| {
                    if let WindowEvent::Resized(_) = event {
                        relayout(&handle);
                    }
                });
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            open_tabs,
            close_tab,
            refresh_tab,
            clear_tab_data,
            set_tab_zoom,
            close_all,
            tab_count,
            set_focus,
            set_preset,
            set_scroll,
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
    fn profile_ids_stable_and_unique_per_slot() {
        // Estable: mismo slot, siempre el mismo perfil (persistencia).
        assert_eq!(profile_id(1), profile_id(1));
        assert_eq!(profile_id(20), profile_id(20));
        // Único: ningún slot comparte perfil con otro.
        let mut seen = HashSet::new();
        for slot in 1..=MAX_TABS as u64 {
            assert!(seen.insert(profile_id(slot)), "repetido en slot {slot}");
        }
    }

    #[test]
    fn normalize_url_accepts_and_rejects() {
        assert_eq!(
            normalize_url("https://radios-fbl-suite.vibepreview.app/")
                .unwrap()
                .as_str(),
            "https://radios-fbl-suite.vibepreview.app/"
        );
        assert_eq!(
            normalize_url("ejemplo.com").unwrap().as_str(),
            "https://ejemplo.com/"
        );
        assert!(normalize_url("  ").is_err());
        assert!(normalize_url("javascript:alert(1)").is_err());
    }

    #[test]
    fn cell_rects_focus_makes_one_big() {
        let rects = cell_rects(4, Some(1), 1000.0, 800.0, "libre");
        assert_eq!(rects[1], (0.0, 0.0, 720.0, 800.0));
        assert_eq!(rects[0].0, 720.0);
        assert!((rects[0].3 - 800.0 / 3.0).abs() < 0.001);
        // Sin enfoque o con 1 pestaña: cuadrícula normal.
        assert_eq!(cell_rects(1, Some(0), 1000.0, 800.0, "libre")[0], (0.0, 0.0, 1000.0, 800.0));
        assert_eq!(cell_rects(4, None, 1000.0, 800.0, "libre")[3], (500.0, 400.0, 500.0, 400.0));
    }

    #[test]
    fn cell_rects_preset_aspect_and_scroll_content() {
        // 20 pestañas, ancho 1000: cols=5, cell_w=200.
        let vertical = cell_rects(20, None, 1000.0, 800.0, "9:16");
        assert!((vertical[0].3 - 200.0 * 16.0 / 9.0).abs() < 0.001);
        // El contenido excede el área visible: hay scroll.
        assert!(content_height(20, None, 1000.0, 800.0, "9:16") > 800.0);
        let square = cell_rects(20, None, 1000.0, 800.0, "1:1");
        assert_eq!(square[0].2, square[0].3);
        let wide = cell_rects(20, None, 1000.0, 800.0, "16:9");
        assert!((wide[0].3 - 112.5).abs() < 0.001);
    }

    #[test]
    fn grid_dims_layout() {
        assert_eq!(grid_dims(0), (0, 0));
        assert_eq!(grid_dims(1), (1, 1));
        assert_eq!(grid_dims(2), (2, 1));
        assert_eq!(grid_dims(4), (2, 2));
        assert_eq!(grid_dims(6), (3, 2));
        assert_eq!(grid_dims(20), (5, 4));
        assert_eq!(grid_dims(50), (8, 7));
    }
}
