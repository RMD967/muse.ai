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
//! - API de control local (127.0.0.1 + bearer): `control`. Lee y maneja
//!   las pestañas ya abiertas sin cambiar `profile_identifier` ni el
//!   identificador de la app, así las sesiones de cada slot siguen ahí.

mod control;

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use serde::Serialize;
use tauri::webview::WebviewBuilder;
use tauri::{AppHandle, LogicalPosition, LogicalSize, Manager, State, WebviewUrl, WindowEvent};

/// Alto de la barra de control en píxeles lógicos. Debe coincidir con
/// `--control-bar-height` en `src/styles.css`. En v0.2.0 eran 88px y el
/// subtítulo de la marca quedaba pegado al borde inferior, tapado por la
/// primera fila de pestañas; 104px le da aire y la cuadrícula empieza
/// completamente debajo. Dos filas: abrir pestañas, y tamaño/scroll/grupos.
const CONTROL_BAR_HEIGHT: f64 = 120.0;
/// Franja de encabezado (nombre, zoom, refrescar, cerrar) que el webview
/// nativo no puede tapar. El frontend usa el mismo valor que manda Rust.
const HEADER_HEIGHT: f64 = 44.0;
/// Máximo de pestañas simultáneas (slots 1..=MAX_TABS).
pub(crate) const MAX_TABS: usize = 50;
/// Separación visual entre celdas (píxeles lógicos).
const GAP: f64 = 8.0;
/// Franja derecha libre de webviews: ahí vive la barra de scroll.
const SCROLL_GUTTER: f64 = 20.0;
const MIN_ZOOM: f64 = 0.5;
const MAX_ZOOM: f64 = 2.0;
const MIN_SCALE: f64 = 0.6;
const MAX_SCALE: f64 = 1.8;
/// Vista "sin grupo" en el selector. No es un id de grupo real.
const UNGROUPED: &str = "__ungrouped__";

#[derive(Clone, Serialize)]
struct TabInfo {
    /// Slot estable 1..=50. También es el número visible "Pestaña N".
    slot: u64,
    label: String,
    zoom: f64,
}

#[derive(Clone, Serialize)]
struct GroupInfo {
    id: String,
    name: String,
}

/// Celda ya desplazada, en coordenadas del área de la cuadrícula
/// (y = 0 es el borde de abajo de la barra). El frontend solo dibuja esto.
#[derive(Clone, Serialize)]
struct PlacedTab {
    slot: u64,
    label: String,
    zoom: f64,
    name: Option<String>,
    group_id: Option<String>,
    group_name: Option<String>,
    in_view: bool,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

#[derive(Serialize)]
struct LayoutInfo {
    tabs: Vec<PlacedTab>,
    /// Label de la pestaña enfocada (v0.4.0) o None = cuadrícula normal.
    focused_label: Option<String>,
    /// Preset de aspecto por celda: "libre" | "16:9" | "9:16" | "1:1".
    preset: String,
    /// Factor extra sobre el alto de celda del preset. 1 = tamaño base.
    scale: f64,
    /// Desplazamiento vertical de la cuadrícula.
    scroll_y: f64,
    max_scroll: f64,
    row_height: f64,
    content_height: f64,
    control_bar_height: f64,
    header_height: f64,
    gap: f64,
    gutter: f64,
    max_tabs: usize,
    groups: Vec<GroupInfo>,
    /// null = todas. "__ungrouped__" = sin grupo. Si no, el id del grupo.
    active_group: Option<String>,
}

#[derive(Clone, Serialize, serde::Deserialize)]
struct SavedGroup {
    id: String,
    name: String,
}

#[derive(Clone, Serialize, serde::Deserialize)]
struct SavedSlot {
    slot: u64,
    name: Option<String>,
    group_id: Option<String>,
}

#[derive(Clone, Serialize, serde::Deserialize)]
struct SavedLayout {
    groups: Vec<SavedGroup>,
    slots: Vec<SavedSlot>,
    active_group: Option<String>,
    preset: String,
    scale: f64,
    next_group: u64,
}

struct Pestanas {
    tabs: Vec<TabInfo>,
    focused_label: Option<String>,
    preset: String,
    scale: f64,
    scroll_y: f64,
    names: BTreeMap<u64, String>,
    groups: Vec<GroupInfo>,
    /// slot -> group id
    assignments: BTreeMap<u64, String>,
    active_group: Option<String>,
    next_group: u64,
}

impl Pestanas {
    fn new() -> Self {
        Self {
            tabs: Vec::new(),
            focused_label: None,
            preset: "libre".into(),
            scale: 1.0,
            scroll_y: 0.0,
            names: BTreeMap::new(),
            groups: Vec::new(),
            assignments: BTreeMap::new(),
            active_group: None,
            next_group: 1,
        }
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

pub(crate) fn normalize_url(raw: &str) -> Result<tauri::Url, String> {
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

/// Rectángulos de celda (x, y, w, h) del contenido, sin aplicar scroll.
/// `width` ya no incluye el canal de scroll. `scale` multiplica el alto
/// que sale del preset (1 = tamaño base).
fn cell_rects(
    n: usize,
    focused: Option<usize>,
    width: f64,
    area_height: f64,
    preset: &str,
    scale: f64,
) -> Vec<(f64, f64, f64, f64)> {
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
    let scale = scale.clamp(MIN_SCALE, MAX_SCALE);
    let cell_h = match preset {
        "16:9" => cell_w * 9.0 / 16.0 * scale,
        "9:16" => cell_w * 16.0 / 9.0 * scale,
        "1:1" => cell_w * scale,
        _ => area_height / rows as f64 * scale,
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
fn content_height(
    n: usize,
    focused: Option<usize>,
    width: f64,
    area_height: f64,
    preset: &str,
    scale: f64,
) -> f64 {
    cell_rects(n, focused, width, area_height, preset, scale)
        .iter()
        .map(|r| r.1 + r.3)
        .fold(0.0, f64::max)
}

fn content_width(window_width: f64) -> f64 {
    (window_width - SCROLL_GUTTER).max(1.0)
}

fn in_active_view(slot: u64, active: Option<&str>, assignments: &BTreeMap<u64, String>) -> bool {
    match active {
        None => true,
        Some(id) if id == UNGROUPED => !assignments.contains_key(&slot),
        Some(id) => assignments.get(&slot).map(String::as_str) == Some(id),
    }
}

/// Marco del webview en coordenadas de ventana. None = queda fuera y se oculta.
/// El webview empieza debajo del encabezado y no entra en la barra ni en el canal.
fn webview_frame(
    cell: (f64, f64, f64, f64),
    scroll: f64,
    area_height: f64,
) -> Option<(f64, f64, f64, f64)> {
    let (cx, cy, cw, ch) = cell;
    let cell_top = cy - scroll;
    let cell_bottom = cell_top + ch;
    if cell_bottom <= 0.0 || cell_top >= area_height {
        return None;
    }
    let web_top = (cell_top + HEADER_HEIGHT).max(0.0);
    let web_bottom = if cell_bottom < area_height {
        cell_bottom - GAP / 2.0
    } else {
        area_height
    };
    if web_bottom - web_top < 8.0 {
        return None;
    }
    Some((
        cx + GAP / 2.0,
        CONTROL_BAR_HEIGHT + web_top,
        (cw - GAP).max(1.0),
        web_bottom - web_top,
    ))
}

fn window_metrics(window: &tauri::Window) -> Option<(f64, f64)> {
    let inner = window.inner_size().ok()?;
    let scale = window.scale_factor().ok()?;
    let width = inner.width as f64 / scale;
    let height = inner.height as f64 / scale;
    Some((content_width(width), (height - CONTROL_BAR_HEIGHT).max(0.0)))
}

fn view_tabs<'a>(guard: &'a Pestanas) -> Vec<&'a TabInfo> {
    guard
        .tabs
        .iter()
        .filter(|tab| in_active_view(tab.slot, guard.active_group.as_deref(), &guard.assignments))
        .collect()
}

/// Reposiciona los webviews. Los que no están en el grupo activo se
/// ocultan, no se cierran: la sesión del slot sigue viva.
///
/// `set_auto_resize(false)` es obligatorio. Sin bounds explícitos, Tauri
/// crea el hijo con ancho y alto al 100% de la ventana y, en cada
/// resize, vuelve a estirarlo con esas tasas. Ese estirón tapa el
/// encabezado y hace que el scroll parezca no mover la cuadrícula.
fn relayout(app: &AppHandle) {
    let Some(window) = app.get_window("main") else {
        return;
    };
    let (tabs, hidden, focused_label, preset, scale, scroll_y, active, assignments) = {
        let state = app.state::<Mutex<Pestanas>>();
        let Ok(guard) = state.lock() else {
            return;
        };
        let visible = view_tabs(&guard);
        let visible_labels: Vec<String> = visible.iter().map(|tab| tab.label.clone()).collect();
        let hidden: Vec<String> = guard
            .tabs
            .iter()
            .filter(|tab| !visible_labels.iter().any(|label| label == &tab.label))
            .map(|tab| tab.label.clone())
            .collect();
        (
            visible.into_iter().cloned().collect::<Vec<_>>(),
            hidden,
            guard.focused_label.clone(),
            guard.preset.clone(),
            guard.scale,
            guard.scroll_y,
            guard.active_group.clone(),
            guard.assignments.clone(),
        )
    };
    let _ = (active, assignments);
    for label in hidden {
        if let Some(webview) = app.get_webview(&label) {
            let _ = webview.set_auto_resize(false);
            let _ = webview.hide();
        }
    }
    if tabs.is_empty() {
        return;
    }
    let Some((width, area_height)) = window_metrics(&window) else {
        return;
    };
    let focused = focused_label
        .as_ref()
        .and_then(|label| tabs.iter().position(|tab| &tab.label == label));
    let rects = cell_rects(tabs.len(), focused, width, area_height, &preset, scale);
    let max_scroll = (content_height(tabs.len(), focused, width, area_height, &preset, scale)
        - area_height)
        .max(0.0);
    let scroll = if focused.is_some() {
        0.0
    } else {
        scroll_y.clamp(0.0, max_scroll)
    };

    for (tab, cell) in tabs.iter().zip(rects) {
        let Some(webview) = app.get_webview(&tab.label) else {
            continue;
        };
        let _ = webview.set_auto_resize(false);
        let Some((x, y, w, h)) = webview_frame(cell, scroll, area_height) else {
            let _ = webview.hide();
            continue;
        };
        let _ = webview.show();
        let _ = webview.set_bounds(tauri::Rect {
            position: LogicalPosition::new(x, y).into(),
            size: LogicalSize::new(w, h).into(),
        });
    }
}

fn relayout_soon(app: &AppHandle) {
    relayout(app);
    let later = app.clone();
    let _ = app.run_on_main_thread(move || relayout(&later));
}

/// Slots a abrir. Sin `preferred`, los libres más bajos (el mismo orden
/// de siempre). Con `preferred`, ese slot si está libre: su perfil en
/// disco no cambia.
fn plan_slots(used: &[u64], count: u32, preferred: Option<u64>) -> Result<Vec<u64>, String> {
    if let Some(slot) = preferred {
        if !(1..=MAX_TABS as u64).contains(&slot) {
            return Err(format!("El slot debe estar entre 1 y {MAX_TABS}."));
        }
        if used.contains(&slot) {
            return Err(format!("La pestaña {slot} ya está abierta."));
        }
        return Ok(vec![slot]);
    }
    if count == 0 || count > MAX_TABS as u32 {
        return Err(format!("La cantidad debe estar entre 1 y {MAX_TABS}."));
    }
    let room = MAX_TABS.saturating_sub(used.len());
    if room == 0 {
        return Err(format!(
            "Ya llegaste al límite de {MAX_TABS} pestañas. Cierra alguna para abrir otra."
        ));
    }
    let to_open = (count as usize).min(room);
    let mut slots = Vec::with_capacity(to_open);
    for slot in 1..=MAX_TABS as u64 {
        if slots.len() == to_open {
            break;
        }
        if !used.contains(&slot) {
            slots.push(slot);
        }
    }
    Ok(slots)
}

/// Abre pestañas con el mismo `profile_identifier` por slot que la barra.
/// `preferred` None conserva el comportamiento de la UI: los slots libres
/// más bajos. Cerrar después no borra el perfil.
pub(crate) fn open_tabs_impl(
    app: &AppHandle,
    url: &str,
    count: u32,
    preferred: Option<u64>,
) -> Result<Vec<TabInfo>, String> {
    let url = normalize_url(url)?;
    let window = app
        .get_window("main")
        .ok_or_else(|| "No se encontró la ventana principal.".to_string())?;
    let state = app.state::<Mutex<Pestanas>>();
    let jobs: Vec<TabInfo> = {
        let mut guard = state.lock().map_err(|_| "Estado bloqueado.".to_string())?;
        let used: Vec<u64> = guard.tabs.iter().map(|tab| tab.slot).collect();
        let slots = plan_slots(&used, count, preferred)?;
        let mut jobs = Vec::with_capacity(slots.len());
        for slot in slots {
            let tab = TabInfo {
                slot,
                label: format!("tab-{slot}"),
                zoom: 1.0,
            };
            guard.tabs.push(tab.clone());
            jobs.push(tab);
        }
        guard.tabs.sort_by_key(|tab| tab.slot);
        jobs
    };

    let planned: Vec<String> = jobs.iter().map(|tab| tab.label.clone()).collect();
    let mut opened = Vec::new();
    for tab in jobs {
        let result = window.add_child(
            WebviewBuilder::new(&tab.label, WebviewUrl::External(url.clone()))
                .profile_identifier(profile_id(tab.slot))
                .initialization_script(GRID_WHEEL_SCRIPT)
                .zoom_hotkeys_enabled(false),
            LogicalPosition::new(0.0, CONTROL_BAR_HEIGHT + HEADER_HEIGHT),
            LogicalSize::new(100.0, 100.0),
        );
        match result {
            Ok(_) => opened.push(tab),
            Err(error) => {
                if let Ok(mut guard) = state.lock() {
                    if opened.is_empty() {
                        guard
                            .tabs
                            .retain(|tab| !planned.iter().any(|label| label == &tab.label));
                    } else {
                        guard.tabs.retain(|candidate| candidate.label != tab.label);
                    }
                }
                if opened.is_empty() {
                    return Err(format!("No se pudo abrir la pestaña: {error}"));
                }
            }
        }
    }
    relayout_soon(app);
    Ok(opened)
}

/// Rueda en la página: si el chat ya no puede scrollear (o hay Shift),
/// mueve la cuadrícula. El invoke usa el puente nativo, no fetch, así que
/// el CSP `connect-src` no lo bloquea. La capability `tab-scroll` solo
/// permite este comando.
const GRID_WHEEL_SCRIPT: &str = r#"
(function () {
  if (window.__museHubGridWheel) return;
  window.__museHubGridWheel = true;
  window.addEventListener('wheel', function (event) {
    if (event.ctrlKey || event.metaKey) return;
    var node = event.target;
    var pageCanScroll = false;
    while (node && node !== document.documentElement) {
      if (node.scrollHeight > node.clientHeight + 4) {
        var style = getComputedStyle(node);
        if (/(auto|scroll|overlay)/.test(style.overflowY)) {
          var atTop = node.scrollTop <= 0;
          var atBottom = node.scrollTop + node.clientHeight >= node.scrollHeight - 2;
          if ((event.deltaY < 0 && !atTop) || (event.deltaY > 0 && !atBottom)) {
            pageCanScroll = true;
            break;
          }
        }
      }
      node = node.parentElement;
    }
    if (pageCanScroll && !event.shiftKey) return;
    var internals = window.__TAURI_INTERNALS__;
    if (!internals || !internals.invoke) return;
    internals.invoke('grid_wheel', { delta: event.deltaY }).catch(function () {});
  }, { capture: true, passive: true });
})();
"#;

/// Abre `count` pestañas en los slots libres más bajos. Cada slot tiene
/// perfil estable: si ese slot ya tenía sesión guardada, la recupera.
/// Es `async` por el bloqueo conocido de WebView2 en Windows.
#[tauri::command]
async fn open_tabs(app: AppHandle, url: String, count: u32) -> Result<u32, String> {
    Ok(open_tabs_impl(&app, &url, count, None)?.len() as u32)
}

pub(crate) fn close_tab_impl(app: &AppHandle, label: &str) -> Result<(), String> {
    {
        let state = app.state::<Mutex<Pestanas>>();
        let mut guard = state.lock().map_err(|_| "Estado bloqueado.".to_string())?;
        guard.tabs.retain(|tab| tab.label != label);
        if guard.focused_label.as_deref() == Some(label) {
            guard.focused_label = None;
        }
    }
    if let Some(webview) = app.get_webview(label) {
        webview
            .close()
            .map_err(|error| format!("No se pudo cerrar la pestaña: {error}"))?;
    }
    relayout_soon(app);
    Ok(())
}

/// Cierra solo la pestaña indicada y reacomoda las demás. Cerrar NO
/// borra el perfil: al reabrir ese slot, la sesión sigue ahí.
#[tauri::command]
async fn close_tab(app: AppHandle, label: String) -> Result<(), String> {
    close_tab_impl(&app, &label)
}

pub(crate) fn refresh_tab_impl(app: &AppHandle, label: &str) -> Result<(), String> {
    let webview = app
        .get_webview(label)
        .ok_or_else(|| "Esa pestaña ya no existe.".to_string())?;
    webview
        .reload()
        .map_err(|error| format!("No se pudo refrescar la pestaña: {error}"))
}

/// Refresca (recarga) solo la pestaña indicada.
#[tauri::command]
async fn refresh_tab(app: AppHandle, label: String) -> Result<(), String> {
    refresh_tab_impl(&app, &label)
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
    relayout_soon(&app);
    Ok(focused)
}

fn build_layout(app: &AppHandle, guard: &Pestanas) -> LayoutInfo {
    let (width, area_height) = app
        .get_window("main")
        .and_then(|window| window_metrics(&window))
        .unwrap_or((800.0, 600.0));
    let visible = view_tabs(guard);
    let focused_label = guard
        .focused_label
        .clone()
        .filter(|label| visible.iter().any(|tab| &tab.label == label));
    let focused = focused_label
        .as_ref()
        .and_then(|label| visible.iter().position(|tab| &tab.label == label));
    let rects = if visible.is_empty() {
        Vec::new()
    } else {
        cell_rects(
            visible.len(),
            focused,
            width,
            area_height,
            &guard.preset,
            guard.scale,
        )
    };
    let content = if visible.is_empty() {
        0.0
    } else {
        content_height(
            visible.len(),
            focused,
            width,
            area_height,
            &guard.preset,
            guard.scale,
        )
    };
    let max_scroll = (content - area_height).max(0.0);
    let scroll = if focused.is_some() {
        0.0
    } else {
        guard.scroll_y.clamp(0.0, max_scroll)
    };
    let row_height = rects.first().map(|rect| rect.3).unwrap_or(area_height);
    let mut placed = Vec::with_capacity(guard.tabs.len());
    let mut visible_index = 0usize;
    for tab in &guard.tabs {
        let in_view = in_active_view(tab.slot, guard.active_group.as_deref(), &guard.assignments);
        let (x, y, w, h) = if in_view {
            let rect = rects
                .get(visible_index)
                .copied()
                .unwrap_or((0.0, 0.0, 0.0, 0.0));
            visible_index += 1;
            (rect.0, rect.1 - scroll, rect.2, rect.3)
        } else {
            (0.0, 0.0, 0.0, 0.0)
        };
        let group_id = guard.assignments.get(&tab.slot).cloned();
        let group_name = group_id.as_ref().and_then(|id| {
            guard
                .groups
                .iter()
                .find(|group| &group.id == id)
                .map(|group| group.name.clone())
        });
        placed.push(PlacedTab {
            slot: tab.slot,
            label: tab.label.clone(),
            zoom: tab.zoom,
            name: guard.names.get(&tab.slot).cloned(),
            group_id,
            group_name,
            in_view,
            x,
            y,
            w,
            h,
        });
    }
    LayoutInfo {
        tabs: placed,
        focused_label,
        preset: guard.preset.clone(),
        scale: guard.scale,
        scroll_y: scroll,
        max_scroll,
        row_height,
        content_height: content,
        control_bar_height: CONTROL_BAR_HEIGHT,
        header_height: HEADER_HEIGHT,
        gap: GAP,
        gutter: SCROLL_GUTTER,
        max_tabs: MAX_TABS,
        groups: guard.groups.clone(),
        active_group: guard.active_group.clone(),
    }
}

/// Estado para que el frontend dibuje encabezados exactamente donde Rust
/// dejó el hueco encima de cada webview.
#[tauri::command]
async fn get_layout(
    app: AppHandle,
    state: State<'_, Mutex<Pestanas>>,
) -> Result<LayoutInfo, String> {
    let guard = state.lock().map_err(|_| "Estado bloqueado.".to_string())?;
    Ok(build_layout(&app, &guard))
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
        guard.scale = 1.0;
        guard.scroll_y = 0.0;
    }
    save_layout(&app);
    relayout_soon(&app);
    Ok(preset)
}

/// Cambia el tamaño de las celdas sin tocar el aspecto elegido.
#[tauri::command]
async fn set_scale(
    app: AppHandle,
    state: State<'_, Mutex<Pestanas>>,
    scale: f64,
) -> Result<f64, String> {
    let applied = {
        let mut guard = state.lock().map_err(|_| "Estado bloqueado.".to_string())?;
        guard.scale = scale.clamp(MIN_SCALE, MAX_SCALE);
        guard.scroll_y = 0.0;
        guard.scale
    };
    save_layout(&app);
    relayout_soon(&app);
    Ok(applied)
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
    relayout_soon(&app);
    Ok(applied)
}

#[tauri::command]
fn grid_wheel(app: AppHandle, delta: f64) -> Result<(), String> {
    let state = app.state::<Mutex<Pestanas>>();
    {
        let mut guard = state.lock().map_err(|_| "Estado bloqueado.".to_string())?;
        if guard.focused_label.is_some() {
            return Ok(());
        }
        guard.scroll_y = (guard.scroll_y + delta.clamp(-800.0, 800.0)).max(0.0);
    }
    relayout_soon(&app);
    Ok(())
}

fn layout_path() -> Option<std::path::PathBuf> {
    let home = std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .ok()?;
    Some(
        std::path::PathBuf::from(home)
            .join(".muse-hub")
            .join("layout.json"),
    )
}

fn save_layout(app: &AppHandle) {
    let Some(path) = layout_path() else {
        return;
    };
    let state = app.state::<Mutex<Pestanas>>();
    let Ok(guard) = state.lock() else {
        return;
    };
    let saved = SavedLayout {
        groups: guard
            .groups
            .iter()
            .map(|group| SavedGroup {
                id: group.id.clone(),
                name: group.name.clone(),
            })
            .collect(),
        slots: (1..=MAX_TABS as u64)
            .filter_map(|slot| {
                let name = guard.names.get(&slot).cloned();
                let group_id = guard.assignments.get(&slot).cloned();
                if name.is_none() && group_id.is_none() {
                    None
                } else {
                    Some(SavedSlot {
                        slot,
                        name,
                        group_id,
                    })
                }
            })
            .collect(),
        active_group: guard.active_group.clone(),
        preset: guard.preset.clone(),
        scale: guard.scale,
        next_group: guard.next_group,
    };
    drop(guard);
    let Some(dir) = path.parent() else {
        return;
    };
    let _ = std::fs::create_dir_all(dir);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
    }
    let Ok(json) = serde_json::to_vec_pretty(&saved) else {
        return;
    };
    let tmp = path.with_extension("json.tmp");
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    if let Ok(mut file) = options.open(&tmp) {
        use std::io::Write;
        if file.write_all(&json).is_ok() {
            let _ = std::fs::rename(&tmp, &path);
        }
    }
}

fn load_layout(app: &AppHandle) {
    let Some(path) = layout_path() else {
        return;
    };
    let Ok(text) = std::fs::read_to_string(path) else {
        return;
    };
    let Ok(saved) = serde_json::from_str::<SavedLayout>(&text) else {
        return;
    };
    let state = app.state::<Mutex<Pestanas>>();
    let Ok(mut guard) = state.lock() else {
        return;
    };
    guard.groups = saved
        .groups
        .into_iter()
        .filter(|group| !group.id.is_empty() && group.id != UNGROUPED)
        .map(|group| GroupInfo {
            id: group.id,
            name: group.name,
        })
        .collect();
    guard.names.clear();
    guard.assignments.clear();
    for slot in saved.slots {
        if let Some(name) = slot.name.filter(|name| !name.trim().is_empty()) {
            guard.names.insert(slot.slot, name);
        }
        if let Some(group_id) = slot.group_id {
            if guard.groups.iter().any(|group| group.id == group_id) {
                guard.assignments.insert(slot.slot, group_id);
            }
        }
    }
    guard.active_group = saved
        .active_group
        .filter(|id| id == UNGROUPED || guard.groups.iter().any(|group| &group.id == id));
    if matches!(saved.preset.as_str(), "16:9" | "9:16" | "1:1" | "libre") {
        guard.preset = saved.preset;
    }
    guard.scale = saved.scale.clamp(MIN_SCALE, MAX_SCALE);
    guard.next_group = saved.next_group.max(1);
}

fn normalize_group_name(name: &str) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 40 {
        return Err("El nombre del grupo debe tener entre 1 y 40 caracteres.".into());
    }
    Ok(name.to_string())
}

#[tauri::command]
fn create_group(app: AppHandle, name: String) -> Result<GroupInfo, String> {
    let name = normalize_group_name(&name)?;
    let group = {
        let state = app.state::<Mutex<Pestanas>>();
        let mut guard = state.lock().map_err(|_| "Estado bloqueado.".to_string())?;
        let id = format!("g{}", guard.next_group);
        guard.next_group += 1;
        let group = GroupInfo { id, name };
        guard.groups.push(group.clone());
        group
    };
    save_layout(&app);
    Ok(group)
}

#[tauri::command]
fn rename_group(app: AppHandle, id: String, name: String) -> Result<(), String> {
    let name = normalize_group_name(&name)?;
    {
        let state = app.state::<Mutex<Pestanas>>();
        let mut guard = state.lock().map_err(|_| "Estado bloqueado.".to_string())?;
        let Some(group) = guard.groups.iter_mut().find(|group| group.id == id) else {
            return Err("Ese grupo no existe.".into());
        };
        group.name = name;
    }
    save_layout(&app);
    Ok(())
}

#[tauri::command]
fn delete_group(app: AppHandle, id: String) -> Result<(), String> {
    {
        let state = app.state::<Mutex<Pestanas>>();
        let mut guard = state.lock().map_err(|_| "Estado bloqueado.".to_string())?;
        let before = guard.groups.len();
        guard.groups.retain(|group| group.id != id);
        if guard.groups.len() == before {
            return Err("Ese grupo no existe.".into());
        }
        guard.assignments.retain(|_, group_id| group_id != &id);
        if guard.active_group.as_deref() == Some(id.as_str()) {
            guard.active_group = None;
        }
    }
    save_layout(&app);
    relayout_soon(&app);
    Ok(())
}

#[tauri::command]
fn set_active_group(app: AppHandle, group_id: Option<String>) -> Result<(), String> {
    {
        let state = app.state::<Mutex<Pestanas>>();
        let mut guard = state.lock().map_err(|_| "Estado bloqueado.".to_string())?;
        guard.active_group = match group_id {
            None => None,
            Some(id) if id == UNGROUPED => Some(UNGROUPED.to_string()),
            Some(id) if guard.groups.iter().any(|group| group.id == id) => Some(id),
            Some(_) => return Err("Ese grupo no existe.".into()),
        };
        if let Some(label) = guard.focused_label.clone() {
            let slot = guard
                .tabs
                .iter()
                .find(|tab| tab.label == label)
                .map(|tab| tab.slot);
            if let Some(slot) = slot {
                if !in_active_view(slot, guard.active_group.as_deref(), &guard.assignments) {
                    guard.focused_label = None;
                }
            }
        }
        guard.scroll_y = 0.0;
    }
    save_layout(&app);
    relayout_soon(&app);
    Ok(())
}

#[tauri::command]
fn assign_group(app: AppHandle, slot: u64, group_id: Option<String>) -> Result<(), String> {
    if !(1..=MAX_TABS as u64).contains(&slot) {
        return Err(format!("El slot debe estar entre 1 y {MAX_TABS}."));
    }
    {
        let state = app.state::<Mutex<Pestanas>>();
        let mut guard = state.lock().map_err(|_| "Estado bloqueado.".to_string())?;
        match group_id {
            None => {
                guard.assignments.remove(&slot);
            }
            Some(id) => {
                if !guard.groups.iter().any(|group| group.id == id) {
                    return Err("Ese grupo no existe.".into());
                }
                guard.assignments.insert(slot, id);
            }
        }
    }
    save_layout(&app);
    relayout_soon(&app);
    Ok(())
}

#[tauri::command]
fn rename_tab(app: AppHandle, slot: u64, name: Option<String>) -> Result<(), String> {
    if !(1..=MAX_TABS as u64).contains(&slot) {
        return Err(format!("El slot debe estar entre 1 y {MAX_TABS}."));
    }
    {
        let state = app.state::<Mutex<Pestanas>>();
        let mut guard = state.lock().map_err(|_| "Estado bloqueado.".to_string())?;
        match name
            .map(|name| name.trim().to_string())
            .filter(|name| !name.is_empty())
        {
            None => {
                guard.names.remove(&slot);
            }
            Some(name) => {
                if name.chars().count() > 40 {
                    return Err("El nombre puede tener hasta 40 caracteres.".into());
                }
                guard.names.insert(slot, name);
            }
        }
    }
    save_layout(&app);
    Ok(())
}

#[tauri::command]
fn split_groups(app: AppHandle, count: u32) -> Result<Vec<GroupInfo>, String> {
    if !(2..=8).contains(&count) {
        return Err("La cantidad de grupos debe estar entre 2 y 8.".into());
    }
    let groups = {
        let state = app.state::<Mutex<Pestanas>>();
        let mut guard = state.lock().map_err(|_| "Estado bloqueado.".to_string())?;
        let mut groups = Vec::with_capacity(count as usize);
        for index in 1..=count {
            let name = format!("Grupo {index}");
            if let Some(existing) = guard.groups.iter().find(|group| group.name == name) {
                groups.push(existing.clone());
            } else {
                let id = format!("g{}", guard.next_group);
                guard.next_group += 1;
                let group = GroupInfo { id, name };
                guard.groups.push(group.clone());
                groups.push(group);
            }
        }
        let open: Vec<u64> = guard.tabs.iter().map(|tab| tab.slot).collect();
        for (index, slot) in open.into_iter().enumerate() {
            let group = &groups[index % groups.len()];
            guard.assignments.insert(slot, group.id.clone());
        }
        guard.active_group = None;
        guard.scroll_y = 0.0;
        groups
    };
    save_layout(&app);
    relayout_soon(&app);
    Ok(groups)
}

fn list_tab_snapshots(app: &AppHandle) -> Result<Vec<control::TabSnapshot>, String> {
    let state = app.state::<Mutex<Pestanas>>();
    let guard = state.lock().map_err(|_| "Estado bloqueado.".to_string())?;
    let focused = guard.focused_label.clone();
    let mut out = Vec::with_capacity(guard.tabs.len());
    for tab in &guard.tabs {
        let url = app
            .get_webview(&tab.label)
            .and_then(|webview| webview.url().ok())
            .map(|url| url.to_string());
        let group_id = guard.assignments.get(&tab.slot).cloned();
        let group_name = group_id.as_ref().and_then(|id| {
            guard
                .groups
                .iter()
                .find(|group| &group.id == id)
                .map(|group| group.name.clone())
        });
        out.push(control::TabSnapshot {
            slot: tab.slot,
            label: tab.label.clone(),
            url,
            zoom: tab.zoom,
            focused: focused.as_deref() == Some(tab.label.as_str()),
            name: guard.names.get(&tab.slot).cloned(),
            group_id,
            group_name,
            in_view: in_active_view(tab.slot, guard.active_group.as_deref(), &guard.assignments),
        });
    }
    Ok(out)
}

struct HubControl {
    app: AppHandle,
}

impl HubControl {
    fn label(&self, slot: u64) -> Result<String, control::ControlError> {
        let tabs = list_tab_snapshots(&self.app).map_err(control::ControlError::Failed)?;
        tabs.into_iter()
            .find(|tab| tab.slot == slot)
            .map(|tab| tab.label)
            .ok_or_else(|| {
                control::ControlError::NotFound(format!("La pestaña {slot} no está abierta."))
            })
    }
}

impl control::TabControl for HubControl {
    fn list_tabs(&self) -> Result<Vec<control::TabSnapshot>, control::ControlError> {
        list_tab_snapshots(&self.app).map_err(control::ControlError::Failed)
    }

    fn open_tabs(
        &self,
        url: &str,
        count: u32,
        slot: Option<u64>,
    ) -> Result<Vec<control::TabSnapshot>, control::ControlError> {
        let opened = open_tabs_impl(&self.app, url, count, slot)
            .map_err(control::ControlError::BadRequest)?;
        let snaps = list_tab_snapshots(&self.app).unwrap_or_default();
        Ok(opened
            .into_iter()
            .map(|tab| {
                snaps
                    .iter()
                    .find(|snap| snap.slot == tab.slot)
                    .cloned()
                    .unwrap_or(control::TabSnapshot::basic(
                        tab.slot, tab.label, None, tab.zoom, false,
                    ))
            })
            .collect())
    }

    fn refresh_tab(&self, slot: u64) -> Result<(), control::ControlError> {
        let label = self.label(slot)?;
        refresh_tab_impl(&self.app, &label).map_err(|error| {
            if error.contains("ya no existe") {
                control::ControlError::NotFound(error)
            } else {
                control::ControlError::Failed(error)
            }
        })
    }

    fn close_tab(&self, slot: u64) -> Result<(), control::ControlError> {
        let label = self.label(slot)?;
        close_tab_impl(&self.app, &label).map_err(control::ControlError::Failed)
    }

    fn eval_in_page(&self, slot: u64, javascript: &str) -> Result<String, control::ControlError> {
        let label = self.label(slot)?;
        let webview = self
            .app
            .get_webview(&label)
            .ok_or_else(|| control::ControlError::NotFound("Esa pestaña ya no existe.".into()))?;
        let (tx, rx) = std::sync::mpsc::channel();
        webview
            .eval_with_callback(javascript, move |payload| {
                let _ = tx.send(payload);
            })
            .map_err(|error| {
                control::ControlError::Failed(format!("No se pudo evaluar JavaScript: {error}"))
            })?;
        match rx.recv_timeout(std::time::Duration::from_secs(control::EVAL_TIMEOUT_SECS)) {
            Ok(payload) => Ok(payload),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => Err(control::ControlError::Timeout(
                "Tiempo de espera agotado esperando el resultado de la pestaña.".into(),
            )),
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                Err(control::ControlError::Failed(
                    "La pestaña cerró antes de devolver un resultado.".into(),
                ))
            }
        }
    }

    fn groups(&self) -> Result<Vec<control::GroupSnapshot>, control::ControlError> {
        let state = self.app.state::<Mutex<Pestanas>>();
        let guard = state
            .lock()
            .map_err(|_| control::ControlError::Failed("Estado bloqueado.".into()))?;
        Ok(guard
            .groups
            .iter()
            .map(|group| control::GroupSnapshot {
                id: group.id.clone(),
                name: group.name.clone(),
            })
            .collect())
    }

    fn active_group(&self) -> Result<Option<String>, control::ControlError> {
        let state = self.app.state::<Mutex<Pestanas>>();
        let guard = state
            .lock()
            .map_err(|_| control::ControlError::Failed("Estado bloqueado.".into()))?;
        Ok(guard.active_group.clone())
    }

    fn set_active_group(&self, group_id: Option<String>) -> Result<(), control::ControlError> {
        set_active_group(self.app.clone(), group_id).map_err(map_group_error)
    }

    fn create_group(&self, name: String) -> Result<control::GroupSnapshot, control::ControlError> {
        create_group(self.app.clone(), name)
            .map(|group| control::GroupSnapshot {
                id: group.id,
                name: group.name,
            })
            .map_err(map_group_error)
    }

    fn rename_group(&self, id: String, name: String) -> Result<(), control::ControlError> {
        rename_group(self.app.clone(), id, name).map_err(map_group_error)
    }

    fn delete_group(&self, id: String) -> Result<(), control::ControlError> {
        delete_group(self.app.clone(), id).map_err(map_group_error)
    }

    fn assign_group(
        &self,
        slot: u64,
        group_id: Option<String>,
    ) -> Result<(), control::ControlError> {
        assign_group(self.app.clone(), slot, group_id).map_err(map_group_error)
    }

    fn rename_tab(&self, slot: u64, name: Option<String>) -> Result<(), control::ControlError> {
        rename_tab(self.app.clone(), slot, name).map_err(map_group_error)
    }

    fn split_groups(
        &self,
        count: u32,
    ) -> Result<Vec<control::GroupSnapshot>, control::ControlError> {
        split_groups(self.app.clone(), count)
            .map(|groups| {
                groups
                    .into_iter()
                    .map(|group| control::GroupSnapshot {
                        id: group.id,
                        name: group.name,
                    })
                    .collect()
            })
            .map_err(map_group_error)
    }
}

fn map_group_error(error: String) -> control::ControlError {
    if error.contains("no existe") {
        control::ControlError::NotFound(error)
    } else {
        control::ControlError::BadRequest(error)
    }
}

fn start_control_server(app: &AppHandle) {
    let path = match control::default_control_path() {
        Ok(path) => path,
        Err(error) => {
            eprintln!("Muse Hub: {error}");
            return;
        }
    };
    let controller = Arc::new(HubControl { app: app.clone() });
    match control::serve(controller, path.clone()) {
        Ok(running) => eprintln!(
            "Muse Hub control API en http://127.0.0.1:{} (token en {})",
            running.port,
            running.token_path.display()
        ),
        Err(error) => eprintln!("Muse Hub: la API de control no arrancó: {error}"),
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .manage(Mutex::new(Pestanas::new()))
        .setup(|app| {
            load_layout(app.handle());
            if let Some(window) = app.get_window("main") {
                let handle = app.handle().clone();
                window.on_window_event(move |event| {
                    if let WindowEvent::Resized(_) = event {
                        relayout_soon(&handle);
                    }
                });
            }
            start_control_server(app.handle());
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
            set_scale,
            set_scroll,
            grid_wheel,
            get_layout,
            create_group,
            rename_group,
            delete_group,
            set_active_group,
            assign_group,
            rename_tab,
            split_groups
        ])
        .run(tauri::generate_context!())
        .expect("error al iniciar Muse Hub");
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn profile_id_slot_one_is_unchanged() {
        // Vector fijo: si estos bytes cambian, las sesiones ya guardadas
        // de la pestaña 1 dejan de coincidir con su perfil.
        assert_eq!(
            profile_id(1),
            [
                0x8b, 0x7c, 0xf2, 0xbf, 0x43, 0x6a, 0x0d, 0x65, 0x8d, 0x02, 0xb8, 0xbf, 0x78, 0xc4,
                0x16, 0xe6,
            ]
        );
    }

    #[test]
    fn plan_slots_keeps_lowest_free_and_can_target_one() {
        assert_eq!(plan_slots(&[], 3, None).unwrap(), vec![1, 2, 3]);
        assert_eq!(plan_slots(&[1, 2, 4], 2, None).unwrap(), vec![3, 5]);
        assert_eq!(plan_slots(&[2], 1, Some(5)).unwrap(), vec![5]);
        assert!(plan_slots(&[5], 1, Some(5)).is_err());
        assert!(plan_slots(&[], 0, None).is_err());
        assert!(plan_slots(&[], 1, Some(0)).is_err());
        assert!(plan_slots(&[], 1, Some(51)).is_err());
        let full: Vec<u64> = (1..=MAX_TABS as u64).collect();
        assert!(plan_slots(&full, 1, None).is_err());
    }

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
        let rects = cell_rects(4, Some(1), 1000.0, 800.0, "libre", 1.0);
        assert_eq!(rects[1], (0.0, 0.0, 720.0, 800.0));
        assert_eq!(rects[0].0, 720.0);
        assert!((rects[0].3 - 800.0 / 3.0).abs() < 0.001);
        // Sin enfoque o con 1 pestaña: cuadrícula normal.
        assert_eq!(
            cell_rects(1, Some(0), 1000.0, 800.0, "libre", 1.0)[0],
            (0.0, 0.0, 1000.0, 800.0)
        );
        assert_eq!(
            cell_rects(4, None, 1000.0, 800.0, "libre", 1.0)[3],
            (500.0, 400.0, 500.0, 400.0)
        );
    }

    #[test]
    fn cell_rects_preset_aspect_and_scroll_content() {
        // 20 pestañas, ancho 1000: cols=5, cell_w=200.
        let vertical = cell_rects(20, None, 1000.0, 800.0, "9:16", 1.0);
        assert!((vertical[0].3 - 200.0 * 16.0 / 9.0).abs() < 0.001);
        // El contenido excede el área visible: hay scroll.
        assert!(content_height(20, None, 1000.0, 800.0, "9:16", 1.0) > 800.0);
        let square = cell_rects(20, None, 1000.0, 800.0, "1:1", 1.0);
        assert_eq!(square[0].2, square[0].3);
        let wide = cell_rects(20, None, 1000.0, 800.0, "16:9", 1.0);
        assert!((wide[0].3 - 112.5).abs() < 0.001);
    }

    #[test]
    fn scroll_reaches_the_last_row_and_webview_stays_under_the_header() {
        let width = content_width(1600.0);
        let area = 900.0;
        let rects = cell_rects(25, None, width, area, "9:16", 1.0);
        assert_eq!(rects.len(), 25);
        // 5 columnas: la fila 3 (índices 10..15, pestañas 11-15) existe
        // y la última fila son las pestañas 21-25.
        assert!((rects[10].1 - rects[0].3 * 2.0).abs() < 0.01);
        assert!((rects[20].1 - rects[0].3 * 4.0).abs() < 0.01);
        let content = content_height(25, None, width, area, "9:16", 1.0);
        let max_scroll = (content - area).max(0.0);
        let last_top = rects[20].1 - max_scroll;
        assert!(last_top < area, "la última fila queda fuera del scroll");
        assert!(last_top + rects[20].3 > area - rects[20].3);
        let frame = webview_frame(rects[0], 0.0, area).unwrap();
        assert!(frame.1 >= CONTROL_BAR_HEIGHT + HEADER_HEIGHT - 0.01);
        assert!(frame.0 + frame.2 <= width + 0.01);
        // Una celda a medio salir por arriba no tapa la barra.
        let clipped = webview_frame(rects[0], rects[0].3 * 0.5, area).unwrap();
        assert!(clipped.1 >= CONTROL_BAR_HEIGHT - 0.01);
    }

    #[test]
    fn groups_filter_the_view_without_touching_profile_ids() {
        let mut assignments = BTreeMap::new();
        assignments.insert(1, "g1".to_string());
        assignments.insert(3, "g2".to_string());
        assert!(in_active_view(1, None, &assignments));
        assert!(in_active_view(2, None, &assignments));
        assert!(in_active_view(1, Some("g1"), &assignments));
        assert!(!in_active_view(2, Some("g1"), &assignments));
        assert!(in_active_view(2, Some(UNGROUPED), &assignments));
        assert!(!in_active_view(1, Some(UNGROUPED), &assignments));
        assert_eq!(profile_id(1), profile_id(1));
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
