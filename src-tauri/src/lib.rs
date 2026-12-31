//! Muse Hub v0.6.15: cuadrícula de pestañas por ventana, cada pestaña
//! con cookies propias; grupos = ventanas nuevas independientes;
//! estado persistido en disco para restaurar al reabrir la app.
//!
//! - Ventana principal "main" + ventanas "grupo-N" (WebviewWindowBuilder),
//!   cada una con su barra de control, cuadrícula, preset y scroll general.
//! - Cada pestaña es un webview hijo nativo (add_child, API unstable)
//!   con profile_identifier ESTABLE por ventana+slot: sesiones persisten.
//! - Sin barra gruesa a la derecha del contenedor (v0.7.0, pedido de
//!   Damian): se quitó la franja de scroll individual por celda; la
//!   página usa todo el ancho y su propio scroll nativo (rueda/trackpad).
//! - Ventana independiente por contenedor (v0.7.0): 🪟 mueve UN
//!   contenedor a su ventana "solo-N" conservando perfil/sesión e
//!   internas; ↩ o cerrar esa ventana lo devuelve a su origen.
//! - Encabezado fijo (v0.6.0): el frontend lo pega al borde visible de
//!   la celda (sticky) para que nombre/botones nunca se pierdan.
//! - Perfiles compartidos OAuth (v0.6.11): los popups de conexión se
//!   enrutan por host — muse.ai/meta.ai en el perfil de la pestaña
//!   (cada Muse conserva su sesión) y el servicio externo (GitHub,
//!   Google, etc., según toggles en Herramientas) en UN perfil
//!   persistente compartido por las 25/50 pestañas. La config vive en
//!   state.json; las cookies del perfil compartido persisten tras
//!   reiniciar igual que las de cada pestaña (profile_identifier
//!   estable con namespace propio, sin tocar los perfiles por slot).
//! - Passkeys (v0.6.12): WKWebView solo autoriza WebAuthn para sitios
//!   arbitrarios con el entitlement restringido de Apple
//!   com.apple.developer.web-browser.public-key-credential (aprobación
//!   + provisioning profile + firma Developer ID; ver PASSKEYS.md).
//!   Sin eso no hay código que lo habilite; se dejó la preparación
//!   (Info.plist http/https, plantilla de entitlements sin activar)
//!   y una sonda en Herramientas para verificar el estado en vivo.
//! - Persistencia (v0.6.0): state.json en app_data_dir guarda ventanas,
//!   pestañas (slot, URL actual, zoom) y preset. Cerrar la app o una
//!   ventana restaura todo al reabrir; cerrar una pestaña con ✕ o
//!   "Cerrar todas" sí la quita del guardado.

mod live;

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use tauri::webview::{NewWindowResponse, PageLoadEvent, WebviewBuilder};
use tauri::{
    AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, State, WebviewUrl,
    WebviewWindowBuilder, WindowEvent,
};

/// v0.6.21: toolkit PEGADO arriba de cada ventana de contenedores,
/// expandible/colapsable (botón ▲/▼). Nada de ventana flotante: el
/// flotador de v0.6.20 se trababa (ventanas blancas) y Damian pidió
/// la barra pegada con opción de expandir/colapsar. Expandido =
/// barra categorizada completa; colapsado = franja mínima. El
/// estado se guarda por ventana (WindowState.toolkit_collapsed) y
/// relayout posiciona los webviews nativos debajo de la franja que
/// toque, para que nunca tapen el toolkit. Coincide con
/// --control-bar-height / TOOLKIT_*_H en el frontend.
const CONTROL_BAR_EXPANDED: f64 = 48.0; // v0.18 arriba SOLO título; toolbar completa a la izquierda
const CONTROL_BAR_COLLAPSED: f64 = 48.0; // v0.18 topbar título una fila, sin margen
/// Footer POR CONTENEDOR (Damian 2026-12-23 15:53): ya no hay
/// dock global abajo; cada celda reserva esta franja al fondo
/// para su footer HTML (Uso/Tarjetas/Lista/Grupos/Herramientas/
/// Live/Todas/EN/Subir/Bajar) y el webview nativo termina encima
/// de él, sin taparlo. 44px = target táctil en tableta.
/// Coincide con CELL_FOOTER_HEIGHT en main.ts.
const CELL_FOOTER_HEIGHT: f64 = 0.0; // v0.15 sin footer: una sola fila de toolbar por celda
/// Celdas más bajas que esto (pila lateral de enfoque, filas
/// mínimas) no llevan footer: la franja comería el webview.
const CELL_FOOTER_MIN_CELL_H: f64 = 300.0;

fn control_bar_height_win(win: &WindowState) -> f64 {
    if win.bar_h_measured.is_finite() && win.bar_h_measured >= 36.0 {
        // v0.18 clip: toolbar arriba NUNCA enorme; tope exacto
        // 48 colapsada / 84 expandida aunque el frontend mida mal.
        win.bar_h_measured.min(control_bar_height(win.toolkit_collapsed))
    } else {
        control_bar_height(win.toolkit_collapsed)
    }
}
fn control_bar_height(collapsed: bool) -> f64 {
    if collapsed {
        CONTROL_BAR_COLLAPSED
    } else {
        CONTROL_BAR_EXPANDED
    }
}
/// v0.7.0 header de SOLO 2 filas: número+nombre+chips de tabs
/// internas++tab+ventana+zoom / navegación+URL+sesión.
const HEADER_HEIGHT: f64 = 40.0; // v0.17 UNA fila: toolbar llena franja exacta; = main.ts/CSS
const MAX_TABS: usize = 50;
const GAP: f64 = 6.0;
/// v0.17 layout exacto: sidebar columna real pegada izquierda
/// (no overlay que recorta la primera columna). = main.ts/CSS.
const SIDEBAR_OPEN_W: f64 = 320.0;
const SIDEBAR_RAIL_W: f64 = 56.0;
/// v0.23 panel Tarjetas lateral FIJO y colapsable (Damian: la
/// columna de en medio con pills truncadas no servia). Enfocado
/// ocupa todo menos este panel; los demas no se pintan. = TS/CSS.
const CARDS_PANEL_W: f64 = 320.0;
fn cards_panel_w(width: f64, open: bool) -> f64 { if open { CARDS_PANEL_W.min((width*0.42).max(0.0)) } else { 0.0 } }
fn default_sidebar_w() -> f64 { SIDEBAR_OPEN_W }
/// v0.7.1: scrollbar PRINCIPAL de toda la app pegada a la derecha.
/// Los webviews nativos viven encima del HTML, así que relayout
/// reserva esta franja y ningún contenedor la tapa. Coincide con
/// SCROLLBAR_WIDTH en main.ts y #scrollbar en styles.css.
const SCROLLBAR_WIDTH: f64 = 24.0; // v0.8.7 = main.ts/styles.css
/// v0.7.1: ancho mínimo de contenedor para que el header de 2 filas
/// quepa ordenado sin amontonarse ni recortarse; si no caben las
/// columnas base, menos columnas y scroll por filas. Igual main.ts.
const MIN_CELL_WIDTH: f64 = 320.0;
const MIN_ZOOM: f64 = 0.5;
const MAX_ZOOM: f64 = 2.0;

/// Tab interna de un contenedor (v0.6.19): webview extra con el
/// MISMO profile_identifier del contenedor = misma sesión/cookies.
/// id 0 es la principal (label del contenedor, url en TabInfo.url);
/// las extra viven en inner_tabs con label "{label}-i{id}".
#[derive(Clone, Serialize, Deserialize)]
struct InnerTabInfo {
    id: u64,
    #[serde(default)]
    url: String,
}

/// Nota de log por contenedor (v0.7.9): entrada con fecha/hora
/// (epoch segundos) que persiste en state.json y viaja con el
/// contenedor al moverlo/restaurarlo. Máx. 200 por contenedor.
#[derive(Clone, Serialize, Deserialize)]
struct NoteEntry {
    id: u64,
    #[serde(default)]
    text: String,
    #[serde(default)]
    created_at: u64,
}

#[derive(Clone, Serialize, Deserialize)]
struct TabInfo {
    slot: u64,
    /// Lugar visible en la cuadrícula (v0.6.16), 1..n contiguo y
    /// editable/arrastrable. Separado de `slot`: slot+label definen
    /// el perfil persistente (sesión), position solo ordena. 0 en
    /// estados viejos = usar slot; sanitize lo normaliza a 1..n.
    #[serde(default)]
    position: u64,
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
    /// Cuenta/correo detectado en la página (v0.6.14), separado del
    /// nombre manual para que la lista/API identifiquen cada bot.
    #[serde(default)]
    account: String,
    /// URL https de la foto de perfil detectada (v0.6.14). Solo URL
    /// pública de imagen; jamás cookies ni datos de sesión.
    #[serde(default)]
    avatar_url: String,
    /// Avatar elegido a mano por Damian (v0.9.2): la detección
    /// automática NUNCA lo pisa. Puede ser data:image (subido).
    #[serde(default)]
    avatar_manual: bool,
    #[serde(default)]
    tag: String,
    /// Grupo persistente del bot (v0.6.15): tonakayo/rona/radios/
    /// mellowd o personalizado. Viaja con la pestaña al moverla de
    /// ventana; el perfil/sesión no cambia al asignar grupo.
    #[serde(default)]
    group_id: String,
    #[serde(default)]
    color: String,
    #[serde(default)]
    muted: bool,
    #[serde(default)]
    suspended: bool,
    /// Tabs internas extra (v0.6.19), sin contar la principal (id 0).
    #[serde(default)]
    inner_tabs: Vec<InnerTabInfo>,
    /// Id de la tab interna activa (0 = principal).
    #[serde(default)]
    inner_active: u64,
    /// Siguiente id interno libre (nunca se reusa: labels únicos).
    #[serde(default)]
    inner_next: u64,
    /// Log de notas con fecha/hora (v0.7.9), orden cronológico.
    #[serde(default)]
    notes: Vec<NoteEntry>,
}

impl TabInfo {
    fn new(slot: u64, label: String, url: String) -> Self {
        Self {
            slot,
            position: slot,
            label,
            zoom: 1.0,
            url,
            profile_index: 0,
            profile_slot: 0,
            name: String::new(),
            account: String::new(),
            avatar_url: String::new(),
            avatar_manual: false,
            tag: String::new(),
            group_id: String::new(),
            color: String::new(),
            muted: false,
            suspended: false,
            inner_tabs: Vec::new(),
            inner_active: 0,
            inner_next: 1,
            notes: Vec::new(),
        }
    }
    /// Label del webview de una tab interna.
    fn inner_label(&self, id: u64) -> String {
        if id == 0 {
            self.label.clone()
        } else {
            format!("{}-i{}", self.label, id)
        }
    }
    /// Label del webview activo (el visible / destino de acciones).
    fn active_label(&self) -> String {
        if self.inner_active != 0 && self.inner_tabs.iter().any(|t| t.id == self.inner_active) {
            self.inner_label(self.inner_active)
        } else {
            self.label.clone()
        }
    }
    /// Todas las tabs internas: (id, label, url), principal primero.
    fn all_inners(&self) -> Vec<(u64, String, String)> {
        let mut out = vec![(0, self.label.clone(), self.url.clone())];
        for t in &self.inner_tabs {
            out.push((t.id, self.inner_label(t.id), t.url.clone()));
        }
        out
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
    /// Columnas elegidas 2-6 (v0.7.9; antes "Filas" v0.7.5, Damian
    /// pidió columnas: 4 = 4 contenedores a lo ancho); 0 = Auto.
    /// El alias migra el valor guardado de visible_rows a columnas.
    #[serde(default, alias = "visible_rows")]
    columns: u8,
    /// v0.8.6 filas visibles libres 1-20; 0 = Auto (preset).
    /// Columnas+Filas fuerzan Tamaño=Libre (set_grid).
    #[serde(default)]
    rows: u8,
    /// v0.8.6 modo captura: webviews ocultos temporalmente.
    #[serde(skip)]
    capture_hidden: bool,
    /// Grupo dueño de esta ventana (v0.6.15), vacío = principal/mixta.
    #[serde(default)]
    group_id: String,
    /// Título persistente de la ventana (nombre del grupo).
    #[serde(default)]
    title: String,
    /// Grupo activo en la toolbar (v0.6.15): clic en chip lo activa,
    /// filtra lista/búsqueda y es el destino del broadcast.
    #[serde(default)]
    active_group_id: String,
    #[serde(default)]
    tabs: Vec<TabInfo>,
    #[serde(skip)]
    focused_label: Option<String>,
    /// v0.9.0 vista tarjetas reconocimiento: webviews ocultos.
    #[serde(skip)]
    cards_mode: bool,
    /// v0.23 panel Tarjetas lateral abierto (colapsable).
    #[serde(skip, default = "default_true")]
    cards_panel_open: bool,
    #[serde(skip)]
    scroll_y: f64,
    /// Búsqueda temporal (v0.6.16): labels que coinciden, en orden;
    /// relayout los pone primero (primer recuadro = primera
    /// coincidencia) SIN cambiar position. Al limpiar la búsqueda
    /// vuelve vacío y cada pestaña regresa a su lugar original.
    #[serde(skip)]
    search_preview_labels: Vec<String>,
    /// Toolkit pegado colapsado (v0.6.21): false = expandido (116px),
    /// true = franja mínima (40px). Persistido por ventana; estados
    /// viejos sin el campo abren expandidos.
    #[serde(default)]
    toolkit_collapsed: bool,
    /// Alto REAL medido de la toolbar responsive (v0.9.2): el
    /// frontend lo reporta al envolver botones en ventana angosta;
    /// 0 = default 116/40. No se persiste (depende del ancho).
    #[serde(skip)]
    bar_h_measured: f64,
    /// Ventana de origen si es ventana independiente de un contenedor
    /// (v0.7.0, label "solo-N"): a dónde regresa al devolverlo o al
    /// cerrar la ventana. Vacío en ventanas normales/estados viejos.
    #[serde(default)]
    solo_origin: String,
    /// v0.8.4 dropdown Tabs abierto: (label, px extra sobre el
    /// webview). El webview de ese contenedor BAJA debajo del menú
    /// en vez de ocultarse (quedaba en blanco oscuro, captura
    /// container 3); al cerrar vuelve exacto. No se persiste.
    #[serde(skip)]
    menu_overlay: Option<(String, f64)>,
    /// Overlay HTML abierto (tooltip/help card, Damian
    /// 2026-12-23 "se esconde atrás del contenedor"): rect en
    /// coordenadas de ventana. Los webviews nativos pintan
    /// SIEMPRE encima del HTML (z-index no aplica entre capas
    /// nativas), así que relayout recorta/achica el webview que
    /// intersecte el overlay para que el HTML se vea completo.
    /// No se persiste.
    #[serde(skip)]
    html_overlay: Option<(f64, f64, f64, f64)>,
    /// v0.17 ancho sidebar (264 abierta / 56 rail) de ESTA ventana:
    /// la cuadrícula empieza pegada a su borde derecho exacto.
    #[serde(skip, default = "default_sidebar_w")]
    sidebar_w: f64,
    /// Estado INDEPENDIENTE por ventana/grupo (bug v0.16): esta
    /// ventana estaba abierta en la sesión. Cerrar una ventana solo
    /// apaga SU was_open; nunca sobrescribe ni borra las demás.
    /// Estados viejos sin el campo: true (merge de todas las que
    /// traen contenedores, así la de 28 no queda tapada por la
    /// última separada de 7).
    #[serde(default = "default_true")]
    was_open: bool,
    /// Último foco de ESTA ventana (epoch secs). Solo ordena;
    /// jamás decide qué se restaura (eso era el bug: la última
    /// enfocada/cerrada pisaba la sesión).
    #[serde(default)]
    last_focused_at: u64,
}

impl WindowState {
    fn new(label: &str, index: u64) -> Self {
        Self {
            label: label.into(),
            index,
            preset: "libre".into(),
            columns: 0,
            rows: 0,
            capture_hidden: false,
            group_id: String::new(),
            title: String::new(),
            active_group_id: String::new(),
            tabs: Vec::new(),
            focused_label: None,
            cards_mode: false,
            cards_panel_open: true,
            scroll_y: 0.0,
            search_preview_labels: Vec::new(),
            toolkit_collapsed: false,
            bar_h_measured: 0.0,
            solo_origin: String::new(),
            menu_overlay: None,
            html_overlay: None,
            sidebar_w: SIDEBAR_OPEN_W,
            was_open: true,
            last_focused_at: 0,
        }
    }
    fn free_slot(&self) -> Option<u64> {
        (1..=MAX_TABS as u64).find(|s| !self.tabs.iter().any(|t| t.slot == *s))
    }
}

/// Orden visible (v0.6.16): ordena por position (0 = slot, estados
/// viejos) y renumera 1..n contiguo. Nunca toca slot/label/perfil:
/// reorganizar no puede mezclar sesiones.
fn normalize_positions(tabs: &mut Vec<TabInfo>) {
    tabs.sort_by_key(|t| (if t.position == 0 { t.slot } else { t.position }, t.slot));
    for (i, tab) in tabs.iter_mut().enumerate() {
        tab.position = i as u64 + 1;
    }
}

/// Mueve una pestaña al lugar `to_position` (1-based, se recorta a
/// 1..n) y renumera. Devuelve el lugar final.
fn move_tab_in_vec(tabs: &mut Vec<TabInfo>, label: &str, to_position: u64) -> Option<u64> {
    let from = tabs.iter().position(|t| t.label == label)?;
    let tab = tabs.remove(from);
    let to = (to_position.max(1) as usize).min(tabs.len() + 1) - 1;
    tabs.insert(to, tab);
    for (i, t) in tabs.iter_mut().enumerate() {
        t.position = i as u64 + 1;
    }
    Some(to as u64 + 1)
}

/// Orden de despliegue con búsqueda temporal: coincidencias primero
/// (en su orden original), luego el resto. Sin preview = original.
/// v0.7.1: el grupo elegido filtra la cuadrícula. "" (Todos) =
/// todos; con grupo, solo sus contenedores se posicionan/muestran
/// y los demás webviews se ocultan (sesión intacta). Igual que
/// visibleTabs() en main.ts.
fn visible_tabs(win: &WindowState) -> Vec<&TabInfo> {
    win.tabs
        .iter()
        .filter(|t| win.active_group_id.is_empty() || t.group_id == win.active_group_id)
        .collect()
}

#[allow(dead_code)] // usado por tests; relayout filtra por grupo primero
fn preview_order<'a>(tabs: &'a [TabInfo], preview: &[String]) -> Vec<&'a TabInfo> {
    if preview.is_empty() {
        return tabs.iter().collect();
    }
    let mut out: Vec<&TabInfo> = preview
        .iter()
        .filter_map(|label| tabs.iter().find(|t| &t.label == label))
        .collect();
    out.extend(tabs.iter().filter(|t| !preview.contains(&t.label)));
    out
}

/// Perfil compartido por servicio (v0.6.11): una sola sesión
/// persistente de ese servicio para los popups OAuth de todas las
/// pestañas. Solo se guarda la config (activado/no); las cookies
/// viven en el WKWebsiteDataStore de su profile_identifier estable.
#[derive(Clone, Serialize, Deserialize)]
struct SharedProfile {
    id: String,
    label: String,
    login_url: String,
    enabled: bool,
}

/// Servicios con perfil compartido disponible. GitHub activado por
/// defecto (pedido de Damian: las 25 Muses autorizan como RMD967);
/// el resto apagado hasta que él lo active en Herramientas, porque
/// compartir Google/Microsoft/etc. significa que TODAS las Muse
/// conectan la MISMA cuenta de ese servicio.
fn default_shared_profiles() -> Vec<SharedProfile> {
    let mk = |id: &str, label: &str, login_url: &str, enabled: bool| SharedProfile {
        id: id.into(),
        label: label.into(),
        login_url: login_url.into(),
        enabled,
    };
    vec![
        mk("github", "GitHub", "https://github.com/login", true),
        mk("google", "Google", "https://accounts.google.com/", false),
        mk(
            "microsoft",
            "Microsoft",
            "https://login.microsoftonline.com/",
            false,
        ),
        mk(
            "ghl",
            "GoHighLevel / Tonakayo",
            "https://app.tonakayo.com/",
            false,
        ),
        mk(
            "facebook",
            "Facebook / Meta",
            "https://www.facebook.com/login",
            false,
        ),
        mk(
            "cloudflare",
            "Cloudflare",
            "https://dash.cloudflare.com/login",
            false,
        ),
        mk(
            "stripe",
            "Stripe",
            "https://dashboard.stripe.com/login",
            false,
        ),
    ]
}

/// Grupo persistente de bots (v0.6.15): Tonakayo, Rona, Radios FBL y
/// MellowD solo como semilla inicial (v0.6.22: Damian puede
/// renombrarlos, recolorearlos, reordenarlos o borrarlos y eso se
/// respeta al reabrir; nunca se vuelven a imponer). Vive en state.json (no en
/// localStorage): sobrevive reinicios y actualizaciones. Cada bot
/// guarda su group_id; abrir el grupo mueve sus bots a una ventana
/// con ese nombre conservando profile_index/profile_slot (sesión).
#[derive(Clone, Serialize, Deserialize)]
struct BotGroup {
    id: String,
    name: String,
    color: String,
}

fn default_bot_groups() -> Vec<BotGroup> {
    let mk = |id: &str, name: &str, color: &str| BotGroup {
        id: id.into(),
        name: name.into(),
        color: color.into(),
    };
    vec![
        mk("tonakayo", "Tonakayo", "#A259FF"),
        mk("rona", "Rona", "#ffd166"),
        mk("radios", "Radios FBL", "#2ec4b6"),
        mk("mellowd", "MellowD", "#4cc9f0"),
    ]
}

/// Auto-asignación prudente solo por marcas inequívocas en
/// cuenta/nombre/etiqueta; nunca pisa un grupo ya asignado a mano.
fn infer_group_id(tab: &TabInfo) -> &'static str {
    let hay = format!("{} {} {}", tab.account, tab.name, tab.tag).to_lowercase();
    if hay.contains("mellowd") {
        "mellowd"
    } else if hay.contains("radiosfbl") || hay.contains("radios fbl") || hay.contains("cosfbl") {
        "radios"
    } else if hay.contains("tonakayo") {
        "tonakayo"
    } else {
        ""
    }
}

#[derive(Serialize)]
struct BotGroupInfo {
    id: String,
    name: String,
    color: String,
    /// Bots del grupo en TODAS las ventanas / en esta ventana.
    total: usize,
    here: usize,
    /// Ventana del grupo si ya está abierta como ventana propia.
    window_label: String,
}

/// Historial de navegación (v0.7.7): páginas/links abiertos en el Hub
/// o en el navegador de la Mac, persistente en state.json. Sin
/// cookies ni contraseñas: solo URL (sin credenciales), nombre de la
/// pestaña/origen y hora. Dedupe por URL: reabrir sube al frente.
#[derive(Clone, Serialize, Deserialize)]
struct HistoryEntry {
    id: u64,
    url: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    source: String,
    #[serde(default)]
    window_label: String,
    #[serde(default)]
    opened_at: u64,
    #[serde(default)]
    visits: u64,
}

/// Pestaña cerrada recuperable (v0.7.7): snapshot completo del
/// contenedor (o de una tab interna) al cerrarlo, para restaurarlo
/// con su sesión/perfil, grupo, nombre, zoom e internas. La sesión
/// nunca se borra al cerrar; esto guarda DÓNDE estaba.
#[derive(Clone, Serialize, Deserialize)]
struct ClosedTab {
    id: u64,
    #[serde(default)]
    closed_at: u64,
    window_label: String,
    #[serde(default)]
    window_index: u64,
    #[serde(default)]
    window_title: String,
    /// Label del contenedor si lo cerrado fue una tab interna suya;
    /// vacío = se cerró el contenedor completo.
    #[serde(default)]
    container_label: String,
    tab: TabInfo,
}

const MAX_HISTORY: usize = 500;
const MAX_CLOSED_TABS: usize = 100;

#[derive(Clone, Serialize, Deserialize)]
struct AppState {
    windows: Vec<WindowState>,
    next_group: u64,
    #[serde(default = "default_shared_profiles")]
    shared_profiles: Vec<SharedProfile>,
    #[serde(default = "default_bot_groups")]
    groups: Vec<BotGroup>,
    /// API local de control (v0.6.14): APAGADA por defecto. Solo
    /// 127.0.0.1 + token; escritura requiere segundo toggle.
    #[serde(default)]
    control_api_enabled: bool,
    #[serde(default)]
    control_api_write_enabled: bool,
    /// Puente Muse→Hub sin Terminal (v0.7.2): cola local de comandos
    /// en ~/Documents/MuseHubQueue, APAGADA por defecto. Nada se
    /// ejecuta sin aprobación explícita de Damian en Herramientas.
    #[serde(default)]
    command_queue_enabled: bool,
    /// Link por defecto al abrir pestañas (v0.6.15): muse.ai,
    /// cambiable en Herramientas y persistente en state.json.
    #[serde(default = "default_link")]
    default_url: String,
    /// LEGADO v0.7.9 (bug v0.16): ya NO filtra el restore. Antes
    /// "solo la última ventana" hacía que al cerrar varias ventanas
    /// fuera de orden la última separada (7) tapara al grupo de
    /// 28/29. El restore fusiona TODAS las ventanas was_open; el
    /// campo se conserva solo para compatibilidad de state.json.
    #[serde(default = "default_true")]
    restore_last_window_only: bool,
    /// Última ventana enfocada (v0.7.9). Solo foco/orden: nunca
    /// decide qué ventana se restaura ni sobrescribe la sesión.
    #[serde(default)]
    last_window_label: String,
    /// Historial + pestañas cerradas restaurables (v0.7.7).
    #[serde(default)]
    history: Vec<HistoryEntry>,
    #[serde(default)]
    closed_tabs: Vec<ClosedTab>,
    #[serde(default)]
    next_history_id: u64,
}

fn default_true() -> bool {
    true
}

fn default_link() -> String {
    "https://muse.ai/".into()
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// URL segura para historial: http(s) y sin usuario/contraseña.
fn history_url(raw: &str) -> Option<String> {
    let mut url: tauri::Url = raw.trim().parse().ok()?;
    if url.scheme() != "http" && url.scheme() != "https" {
        return None;
    }
    let _ = url.set_username("");
    let _ = url.set_password(None);
    Some(url.to_string())
}

impl AppState {
    fn alloc_history_id(&mut self) -> u64 {
        let id = self.next_history_id.max(1);
        self.next_history_id = id + 1;
        id
    }
    /// Registra una página abierta (v0.7.7). Misma URL = sube al
    /// frente y suma visita, no duplica (25 Muse en muse.ai = 1).
    fn record_history(&mut self, url: &str, title: &str, source: &str, window_label: &str) {
        let Some(url) = history_url(url) else { return };
        if let Some(pos) = self.history.iter().position(|h| h.url == url) {
            let mut entry = self.history.remove(pos);
            entry.opened_at = now_secs();
            entry.visits = entry.visits.saturating_add(1).max(1);
            if !title.trim().is_empty() {
                entry.title = title.trim().chars().take(120).collect();
            }
            if !source.trim().is_empty() {
                entry.source = source.trim().chars().take(120).collect();
            }
            entry.window_label = window_label.to_string();
            self.history.insert(0, entry);
        } else {
            let id = self.alloc_history_id();
            self.history.insert(
                0,
                HistoryEntry {
                    id,
                    url,
                    title: title.trim().chars().take(120).collect(),
                    source: source.trim().chars().take(120).collect(),
                    window_label: window_label.to_string(),
                    opened_at: now_secs(),
                    visits: 1,
                },
            );
        }
        self.history.truncate(MAX_HISTORY);
    }
    /// Guarda un contenedor/tab interna cerrada para restaurarla.
    fn record_closed(
        &mut self,
        window_label: &str,
        window_index: u64,
        window_title: &str,
        container_label: &str,
        tab: TabInfo,
    ) {
        let id = self.alloc_history_id();
        self.closed_tabs.insert(
            0,
            ClosedTab {
                id,
                closed_at: now_secs(),
                window_label: window_label.to_string(),
                window_index,
                window_title: window_title.trim().chars().take(60).collect(),
                container_label: container_label.to_string(),
                tab,
            },
        );
        self.closed_tabs.truncate(MAX_CLOSED_TABS);
    }
}

/// Nombre legible de una pestaña para historial/cerradas.
fn tab_display_name(tab: &TabInfo) -> String {
    if !tab.name.trim().is_empty() {
        tab.name.trim().to_string()
    } else if !tab.account.trim().is_empty() {
        tab.account.trim().to_string()
    } else {
        format!(
            "Pestaña {}",
            if tab.position > 0 {
                tab.position
            } else {
                tab.slot
            }
        )
    }
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            windows: vec![WindowState::new("main", 1)],
            next_group: 2,
            shared_profiles: default_shared_profiles(),
            groups: default_bot_groups(),
            control_api_enabled: false,
            control_api_write_enabled: false,
            command_queue_enabled: false,
            restore_last_window_only: true,
            last_window_label: String::new(),
            default_url: default_link(),
            history: Vec::new(),
            closed_tabs: Vec::new(),
            next_history_id: 1,
        }
    }
}

/// Geometría AUTORITATIVA de la cuadrícula (v0.8.1): la calcula
/// Rust con el tamaño real de la ventana y el frontend dibuja los
/// headers EXACTAMENTE con estos rects. Antes TS y Rust calculaban
/// por separado y cualquier divergencia de entradas (alto del
/// toolkit, scroll, resize) desfasaba headers HTML vs webviews
/// nativos: la fila 2 del header quedaba tapada en casi todos los
/// contenedores y solo el último se veía bien (capturas Damian
/// 2026-12-19). Una sola fuente de verdad.
#[derive(Serialize, Clone)]
struct CellGeometry {
    label: String,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    header_h: f64,
    focused_side: bool,
}

#[derive(Serialize, Clone)]
struct GridGeometry {
    grid_x: f64,
    sidebar_w: f64,
    grid_width: f64,
    area_height: f64,
    bar_h: f64,
    scroll_y: f64,
    /// v0.9.2: máximo scroll autoritativo (con filas elegidas).
    max_scroll: f64,
    cells: Vec<CellGeometry>,
}

#[derive(Serialize)]
struct LayoutInfo {
    tabs: Vec<TabInfo>,
    focused_label: Option<String>,
    cards_mode: bool,
    cards_panel_open: bool,
    preset: String,
    columns: u8,
    rows: u8,
    capture_hidden: bool,
    scroll_y: f64,
    control_bar_height: f64,
    header_height: f64,
    gap: f64,
    max_tabs: usize,
    window_label: String,
    groups: Vec<BotGroupInfo>,
    window_group_id: String,
    window_title: String,
    active_group_id: String,
    default_url: String,
    /// Preview de búsqueda temporal (v0.6.16): coincidencias al
    /// frente sin cambiar position; headers y webviews en el mismo
    /// orden. La búsqueda vive en el toolkit pegado (v0.6.21).
    search_preview_labels: Vec<String>,
    /// Toolkit pegado colapsado/expandido de esta ventana (v0.6.21).
    toolkit_collapsed: bool,
    /// Ajuste v0.7.9: al abrir solo la última ventana (default ON).
    restore_last_window_only: bool,
    /// v0.8.1: rects exactos por contenedor (ver GridGeometry).
    geometry: Option<GridGeometry>,
}

fn state_path(app: &AppHandle) -> Option<std::path::PathBuf> {
    let dir = app.path().app_data_dir().ok()?;
    let _ = std::fs::create_dir_all(&dir);
    Some(dir.join("state.json"))
}

/// Backups rotativos con fecha (incidente 2026-12-23: el único
/// state.json.bak se sobrescribía en CADA guardado; un estado malo
/// guardado dos veces borraba el bueno). Ahora: .bak sigue siendo el
/// paso anterior, y además un backup con fecha en backups/ como
/// máximo cada 10 min, conservando los últimos 10. load_state cae a
/// ellos si principal y .bak fallan.
const DATED_BACKUP_EVERY_SECS: u64 = 600;
const DATED_BACKUP_KEEP: usize = 10;

fn dated_backup_name(epoch_secs: u64) -> String {
    format!("state-backup-{epoch_secs:010}.json")
}

fn should_dated_backup(last: u64, now: u64) -> bool {
    last == 0 || now.saturating_sub(last) >= DATED_BACKUP_EVERY_SECS
}

/// De una lista de nombres de backup, cuáles sobran (los más viejos)
/// para conservar `keep`. Orden lexicográfico = cronológico por el
/// epoch con ceros a la izquierda.
fn backups_to_prune(names: &[String], keep: usize) -> Vec<String> {
    let mut sorted: Vec<String> = names
        .iter()
        .filter(|n| n.starts_with("state-backup-") && n.ends_with(".json"))
        .cloned()
        .collect();
    sorted.sort();
    let excess = sorted.len().saturating_sub(keep);
    sorted.into_iter().take(excess).collect()
}

fn rotate_dated_backup(path: &std::path::Path) {
    use std::sync::atomic::{AtomicU64, Ordering};
    static LAST: AtomicU64 = AtomicU64::new(0);
    let now = now_secs();
    if !should_dated_backup(LAST.load(Ordering::Relaxed), now) {
        return;
    }
    let Some(dir) = path.parent().map(|d| d.join("backups")) else { return };
    if std::fs::create_dir_all(&dir).is_err() || !path.exists() {
        return;
    }
    if std::fs::copy(path, dir.join(dated_backup_name(now))).is_err() {
        return;
    }
    LAST.store(now, Ordering::Relaxed);
    if let Ok(entries) = std::fs::read_dir(&dir) {
        let names: Vec<String> = entries
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().to_string())
            .collect();
        for name in backups_to_prune(&names, DATED_BACKUP_KEEP) {
            let _ = std::fs::remove_file(dir.join(name));
        }
    }
}

/// v0.19 anti 29->0: un estado vacío NO pisa en disco uno con
/// cuentas salvo cierre explícito confirmado (close_all pone el
/// flag). Clic accidental en toolbar encimada / layout transitorio
/// vacío ya no destruye el estado guardado de 29.
fn empty_overwrite_blocked(new_total: usize, disk_total: usize, explicit_close: bool) -> bool {
    new_total == 0 && disk_total >= 5 && !explicit_close
}
fn explicit_empty_close() -> &'static std::sync::atomic::AtomicBool {
    use std::sync::OnceLock;
    static FLAG: OnceLock<std::sync::atomic::AtomicBool> = OnceLock::new();
    FLAG.get_or_init(|| std::sync::atomic::AtomicBool::new(false))
}
fn state_total_tabs(state: &AppState) -> usize {
    state.windows.iter().map(|w| w.tabs.len()).sum()
}
fn disk_total_tabs(path: &std::path::Path) -> usize {
    std::fs::read_to_string(path).ok()
        .and_then(|raw| serde_json::from_str::<AppState>(&raw).ok())
        .map(|st| state_total_tabs(&st)).unwrap_or(0)
}

fn save_state(app: &AppHandle, state: &AppState) {
    // Escritura atómica (v0.6.5): si la app crashea a mitad de guardar,
    // state.json no queda corrupto y no entra en loop de crash al abrir.
    // v0.7.7: antes de reemplazar, el state.json bueno anterior queda
    // en state.json.bak; si el principal se corrompe/borra, al abrir
    // se recupera del backup y no se pierden las pestañas.
    // Optimización 2026-12-23: persist() se llama muchísimo (cada
    // acción/sondeo con cambio); si el JSON es idéntico al último
    // guardado no se toca disco, y el .bak se copia sin leer+parsear
    // el estado completo en cada guardado (antes O(tamaño) por save).
    use std::hash::{Hash, Hasher};
    use std::sync::atomic::{AtomicU64, Ordering};
    static LAST_HASH: AtomicU64 = AtomicU64::new(0);
    // Serializa guardados: dos persist() concurrentes compartían el
    // mismo state.json.tmp/.bak y podían renombrar un tmp a medias.
    static SAVE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _save_guard = SAVE_LOCK.lock().unwrap_or_else(|p| p.into_inner());
    if let Some(path) = state_path(app) {
        // v0.19: vacío transitorio/accidental no pisa 29 guardadas.
        if empty_overwrite_blocked(
            state_total_tabs(state),
            if state_total_tabs(state) == 0 { disk_total_tabs(&path) } else { 0 },
            explicit_empty_close().load(std::sync::atomic::Ordering::SeqCst),
        ) {
            hub_log(app, "save_state BLOQUEADO: estado vacio no pisa cuentas guardadas en disco");
            return;
        }
        if let Ok(json) = serde_json::to_string_pretty(state) {
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            json.hash(&mut hasher);
            let hash = hasher.finish();
            if hash != 0 && LAST_HASH.load(Ordering::Relaxed) == hash && path.exists() {
                return;
            }
            let tmp = path.with_extension("json.tmp");
            if std::fs::write(&tmp, &json).is_ok() {
                if path.exists() {
                    rotate_dated_backup(&path);
                    let _ = std::fs::copy(&path, path.with_extension("json.bak"));
                }
                if std::fs::rename(&tmp, &path).is_ok() {
                    LAST_HASH.store(hash, Ordering::Relaxed);
                }
            }
        }
    }
}

/// Limpia un estado restaurado (v0.6.5): duplicados, slots fuera de
/// rango, zoom NaN o presets inválidos tumbaban el relayout al abrir.
fn sanitize_state(mut state: AppState) -> AppState {
    let mut seen_windows = HashSet::new();
    state
        .windows
        .retain(|w| seen_windows.insert(w.label.clone()));
    if !state.windows.iter().any(|w| w.label == "main") {
        state.windows.insert(0, WindowState::new("main", 1));
    }
    let mut max_index = 1u64;
    for win in state.windows.iter_mut() {
        if win.index == 0 {
            win.index = max_index + 1;
        }
        max_index = max_index.max(win.index);
        if !valid_preset(&win.preset) {
            win.preset = "libre".into();
        }
        if win.columns > 20 {
            win.columns = 0;
        }
        if win.rows > 20 {
            win.rows = 0;
        }
        if win.columns > 0 && win.rows > 0 {
            win.preset = "libre".into();
        }
        let mut seen_slots = HashSet::new();
        let mut seen_labels = HashSet::new();
        win.tabs.retain(|t| {
            t.slot >= 1
                && t.slot <= MAX_TABS as u64
                && seen_slots.insert(t.slot)
                && seen_labels.insert(t.label.clone())
                && (t.url.starts_with("http://") || t.url.starts_with("https://"))
        });
        win.tabs.truncate(MAX_TABS);
        for tab in win.tabs.iter_mut() {
            // v0.26 sesión: congela identidad de perfil. Antes
            // profile 0 dependía del index actual de ventana; si
            // ese index cambiaba, el contenedor nacía con otro
            // WKWebsiteDataStore y salía en login sin cuenta.
            if tab.profile_index == 0 || tab.profile_slot == 0 {
                tab.profile_index = win.index;
                tab.profile_slot = tab.slot;
            }
            if !tab.zoom.is_finite() {
                tab.zoom = 1.0;
            }
            tab.zoom = tab.zoom.clamp(MIN_ZOOM, MAX_ZOOM);
            tab.name = tab.name.chars().take(120).collect(); // truncate(120) panica en límite UTF-8
            tab.account = sanitize_account(&tab.account);
            tab.avatar_url = sanitize_avatar_url(&tab.avatar_url);
            tab.tag = tab.tag.chars().take(60).collect();
            if !tab.color.starts_with('#') || tab.color.len() > 9 {
                tab.color.clear();
            }
            // Tabs internas (v0.6.19): ids únicos >=1, url http(s),
            // máximo 10 por contenedor, activa válida, next sin reuso.
            let mut seen_inner = HashSet::new();
            tab.inner_tabs.retain(|t| {
                t.id >= 1
                    && seen_inner.insert(t.id)
                    && (t.url.starts_with("http://") || t.url.starts_with("https://"))
            });
            tab.inner_tabs.truncate(9);
            if tab.inner_active != 0 && !tab.inner_tabs.iter().any(|t| t.id == tab.inner_active) {
                tab.inner_active = 0;
            }
            tab.inner_next = tab
                .inner_next
                .max(tab.inner_tabs.iter().map(|t| t.id + 1).max().unwrap_or(1))
                .max(1);
            // Notas (v0.7.9): ids únicos >=1, texto acotado, tope 200.
            let mut seen_notes = HashSet::new();
            tab.notes
                .retain(|n| n.id >= 1 && seen_notes.insert(n.id) && !n.text.trim().is_empty());
            for n in tab.notes.iter_mut() {
                n.text = n.text.trim().chars().take(2000).collect();
            }
            if tab.notes.len() > 200 {
                let extra = tab.notes.len() - 200;
                tab.notes.drain(..extra);
            }
        }
        normalize_positions(&mut win.tabs);
        win.focused_label = None;
        win.scroll_y = 0.0;
    }
    // Grupos persistentes (v0.6.15, configurables v0.6.22): se
    // respeta EXACTAMENTE lo guardado en state.json. Los 4 de
    // fábrica solo siembran una instalación nueva o un estado viejo
    // sin el campo `groups` (serde default); si Damian renombra o
    // borra uno (incluso todos), al reabrir no reaparece. Solo se
    // limpian ids duplicados/vacíos y nombres/colores inválidos.
    {
        let saved = std::mem::take(&mut state.groups);
        let mut groups: Vec<BotGroup> = Vec::new();
        for mut g in saved {
            g.id =
                g.id.trim()
                    .to_lowercase()
                    .chars()
                    .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
                    .take(40)
                    .collect();
            g.name = g.name.trim().chars().take(40).collect();
            if g.id.is_empty() || g.name.is_empty() || groups.iter().any(|x| x.id == g.id) {
                continue;
            }
            if !g.color.starts_with('#') || g.color.len() > 9 {
                g.color = "#A259FF".into();
            }
            groups.push(g);
        }
        state.groups = groups;
    }
    let valid_groups: HashSet<String> = state.groups.iter().map(|g| g.id.clone()).collect();
    for win in state.windows.iter_mut() {
        if !valid_groups.contains(&win.group_id) {
            win.group_id.clear();
        }
        if !valid_groups.contains(&win.active_group_id) {
            win.active_group_id.clear();
        }
        win.title = win.title.trim().chars().take(60).collect();
        for tab in win.tabs.iter_mut() {
            if !valid_groups.contains(&tab.group_id) {
                tab.group_id.clear();
            }
            if tab.group_id.is_empty() {
                // Solo auto-asignar si ese grupo sigue existiendo:
                // un grupo borrado por Damian no resucita por inferencia.
                let inferred = infer_group_id(tab);
                if valid_groups.contains(inferred) {
                    tab.group_id = inferred.to_string();
                }
            }
        }
    }
    if !state
        .windows
        .iter()
        .any(|w| w.label == state.last_window_label)
    {
        state.last_window_label.clear();
    }
    state.default_url = normalize_url(&state.default_url)
        .map(|u| u.to_string())
        .unwrap_or_else(|_| default_link());
    state.next_group = state.next_group.max(max_index + 1).max(2);
    // Historial/cerradas (v0.7.7): URLs http(s) sin credenciales,
    // topes y textos acotados; ids únicos para restaurar/borrar.
    {
        let mut seen = HashSet::new();
        state
            .history
            .retain(|h| seen.insert(h.url.clone()) && history_url(&h.url).is_some());
        for h in state.history.iter_mut() {
            if let Some(clean) = history_url(&h.url) {
                h.url = clean;
            }
            h.title = h.title.trim().chars().take(120).collect();
            h.source = h.source.trim().chars().take(120).collect();
            h.visits = h.visits.max(1);
        }
        state.history.truncate(MAX_HISTORY);
        state
            .closed_tabs
            .retain(|c| c.tab.url.starts_with("http://") || c.tab.url.starts_with("https://"));
        state.closed_tabs.truncate(MAX_CLOSED_TABS);
        let max_id = state
            .history
            .iter()
            .map(|h| h.id)
            .chain(state.closed_tabs.iter().map(|c| c.id))
            .max()
            .unwrap_or(0);
        state.next_history_id = state.next_history_id.max(max_id + 1).max(1);
    }
    // Perfiles compartidos (v0.6.11): conservar el toggle guardado por
    // servicio, agregar servicios nuevos con su default y soltar
    // ids desconocidos.
    let saved = std::mem::take(&mut state.shared_profiles);
    state.shared_profiles = default_shared_profiles()
        .into_iter()
        .map(|mut def| {
            if let Some(old) = saved.iter().find(|p| p.id == def.id) {
                def.enabled = old.enabled;
            }
            def
        })
        .collect();
    state
}

fn sanitize_account(raw: &str) -> String {
    let value = raw.trim().chars().take(160).collect::<String>();
    if value.contains('@') && !value.chars().any(|c| c.is_whitespace() || c.is_control()) {
        value
    } else {
        String::new()
    }
}

/// Espejo puro del filtro de aprobaciones para tests: botón y
/// contexto deben pasar ambos; pago/login/etc siempre fuera.
fn approval_click_safe(button_label: &str, context: &str) -> bool {
    // v0.20: tarjetas reales Muse = "Needs review" + "Use browser"
    // / "A task needs review" + "Review", además de Approve/Allow.
    // "signed-in browser" NO bloquea (es la tarjeta a aceptar);
    // pago/password/2FA/borrado/transfer/login sensible sí.
    let b = button_label.trim().to_lowercase();
    let kind = match b.as_str() {
        "use browser" | "usar navegador" | "usar el navegador" => "use-browser",
        "review" | "revisar" => "review",
        "approve" | "allow" | "aprobar" | "permitir" | "approve once" | "allow once"
        | "aprobar una vez" | "permitir una vez" => "permission",
        _ => return false,
    };
    let ctx = context.to_lowercase();
    if ctx.trim().len() < 12 { return false; }
    let forbidden = ["pay ", "payment", "pago", "pagar", "checkout", "purchase",
        "comprar", "compra", "credit card", "debit card", "card number",
        "tarjeta de crédito", "tarjeta de credito", "tarjeta de débito",
        "billing", "facturación", "facturacion", "password", "contrase",
        "2fa", "two-factor", "two factor", "verification code",
        "código de verificación", "codigo de verificacion", "one-time code",
        "delete", "borrar", "eliminar", "remove account", "transfer money",
        "enviar dinero", "enter your credentials", "sign in with",
        "log in with", "iniciar sesión con", "inicia sesión con"];
    if forbidden.iter().any(|w| ctx.contains(w)) { return false; }
    match kind {
        "use-browser" => ["needs review", "signed-in browser", "wants to start",
            "necesita revisión", "necesita revision", "usar tu navegador",
            "navegador con sesión", "navegador con sesion"]
            .iter().any(|w| ctx.contains(w)),
        "review" => ["a task needs review", "task needs review", "needs review",
            "una tarea necesita revisión", "necesita revisión"]
            .iter().any(|w| ctx.contains(w)),
        _ => ["permission", "permiso", "approval", "aprobaci", "allow", "permitir",
            "tool", "herramienta", "access", "acceso", "wants to", "quiere",
            "request", "solicitud"].iter().any(|w| ctx.contains(w)),
    }
}

fn sanitize_avatar_url(raw: &str) -> String {
    let value = raw.trim();
    // v0.9.2 avatar manual subido: data:image chico (frontend
    // redimensiona a 256px), solo png/jpeg/webp base64.
    if let Some(rest) = value.strip_prefix("data:image/") {
        let ok = ["png;base64,", "jpeg;base64,", "webp;base64,"]
            .iter().any(|p| rest.starts_with(p));
        if ok && value.len() <= 400_000
            && !value.chars().any(|c| c.is_control() || c.is_whitespace()) {
            return value.to_string();
        }
        return String::new();
    }
    if value.len() > 2048 || value.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return String::new();
    }
    match tauri::Url::parse(value) {
        Ok(url)
            if url.scheme() == "https" && url.username().is_empty() && url.password().is_none() =>
        {
            url.to_string()
        }
        _ => String::new(),
    }
}

fn load_state(app: &AppHandle) -> AppState {
    if let Some(path) = state_path(app) {
        // Principal primero; si falta o está corrupto, el .bak
        // (v0.7.7) y luego los backups rotativos con fecha, del más
        // nuevo al más viejo (2026-12-23).
        let mut candidates = vec![path.clone(), path.with_extension("json.bak")];
        if let Some(dir) = path.parent().map(|d| d.join("backups")) {
            if let Ok(entries) = std::fs::read_dir(&dir) {
                let mut dated: Vec<std::path::PathBuf> = entries
                    .filter_map(|e| e.ok().map(|e| e.path()))
                    .filter(|p| {
                        p.file_name()
                            .map(|n| n.to_string_lossy().starts_with("state-backup-"))
                            .unwrap_or(false)
                    })
                    .collect();
                dated.sort();
                dated.reverse();
                candidates.extend(dated);
            }
        }
        for candidate in candidates {
            if let Ok(text) = std::fs::read_to_string(&candidate) {
                if let Ok(state) = serde_json::from_str::<AppState>(&text) {
                    return sanitize_state(state);
                }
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
    (cols, n.div_ceil(cols))
}

/// Preset custom "custom:ANCHOxALTO" (v0.7.0), editable en la barra.
fn parse_custom_preset(preset: &str) -> Option<(f64, f64)> {
    let rest = preset.strip_prefix("custom:")?;
    let (w, h) = rest.split_once('x')?;
    let w: u32 = w.parse().ok()?;
    let h: u32 = h.parse().ok()?;
    if (160..=3840).contains(&w) && (120..=2160).contains(&h) {
        Some((w as f64, h as f64))
    } else {
        None
    }
}

fn valid_preset(preset: &str) -> bool {
    matches!(preset, "libre" | "16:9" | "9:16" | "1:1") || parse_custom_preset(preset).is_some()
}

fn cell_rects(
    n: usize,
    focused: Option<usize>,
    width: f64,
    area_height: f64,
    preset: &str,
    columns: u8,
) -> Vec<(f64, f64, f64, f64)> {
    cell_rects_grid(n, focused, width, area_height, preset, columns, 0, true)
}
fn cell_rects_grid(
    n: usize,
    focused: Option<usize>,
    width: f64,
    area_height: f64,
    preset: &str,
    columns: u8,
    rows_wanted: u8,
    cards_panel_open: bool,
) -> Vec<(f64, f64, f64, f64)> {
    if n == 0 {
        return Vec::new();
    }
    if let Some(f) = focused.filter(|&f| f < n && n > 1) {
        // v0.23 SIN columna de en medio: enfocado = todo menos el
        // panel Tarjetas (320 colapsable); los demas rect 0 (webview
        // y header ocultos, se eligen en Tarjetas/Lista/sidebar).
        let big_w = (width - cards_panel_w(width, cards_panel_open)).max(0.0);
        return (0..n)
            .map(|i| if i == f { (0.0, 0.0, big_w, area_height) } else { (big_w, 0.0, 0.0, 0.0) })
            .collect();
    }
    // v0.7.0 preset 1920x1080 (16:9): cada contenedor ocupa 4
    // celdas (2x2 de la cuadrícula base), usable. Custom ancho x
    // alto: columnas según el ancho pedido, aspecto exacto.
    let custom = parse_custom_preset(preset);
    let (base_cols, _) = grid_dims(n);
    let wanted_cols = if let Some((cw, _)) = custom {
        ((width / cw).round() as usize).clamp(1, n)
    } else if preset == "16:9" {
        base_cols.div_ceil(2).max(1)
    } else {
        base_cols
    };
    // v0.7.1: nunca celdas más angostas que MIN_CELL_WIDTH (salvo
    // Custom explícito); igual que main.ts.
    // v0.7.9: Columnas 2-6 elegidas por Damian mandan sobre el
    // preset/ancho mínimo: 4 = exactamente 4 a lo ancho.
    let cols_wanted = if (1..=20).contains(&columns) {
        (columns as usize).min(n)
    } else if custom.is_some() {
        wanted_cols
    } else {
        wanted_cols.min(((width / MIN_CELL_WIDTH).floor() as usize).max(1))
    };
    // Grid EXPLÍCITO columnas+filas (selector 3x2, Damian
    // 2026-12-26): manda EXACTO en cualquier ancho, también
    // tableta M4. Antes el tope ≤1180 (2 columnas) pisaba el
    // 3x2 elegido y con 6 bots se veía 2x2 + scroll (3 filas
    // reales, 2 visibles). El zoom (50%) es zoom de página y
    // no entra en esta geometría: nunca debe forzar columnas.
    // El tope tableta de abajo solo protege Columnas guardadas
    // SIN filas (arrastre de escritorio) y el modo Auto.
    let explicit_grid = (1..=20).contains(&columns) && (1..=20).contains(&rows_wanted);
    // Tableta (Damian 2026-12-23 "sigue sin verse bien en
    // tableta"): en ≤1180px mandan 1 columna vertical / 2
    // horizontal AUNQUE haya Columnas explícitas guardadas de
    // escritorio (5 columnas en iPad = contenedores ilegibles
    // encimados). El ajuste guardado no se toca; solo se topa
    // la geometría en este ancho. Igual en main.ts.
    let cols = if explicit_grid {
        cols_wanted
    } else if width <= 1180.0 {
        cols_wanted.min(if width < area_height { 1 } else { 2 }).max(1)
    } else if width <= 1366.0 {
        // iPad Pro horizontal (1194/1366): nunca celdas <320px
        // aunque Columnas guardadas digan 5-6.
        cols_wanted
            .min(((width / MIN_CELL_WIDTH).floor() as usize).max(1))
            .max(1)
    } else {
        cols_wanted
    };
    let rows = n.div_ceil(cols);
    let cell_w = width / cols as f64;
    // v0.7.0 sin espacio muerto: el alto nunca deja hueco abajo
    // (si el preset da celdas bajas, se estiran hasta llenar el
    // área) y la última fila incompleta se reparte todo el ancho.
    // Alto mínimo 160 (scroll por filas si no cabe); igual main.ts.
    let preset_h = if let Some((cw, ch)) = custom {
        cell_w * ch / cw
    } else {
        match preset {
            "16:9" => cell_w * 9.0 / 16.0,
            "9:16" => cell_w * 16.0 / 9.0,
            "1:1" => cell_w,
            _ => area_height / rows as f64,
        }
    };
    // v0.7.9: con Columnas el alto lo da el preset (1080x1920 =
    // contenedor vertical) o llena el área en Libre; scroll por
    // fila completa. = main.ts.
    // v0.8.5: la fila visible llena TODO el alto disponible: un
    // preset vertical (1080x1920) ya no deja el webview corto con
    // hueco abajo; se topa al área y el scroll va por fila.
    // Filas que caben según preset; se estiran a llenar el área
    // exacta (667px en área 866 dejaba 199px de hueco abajo).
    // v0.8.6 filas libres: exactamente N filas visibles llenan el
    // área (Tamaño ya pasó a Libre en set_grid); resto scroll.
    // v0.15 grid legible sin fila cortada: en Auto ninguna celda
    // baja de MIN_CELL_H (28 en Libre antes: 7 filas de 133px y
    // la franja se comia la pagina). Filas visibles ENTERAS que
    // llenan el area exacta; resto scroll por fila completa.
    // Grid explicito (4x2/3x2) manda como antes. Igual main.ts.
    const MIN_CELL_H: f64 = 220.0;
    let visible_rows = if (1..=20).contains(&rows_wanted) {
        (rows_wanted as usize).min(rows)
    } else {
        ((area_height / preset_h.max(MIN_CELL_H)).floor() as usize).clamp(1, rows)
    };
    let cell_h = area_height / visible_rows as f64;
    // v0.7.1 TODOS iguales sin excepción: la última fila incompleta
    // NO se estira; mismo tamaño que las demás y CENTRADA.
    (0..n)
        .map(|i| {
            let row = i / cols;
            let col = i % cols;
            let offset_x = 0.0; // v0.17 grid pegada izquierda, sin huecos laterales
            (
                offset_x + col as f64 * cell_w,
                row as f64 * cell_h,
                cell_w,
                cell_h,
            )
        })
        .collect()
}

fn content_height(
    n: usize,
    focused: Option<usize>,
    width: f64,
    area_height: f64,
    preset: &str,
    columns: u8,
) -> f64 {
    content_height_grid(n, focused, width, area_height, preset, columns, 0)
}
/// v0.9.2 CAUSA scroll/flechas muertos con 6x2 Libre: el alto
/// total se calculaba SIN las filas elegidas (rows=0): en Libre
/// todas las filas cabían "en el área", raw_max=0 y Rust regresaba
/// cualquier scroll a 0. Con rows, 25 bots 6x2 = 5 filas de
/// area/2, max_scroll = 3 filas. Igual que compute_geometry.
fn content_height_grid(
    n: usize,
    focused: Option<usize>,
    width: f64,
    area_height: f64,
    preset: &str,
    columns: u8,
    rows: u8,
) -> f64 {
    cell_rects_grid(n, focused, width, area_height, preset, columns, rows, true)
        .iter()
        .map(|r| r.1 + r.3)
        .fold(0.0, f64::max)
}


/// v0.9.11 cola global de acciones pesadas de webviews.
/// Crash uso rápido: bulk, zoom-all y spawn corrían en paralelo y
/// saturaban hilo principal/memoria con 25 contenedores. Ahora UNA
/// acción pesada a la vez en toda la app; ráfagas con la misma clave
/// se coalescen (la pendiente se reemplaza por la última).
type HeavyJob = Box<dyn FnOnce() + Send + 'static>;
fn heavy_queue() -> &'static (Mutex<std::collections::VecDeque<(String, HeavyJob)>>, std::sync::Condvar) {
    use std::sync::OnceLock;
    static Q: OnceLock<(Mutex<std::collections::VecDeque<(String, HeavyJob)>>, std::sync::Condvar)> = OnceLock::new();
    Q.get_or_init(|| (Mutex::new(std::collections::VecDeque::new()), std::sync::Condvar::new()))
}
fn enqueue_heavy(key: &str, job: impl FnOnce() + Send + 'static) {
    use std::sync::atomic::{AtomicBool, Ordering};
    static WORKER: AtomicBool = AtomicBool::new(false);
    {
        let (lock, cv) = heavy_queue();
        if let Ok(mut q) = lock.lock() {
            q.retain(|(k, _)| k != key);
            // Tope cola: uso frenético no acumula trabajo infinito.
            // v0.20 NUNCA tirar un spawn/backfill encolado: su hilo
            // espera done_rx y tirarlo = 20 s de stall por contenedor
            // (carga 29 se veía detenida en 6). Solo se descartan
            // trabajos reemplazables (relayout/status/etc).
            while q.len() >= 12 {
                match q.iter().position(|(k, _)| !k.starts_with("spawn:") && !k.starts_with("spawn-backfill:")) {
                    Some(pos) => { q.remove(pos); }
                    None => break,
                }
            }
            q.push_back((key.to_string(), Box::new(job)));
            cv.notify_one();
        }
    }
    if WORKER.compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst).is_ok() {
        std::thread::spawn(move || loop {
            let item = {
                let (lock, cv) = heavy_queue();
                let mut q = match lock.lock() { Ok(g) => g, Err(_) => return };
                loop {
                    if let Some(it) = q.pop_front() { break it; }
                    q = match cv.wait(q) { Ok(g) => g, Err(_) => return };
                }
            };
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(item.1));
            std::thread::sleep(std::time::Duration::from_millis(250)); // pausa entre operaciones pesadas
        });
    }
}
/// COMPUERTA GLOBAL ÚNICA (2026-12-26, crash real Damian 28
/// contenedores: broadcast + accept + resize + muchas cosas a la
/// vez). UNA operación pesada de webviews en toda la app:
/// broadcast por contenedor, bulk/accept, spawn, status, relayout
/// show/hide/bounds. Quien corre en main (relayout) usa try: si la
/// compuerta está ocupada se difiere, nunca bloquea main esperando
/// a un hilo que a su vez espera main (deadlock).
fn heavy_gate() -> &'static Mutex<()> {
    use std::sync::OnceLock;
    static GATE: OnceLock<Mutex<()>> = OnceLock::new();
    GATE.get_or_init(|| Mutex::new(()))
}
/// Log crash: última operación pesada + contenedor + timestamp en
/// app_data/last-op.txt, escrito ANTES de ejecutar. Si la app muere,
/// ese archivo dice exactamente qué estaba haciendo.
fn log_last_op(app: &AppHandle, op: &str, label: &str) {
    if let Ok(dir) = app.path().app_data_dir() {
        let ts = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
        let _ = std::fs::write(dir.join("last-op.txt"), format!("{ts} op={op} contenedor={label}\n"));
    }
}
fn acquire_heavy(app: &AppHandle, op: &str, label: &str) -> std::sync::MutexGuard<'static, ()> {
    let guard = heavy_gate().lock().unwrap_or_else(|p| p.into_inner());
    log_last_op(app, op, label);
    guard
}
fn coalesce_key(prefix: &str, parts: &[String]) -> String {
    // Clave estable sin guardar URLs/contenido en logs.
    let mut h: u64 = 1469598103934665603;
    for part in parts { for b in part.bytes() { h ^= b as u64; h = h.wrapping_mul(1099511628211); } }
    format!("{prefix}:{h:x}")
}

/// Relayout diferido y coalescido (fix crashes macOS de Cursor, PR #2):
/// aplicar bounds de webviews hijos sincrónicamente dentro del callback
/// de resize/rueda tumba AppKit. Se espera al siguiente turno del hilo
/// principal y se juntan ráfagas por ventana.
fn schedule_relayout(app: &AppHandle, window_label: &str) {
    use std::sync::OnceLock;
    // v0.9.11 rate-limit 40ms por ventana: scroll/resize/clics
    // frenéticos no encadenan relayouts O(n) en hilo principal.
    static LAST: OnceLock<Mutex<HashMap<String, std::time::Instant>>> = OnceLock::new();
    static DEFERRED: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    {
        let last = LAST.get_or_init(|| Mutex::new(HashMap::new()));
        let now = std::time::Instant::now();
        let too_soon = last.lock().ok().map(|mut g| {
            let prev = g.get(window_label).copied();
            if prev.map(|t| now.duration_since(t).as_millis() < 40).unwrap_or(false) { true }
            else { g.insert(window_label.to_string(), now); false }
        }).unwrap_or(false);
        if too_soon {
            let deferred = DEFERRED.get_or_init(|| Mutex::new(HashSet::new()));
            let first = deferred.lock().map(|mut g| g.insert(window_label.to_string())).unwrap_or(false);
            if first {
                let handle = app.clone(); let label = window_label.to_string();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(45));
                    if let Ok(mut g) = deferred.lock() { g.remove(&label); }
                    schedule_relayout(&handle, &label);
                });
            }
            return;
        }
    }
    // v0.6.10: sin sleeps. Antes dormía 16+16ms por ciclo (~30fps con
    // lag): los headers HTML se movían al instante y las webviews
    // llegaban tarde = scroll a brincos/desalineado. Ahora corre en el
    // siguiente turno del hilo principal y coalesce ráfagas; si llega
    // otro scroll mientras corre, se repite una vez con el último valor.
    static PENDING: OnceLock<Mutex<HashMap<String, bool>>> = OnceLock::new();
    let pending = PENDING.get_or_init(|| Mutex::new(HashMap::new()));
    {
        let Ok(mut guard) = pending.lock() else {
            return;
        };
        if let Some(dirty) = guard.get_mut(window_label) {
            *dirty = true;
            return;
        }
        guard.insert(window_label.to_string(), false);
    }
    let handle = app.clone();
    let label = window_label.to_string();
    let _ = app.run_on_main_thread(move || {
        // v0.8.3 anti-crash/fluidez: tope de iteraciones. Si resize/
        // scroll marcan dirty sin parar, el loop infinito en el hilo
        // principal congela AppKit (crash percibido). Tras 3 pasadas
        // se suelta; el siguiente evento/sondeo reprograma.
        for _ in 0..3 {
            // v0.8.7 recuperación: un panic en relayout no tumba la
            // app ni deja PENDING trabado; se loguea y se sigue.
            if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| relayout(&handle, &label))).is_err() {
                hub_log(&handle, &format!("relayout panic recuperado ventana={label}"));
            }
            let Ok(mut guard) = pending.lock() else {
                return;
            };
            match guard.get(&label) {
                Some(true) => {
                    guard.insert(label.clone(), false);
                }
                _ => {
                    guard.remove(&label);
                    return;
                }
            }
        }
        if let Ok(mut guard) = pending.lock() {
            guard.remove(&label);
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

/// v0.9.10 splash de arranque + anti-crash al mover/redimensionar.
/// Damian reportó crash moviendo la app mientras los contenedores
/// abrían: cada spawn hacía relayout síncrono y cada Resized
/// invalidaba TODA la caché y reposicionaba todos los webviews en el
/// hilo principal, compitiendo con la creación de webviews.
/// Ahora, en tandas grandes (>=6 contenedores, no paneles/solo):
/// - compuerta por ventana: relayout no muestra webviews hijos
///   mientras el splash está activo (nacen ocultos y cargan detrás);
/// - progreso real done/total por evento "boot-progress" + comando
///   get_boot_progress de respaldo;
/// - al terminar: UN relayout final y el frontend desvanece el splash;
/// - failsafe 90 s: si algo se traba, la compuerta se abre sola y se
///   loguea (nunca dejar a Damian mirando un splash eterno).
const BOOT_SPLASH_MIN_TABS: usize = 6;
/// Failsafe del splash (2026-12-26, arranque conservador): ya NO es
/// fijo 90 s. Abrir 28 contenedores uno por uno esperando carga +
/// pausa larga tarda minutos a propósito; un failsafe corto
/// revelaba los webviews a mitad de apertura (justo lo que crashea).
/// Tope por contenedor: espera de carga 10 s + pausa 4 s + margen
/// de hilo principal/cola; si ni así avanza, la compuerta se abre.
fn boot_failsafe_secs(total: usize) -> u64 {
    60 + (total as u64).saturating_mul(20)
}

#[derive(Clone, Serialize)]
struct BootProgress {
    window_label: String,
    done: usize,
    total: usize,
    active: bool,
}

struct BootGate {
    done: usize,
    total: usize,
    active: bool,
    generation: u64,
    hidden_applied: bool,
}

fn boot_gates() -> &'static Mutex<HashMap<String, BootGate>> {
    use std::sync::OnceLock;
    static GATES: OnceLock<Mutex<HashMap<String, BootGate>>> = OnceLock::new();
    GATES.get_or_init(|| Mutex::new(HashMap::new()))
}

fn boot_progress_of(window_label: &str) -> BootProgress {
    let (done, total, active) = boot_gates()
        .lock()
        .ok()
        .and_then(|g| g.get(window_label).map(|b| (b.done, b.total, b.active)))
        .unwrap_or((0, 0, false));
    BootProgress { window_label: window_label.to_string(), done, total, active }
}

fn emit_boot_progress(app: &AppHandle, window_label: &str) {
    let payload = boot_progress_of(window_label);
    let _ = app.emit_to(window_label, "boot-progress", payload);
}

/// (activa, ya se ocultaron los webviews existentes una vez)
fn boot_gate_state(window_label: &str) -> (bool, bool) {
    boot_gates()
        .lock()
        .ok()
        .and_then(|g| g.get(window_label).map(|b| (b.active, b.hidden_applied)))
        .unwrap_or((false, false))
}

fn boot_finish(app: &AppHandle, window_label: &str, reason: &str) -> bool {
    let (done, total) = {
        let Ok(mut gates) = boot_gates().lock() else { return false };
        match gates.get_mut(window_label) {
            Some(gate) if gate.active => {
                gate.active = false;
                (gate.done, gate.total)
            }
            _ => return false,
        }
    };
    hub_log(app, &format!("splash fin ventana={window_label} {done}/{total} motivo={reason}"));
    emit_boot_progress(app, window_label);
    // Un solo relayout final: revela los contenedores ya en su celda.
    schedule_relayout(app, window_label);
    true
}

fn boot_splash_wanted(window_label: &str, total: usize) -> bool {
    total >= BOOT_SPLASH_MIN_TABS
        && !window_label.starts_with("panel-")
        && !window_label.starts_with("solo-")
        && !window_label.starts_with("popup-")
}

fn boot_begin(app: &AppHandle, window_label: &str, total: usize) {
    if !boot_splash_wanted(window_label, total) {
        return;
    }
    let generation = {
        let Ok(mut gates) = boot_gates().lock() else { return };
        match gates.get_mut(window_label) {
            // Segunda tanda grande con el splash ya activo: se suma al
            // total; la compuerta se abre cuando done alcance el total.
            Some(gate) if gate.active => {
                gate.total += total;
                // Ojo: emitir FUERA del lock (emit vuelve a leer la
                // compuerta; Mutex no es reentrante = deadlock).
                drop(gates);
                emit_boot_progress(app, window_label);
                return;
            }
            Some(gate) => {
                gate.done = 0;
                gate.total = total;
                gate.active = true;
                gate.hidden_applied = false;
                gate.generation += 1;
                gate.generation
            }
            None => {
                gates.insert(window_label.to_string(), BootGate {
                    done: 0, total, active: true, generation: 1, hidden_applied: false,
                });
                1
            }
        }
    };
    hub_log(app, &format!("splash inicio ventana={window_label} total={total}"));
    emit_boot_progress(app, window_label);
    // Failsafe: solo aplica a ESTA generación de splash.
    let handle = app.clone();
    let label = window_label.to_string();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(boot_failsafe_secs(total)));
        let still = boot_gates().lock().ok()
            .and_then(|g| g.get(&label).map(|b| b.active && b.generation == generation))
            .unwrap_or(false);
        if still {
            boot_finish(&handle, &label, "failsafe");
        }
    });
}

fn boot_tick(app: &AppHandle, window_label: &str) {
    let finished = {
        let Ok(mut gates) = boot_gates().lock() else { return };
        match gates.get_mut(window_label) {
            Some(gate) if gate.active => {
                gate.done = (gate.done + 1).min(gate.total);
                gate.done >= gate.total
            }
            _ => return,
        }
    };
    if finished {
        boot_finish(app, window_label, "completo");
    } else {
        emit_boot_progress(app, window_label);
    }
}

#[tauri::command]
async fn get_boot_progress(window_label: String) -> BootProgress {
    boot_progress_of(&window_label)
}

#[tauri::command]
async fn dismiss_boot_splash(app: AppHandle, window_label: String) -> BootProgress {
    // Botón "Entrar ahora": revela lo que ya abrió; el resto sigue
    // abriendo detrás ya sin compuerta.
    boot_finish(&app, &window_label, "entrar-ahora");
    boot_progress_of(&window_label)
}

/// v0.9.10 anti-crash resize/move: último evento de resize/movimiento
/// por ventana. La cola de spawn se pausa si hubo movimiento reciente
/// y el relayout de resize se debounce hasta que se asienta.
fn last_window_motion() -> &'static Mutex<HashMap<String, std::time::Instant>> {
    use std::sync::OnceLock;
    static LAST: OnceLock<Mutex<HashMap<String, std::time::Instant>>> = OnceLock::new();
    LAST.get_or_init(|| Mutex::new(HashMap::new()))
}

fn note_window_motion(window_label: &str) {
    if let Ok(mut last) = last_window_motion().lock() {
        last.insert(window_label.to_string(), std::time::Instant::now());
    }
}

fn window_motion_recent(window_label: &str, within_ms: u64) -> bool {
    last_window_motion().lock().ok()
        .and_then(|last| last.get(window_label).map(|t| t.elapsed().as_millis() < within_ms as u128))
        .unwrap_or(false)
}

/// Relayout de resize con debounce (~350 ms sin eventos): durante un
/// arrastre de borde/monitor llegan decenas de Resized por segundo;
/// antes cada uno invalidaba toda la caché y reposicionaba todos los
/// webviews. Ahora un solo hilo por ventana espera a que se asiente
/// y hace UN relayout con el tamaño final.
fn schedule_relayout_after_resize(app: &AppHandle, window_label: &str) {
    use std::sync::OnceLock;
    static SCHEDULED: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    note_window_motion(window_label);
    // DEBOUNCE FUERTE (2026-12-26): nada de relayout en vivo durante
    // el arrastre; UN solo relayout final tras 450 ms sin eventos.
    // Antes ~11 fps reposicionando 28 webviews = crash resize abrupto.
    let scheduled = SCHEDULED.get_or_init(|| Mutex::new(HashSet::new()));
    {
        let Ok(mut guard) = scheduled.lock() else { return };
        if !guard.insert(window_label.to_string()) {
            return;
        }
    }
    let handle = app.clone();
    let label = window_label.to_string();
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(std::time::Duration::from_millis(150));
            if !window_motion_recent(&label, 450) {
                break;
            }
        }
        if let Ok(mut guard) = scheduled.lock() {
            guard.remove(&label);
        }
        schedule_relayout(&handle, &label);
    });
}

/// Geometría completa de una ventana (v0.8.1): ÚNICA fuente de
/// verdad. La usan relayout (webviews nativos) y get_layout
/// (headers HTML en el frontend), así que header y webview de cada
/// contenedor salen del MISMO rect, con el mismo scroll encajado,
/// el mismo alto de toolkit y el mismo ancho útil. Antes cada lado
/// calculaba por su cuenta y el desfase tapaba la fila 2 del header
/// en casi todos los contenedores (solo el último se veía bien).
fn compute_geometry(win: &WindowState, width: f64, height: f64) -> Option<GridGeometry> {
    let bar_h = control_bar_height_win(win);
    if !width.is_finite() || !height.is_finite() || width < 50.0 || height < bar_h + 50.0 {
        return None;
    }
    let area_height = (height - bar_h).max(0.0);
    let sidebar_w = if win.sidebar_w.is_finite() { win.sidebar_w.clamp(0.0, SIDEBAR_OPEN_W) } else { SIDEBAR_OPEN_W };
    let grid_x = sidebar_w;
    let grid_width = (width - sidebar_w - SCROLLBAR_WIDTH).max(0.0);
    let visible = visible_tabs(win);
    let focused = win
        .focused_label
        .as_ref()
        .and_then(|label| visible.iter().position(|t| &t.label == label));
    let rects = cell_rects_grid(
        visible.len(),
        focused,
        grid_width,
        area_height,
        &win.preset,
        win.columns,
        win.rows,
        win.cards_panel_open,
    );
    // Scroll DISCRETO por fila completa (v0.7.5), encajado aquí una
    // sola vez para headers y webviews.
    let row_h = rects.first().map(|r| r.3).unwrap_or(0.0);
    let raw_max = (cell_rects_grid(
        visible.len(),
        focused,
        grid_width,
        area_height,
        &win.preset,
        win.columns,
        win.rows,
        win.cards_panel_open,
    )
    .iter()
    .map(|r| r.1 + r.3)
    .fold(0.0, f64::max)
        - area_height)
        .max(0.0);
    let max_scroll = if row_h > 0.0 {
        (raw_max / row_h).ceil() * row_h
    } else {
        raw_max
    };
    let scroll = if focused.is_some() || row_h <= 0.0 {
        0.0
    } else {
        ((win.scroll_y.clamp(0.0, max_scroll) / row_h).round() * row_h).min(max_scroll)
    };
    // Búsqueda temporal: coincidencias al frente sin tocar position.
    let ordered: Vec<&TabInfo> = if focused.is_some() || win.search_preview_labels.is_empty() {
        visible.clone()
    } else {
        let mut out: Vec<&TabInfo> = win
            .search_preview_labels
            .iter()
            .filter_map(|label| visible.iter().find(|t| &t.label == label).copied())
            .collect();
        out.extend(
            visible
                .iter()
                .filter(|t| !win.search_preview_labels.contains(&t.label))
                .copied(),
        );
        out
    };
    let cells = ordered
        .into_iter()
        .zip(rects)
        .map(|(tab, (x, y, w, h))| {
            let focused_side =
                focused.is_some() && win.focused_label.as_deref() != Some(tab.label.as_str());
            CellGeometry {
                label: tab.label.clone(),
                x,
                y,
                w,
                h,
                header_h: if focused_side {
                    (h - GAP).max(30.0)
                } else {
                    HEADER_HEIGHT
                },
                focused_side,
            }
        })
        .collect();
    Some(GridGeometry {
        grid_x,
        sidebar_w,
        grid_width,
        area_height,
        bar_h,
        scroll_y: scroll,
        max_scroll: if focused.is_some() { 0.0 } else { max_scroll },
        cells,
    })
}

/// Rect EXACTO del webview nativo de una celda (v0.8.1, función
/// pura testeada): mismo x/ancho que su header HTML (inset GAP/2),
/// borde superior JUSTO debajo del header completo de 2 filas,
/// nunca tapa el header, ni la scrollbar derecha, ni se sale por
/// abajo. None = celda fuera del área visible (ocultar).
/// Coordenadas de ventana: y incluye el toolkit (bar_h).
fn webview_rect(
    cell: &CellGeometry,
    geom: &GridGeometry,
    window_height: f64,
) -> Option<(f64, f64, f64, f64)> {
    webview_rect_overlay(cell, geom, window_height, 0.0)
}

/// v0.8.4: con el dropdown Tabs abierto, el webview de ESE
/// contenedor baja `extra_top` px (alto del menú) en vez de
/// ocultarse: la página sigue visible debajo del menú y no queda
/// el contenedor en blanco oscuro. extra_top=0 = rect normal.
fn webview_rect_overlay(
    cell: &CellGeometry,
    geom: &GridGeometry,
    window_height: f64,
    extra_top: f64,
) -> Option<(f64, f64, f64, f64)> {
    let cell_top = cell.y - geom.scroll_y;
    let cell_bottom = cell_top + cell.h;
    if cell_bottom <= 0.0 || cell_top >= geom.area_height {
        return None;
    }
    // ORDEN DAMIAN 2026-12-26: pagina del navegador ARRIBA, abajo
    // el espacio muerto con el toolbar FIJO ahi (header 2 filas +
    // footer, franja reservada de la celda), abajo el siguiente
    // contenedor/fila. Nada de toolbar ni tooltip encima del chat:
    // el webview ocupa solo la parte alta de su celda y termina
    // ENCIMA de la franja; la franja nunca se encima ni parpadea
    // porque su alto es constante (no depende de hover).
    // Pila lateral de enfoque: sin cambio (tarjetas, header llena
    // la celda y el webview queda fuera).
    let footer_h = if cell.focused_side || cell.h < CELL_FOOTER_MIN_CELL_H {
        0.0
    } else {
        CELL_FOOTER_HEIGHT
    };
    let (y, bottom) = if cell.focused_side {
        let header_top = if cell_top < 0.0 { 0.0 } else { cell_top + GAP / 2.0 };
        let y = (geom.bar_h + header_top + cell.header_h - GAP / 2.0 + 2.0)
            .max(geom.bar_h + cell.header_h - GAP / 2.0 + 2.0);
        (y, (geom.bar_h + cell_bottom - GAP / 2.0).min(window_height))
    } else {
        // Pagina pegada arriba de la celda; franja muerta de
        // toolbar (HEADER_HEIGHT + footer) reservada ABAJO, antes
        // de la siguiente fila. extra_top (menu Tabs, hoy panel
        // nativo) reserva desde abajo: nunca empuja la pagina
        // dentro de la franja.
        // v0.27 toolbar del contenedor ARRIBA en franja propia:
        // la página empieza debajo, herramientas visibles y la
        // ventana cabe exacta en su celda (antes franja abajo
        // tapaba/recortaba el top del contenedor).
        let strip_h = HEADER_HEIGHT + footer_h;
        let y = geom.bar_h + cell_top.max(0.0) + GAP / 2.0 + strip_h;
        let bottom = (geom.bar_h + cell_bottom - GAP / 2.0
            - extra_top.max(0.0))
        .min(window_height);
        (y, bottom)
    };
    let x = (geom.grid_x + cell.x + GAP / 2.0).max(geom.grid_x);
    let right = (geom.grid_x + cell.x + cell.w - GAP / 2.0).min(geom.grid_x + geom.grid_width);
    let w = right - x;
    let h = bottom - y;
    if ![x, y, w, h].iter().all(|v| v.is_finite()) || w < 8.0 || h < 8.0 {
        return None;
    }
    Some((x, y, w, h))
}

/// v0.8.6: nivel de ventana NORMAL siempre. Damian no podía tomar
/// captura desde su Mac (Cmd+Shift+4/5): el capturador salía atrás
/// de los contenedores. Sin botón de captura: se fuerza ventana
/// normal (no always-on-top, no visible en todos los Spaces) y sin
/// protección de contenido, para que macOS capture normal sin
/// ocultar nada. Una vez por ventana.
/// Recorta un rect de webview para NO tapar un overlay HTML
/// (tooltip/help card): si intersectan, se queda con el segmento
/// libre más grande (arriba/abajo/izquierda/derecha del overlay).
/// None si no queda segmento usable (webview se oculta mientras
/// el overlay está abierto). Función pura testeada.
fn avoid_overlay(
    rect: (f64, f64, f64, f64),
    overlay: Option<(f64, f64, f64, f64)>,
) -> Option<(f64, f64, f64, f64)> {
    let (x, y, w, h) = rect;
    let Some((ox, oy, ow, oh)) = overlay else {
        return Some(rect);
    };
    if ![ox, oy, ow, oh].iter().all(|v| v.is_finite()) || ow <= 0.0 || oh <= 0.0 {
        return Some(rect);
    }
    let (r, b, orr, ob) = (x + w, y + h, ox + ow, oy + oh);
    if orr <= x || ox >= r || ob <= y || oy >= b {
        return Some(rect);
    }
    // v0.18 clip contenedor: recortar SIN mover el origen.
    // Antes se elegia el segmento libre mas grande y el webview
    // saltaba abajo/derecha (flotando/desalineado) al abrir un
    // modal/drawer/tooltip. Ahora manda el segmento anclado en
    // (x,y): arriba o izquierda, el mayor de esos; solo si
    // ninguno sirve se usa abajo/derecha. El rect resultante
    // siempre queda dentro del rect de su celda.
    let anchored = [(x, y, w, oy - y), (x, y, ox - x, h)];
    let shifted = [(x, ob, w, b - ob), (orr, y, r - orr, h)];
    let pick = |cands: [(f64, f64, f64, f64); 2]| {
        cands.into_iter().filter(|c| c.2 >= 8.0 && c.3 >= 8.0)
            .max_by(|a, b| (a.2 * a.3).partial_cmp(&(b.2 * b.3)).unwrap_or(std::cmp::Ordering::Equal))
    };
    pick(anchored).or_else(|| pick(shifted))
}

/// v0.18 clip duro a celda: interseccion final del rect del
/// webview con el interior exacto de SU celda (inset GAP/2,
/// franja toolbar abajo reservada) y con la ventana. Ningun
/// overlay/menu/resize puede sacar un webview de su contenedor
/// ni encimarlo sobre el vecino, la sidebar o la toolbar.
/// Funcion pura testeada (simulate-v018-clip.mjs espejo).
fn clip_to_cell(
    rect: (f64, f64, f64, f64),
    cell: &CellGeometry,
    geom: &GridGeometry,
    window_width: f64,
    window_height: f64,
) -> Option<(f64, f64, f64, f64)> {
    let cell_top = cell.y - geom.scroll_y;
    // v0.20 misma franja que webview_rect (header+footer): el clip
    // duro nunca deja el webview meterse en la franja del vecino.
    let footer_h = if cell.focused_side || cell.h < CELL_FOOTER_MIN_CELL_H { 0.0 } else { CELL_FOOTER_HEIGHT };
    let strip_h = if cell.focused_side { 0.0 } else { HEADER_HEIGHT + footer_h };
    let cx = geom.grid_x + cell.x + GAP / 2.0;
    let cy = geom.bar_h + cell_top.max(0.0) + GAP / 2.0 + strip_h;
    let cr = geom.grid_x + cell.x + cell.w - GAP / 2.0;
    let cb = geom.bar_h + cell_top + cell.h - GAP / 2.0;
    let x = rect.0.max(cx).max(geom.grid_x);
    let y = rect.1.max(cy).max(geom.bar_h);
    let r = (rect.0 + rect.2).min(cr).min(window_width - SCROLLBAR_WIDTH);
    let b = (rect.1 + rect.3).min(cb).min(window_height);
    let (w, h) = (r - x, b - y);
    if ![x, y, w, h].iter().all(|v| v.is_finite()) || w < 8.0 || h < 8.0 {
        return None;
    }
    Some((x, y, w, h))
}

fn normalize_window_level(window: &tauri::Window) {
    use std::collections::HashSet;
    use std::sync::OnceLock;
    static DONE: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    let done = DONE.get_or_init(|| Mutex::new(HashSet::new()));
    if let Ok(mut set) = done.lock() {
        if !set.insert(window.label().to_string()) {
            return;
        }
    }
    let _ = window.set_always_on_top(false);
    let _ = window.set_visible_on_all_workspaces(false);
    let _ = window.set_content_protected(false);
}

/// v0.8.8 relayout atómico al cambiar dimensión: si cambia la
/// firma (columnas/filas/preset/enfoque/grupo/tamaño ventana), se
/// ocultan TODOS los webviews, se mueven a su rect final y se
/// muestran de una vez. Sin estados intermedios: headers de la
/// fila 2 asomando a mitad ni containers desalineados (captura
/// 6x2 Libre). Scroll solo NO es atómico (sin parpadeo).
fn relayout_atomic_needed(window_label: &str, sig: &str) -> bool {
    use std::sync::OnceLock;
    static SIGS: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
    let sigs = SIGS.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(mut map) = sigs.lock() {
        if map.get(window_label).map(|v| v.as_str()) == Some(sig) { return false; }
        map.insert(window_label.to_string(), sig.to_string());
        return true;
    }
    false
}

fn relayout(app: &AppHandle, window_label: &str) {
    let _t0 = std::time::Instant::now();
    // v0.9.10 compuerta splash: mientras abre una tanda grande, los
    // webviews hijos no se muestran encima del splash. Los nuevos
    // nacen ocultos; los que ya existían se ocultan UNA vez y los
    // relayouts siguientes salen de inmediato (sin trabajo O(n) por
    // spawn/resize/sondeo durante el arranque).
    let (boot_active, boot_hidden) = boot_gate_state(window_label);
    if boot_active && boot_hidden {
        return;
    }
    // Compuerta global: si broadcast/bulk/spawn está operando
    // webviews, relayout se difiere 350 ms (try, nunca bloquear main).
    let _gate = match heavy_gate().try_lock() {
        Ok(g) => g,
        Err(_) => {
            let handle = app.clone();
            let label = window_label.to_string();
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(350));
                schedule_relayout(&handle, &label);
            });
            return;
        }
    };
    log_last_op(app, "relayout", window_label);
    // Un solo lock de la cache de layout para todo el relayout
    // (antes: lock/unlock por tab interna, decenas por pasada).
    let mut cache_guard = layout_cache()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let Some(window) = app.get_window(window_label) else {
        return;
    };
    normalize_window_level(&window);
    let win: WindowState = {
        let state = app.state::<Mutex<AppState>>();
        let Ok(guard) = state.lock() else { return };
        match guard.windows.iter().find(|w| w.label == window_label) {
            Some(w) => {
                // Clone ligero: relayout corre en cada scroll/resize
                // y no usa notas ni avatar (data-uri de hasta 400 KB
                // por contenedor); clonarlos era el costo oculto.
                let mut light = w.clone();
                for tab in light.tabs.iter_mut() {
                    tab.notes.clear();
                    tab.avatar_url.clear();
                }
                light
            }
            None => return,
        }
    };
    if boot_active {
        for tab in &win.tabs {
            for (_, inner_label, _) in tab.all_inners() {
                let already_hidden = cache_guard.get(&inner_label) == Some(&(0, 0, 0, 0, false));
                if !already_hidden {
                    if let Some(wv) = app.get_webview(&inner_label) {
                        let _ = wv.hide();
                    }
                    { let cache = &mut *cache_guard;
                        cache.insert(inner_label, (0, 0, 0, 0, false));
                    }
                }
            }
        }
        if let Ok(mut gates) = boot_gates().lock() {
            if let Some(gate) = gates.get_mut(window_label) {
                if gate.active {
                    gate.hidden_applied = true;
                }
            }
        }
        return;
    }
    if win.tabs.is_empty() {
        return;
    }
    // Cuadrícula filtrada por grupo: fuera del grupo se oculta
    // (todas sus tabs internas); al volver a Todos reaparece.
    let visible = visible_tabs(&win);
    if visible.len() != win.tabs.len() {
        // v0.9.10: set de visibles (antes búsqueda lineal por tab: O(n²)).
        let visible_labels: HashSet<&str> = visible.iter().map(|v| v.label.as_str()).collect();
        for tab in win
            .tabs
            .iter()
            .filter(|t| !visible_labels.contains(t.label.as_str()))
        {
            for (_, inner_label, _) in tab.all_inners() {
                // v0.8.7: no mandar hide() a AppKit si la caché ya
                // dice oculto (churn en cada relayout/scroll).
                let already_hidden = cache_guard.get(&inner_label) == Some(&(0, 0, 0, 0, false));
                if !already_hidden {
                    if let Some(wv) = app.get_webview(&inner_label) {
                        let _ = wv.hide();
                    }
                    { let cache = &mut *cache_guard;
                        cache.insert(inner_label, (0, 0, 0, 0, false));
                    }
                }
            }
        }
    }
    if visible.is_empty() {
        return;
    }
    let (Ok(inner), Ok(scale)) = (window.inner_size(), window.scale_factor()) else {
        return;
    };
    let width = inner.width as f64 / scale;
    let height = inner.height as f64 / scale;
    let Some(geom) = compute_geometry(&win, width, height) else {
        return;
    };
    // v0.10.0: la firma atómica YA NO incluye ancho/alto. Antes cada
    // resize ocultaba TODOS los webviews y los volvía a mostrar
    // (parpadeo, huecos negros y churn AppKit = crash en movimientos
    // bruscos). Ocultar/mostrar solo cuando cambia la estructura
    // (preset/columnas/filas/enfoque/tarjetas/grupo); en resize solo
    // se mueven bounds de los que cambiaron (caché por rect).
    let sig = format!("{}|{}|{}|{:?}|{}|{:?}", win.columns, win.rows, win.preset, win.focused_label, win.cards_mode, win.active_group_id);
    let atomic = relayout_atomic_needed(window_label, &sig);
    // v0.9.3 índice label->tab: antes búsqueda lineal por celda
    // (25-50 x 25-50 comparaciones en cada scroll).
    let tab_by_label: HashMap<&str, &TabInfo> = win.tabs.iter().map(|t| (t.label.as_str(), t)).collect();
    let mut to_show: Vec<String> = Vec::new();
    if atomic {
        for cell in &geom.cells {
            if let Some(tab) = tab_by_label.get(cell.label.as_str()) {
                if let Some(wv) = app.get_webview(&tab.active_label()) { let _ = wv.hide(); }
            }
        }
        // v0.9.10: invalidar solo los webviews de ESTA ventana (antes
        // se borraba la caché de todas las ventanas en cada cambio
        // atómico, forzando reposicionar también las demás).
        { let cache = &mut *cache_guard;
            for tab in &win.tabs {
                for (_, inner_label, _) in tab.all_inners() {
                    cache.remove(&inner_label);
                }
            }
        }
    }
    for cell in &geom.cells {
        let Some(tab) = tab_by_label.get(cell.label.as_str()).copied() else {
            continue;
        };
        // Tabs internas: solo la activa se posiciona/muestra.
        let active = tab.active_label();
        for (_, inner_label, _) in tab.all_inners() {
            if inner_label != active {
                // v0.8.7: no mandar hide() a AppKit si la caché ya
                // dice oculto (churn en cada relayout/scroll).
                let already_hidden = cache_guard.get(&inner_label) == Some(&(0, 0, 0, 0, false));
                if !already_hidden {
                    if let Some(wv) = app.get_webview(&inner_label) {
                        let _ = wv.hide();
                    }
                    { let cache = &mut *cache_guard;
                        cache.insert(inner_label, (0, 0, 0, 0, false));
                    }
                }
            }
        }
        let Some(webview) = app.get_webview(&active) else {
            continue;
        };
        let extra_top = match &win.menu_overlay {
            Some((label, extra)) if *label == cell.label => *extra,
            _ => 0.0,
        };
        // v0.9.0: vista tarjetas y pila lateral del enfoque NO
        // muestran webviews (26 apiladas vacías a la derecha);
        // el frontend pinta tarjetas con avatar/nombre/grupo.
        if win.cards_mode || cell.focused_side {
            // v0.9.3: no hide() repetido a AppKit si ya está oculto.
            let already = cache_guard.get(&active) == Some(&(0,0,0,0,false));
            if !already {
                let _ = webview.hide();
                cache_guard.insert(active.clone(), (0, 0, 0, 0, false));
            }
            continue;
        }
        // v0.26: no mostrar webview negro/azul a mitad de carga.
        // HTML pinta placeholder con nombre; al terminar carga
        // (o failsafe 20s) se revela ya en su celda.
        if !tab.suspended && !webview_ready_to_show(&active) {
            let already = cache_guard.get(&active) == Some(&(0,0,0,0,false));
            if !already {
                let _ = webview.hide();
                cache_guard.insert(active.clone(), (0, 0, 0, 0, false));
            }
            continue;
        }
        match webview_rect_overlay(cell, &geom, height, extra_top)
            .and_then(|rect| avoid_overlay(rect, win.html_overlay))
            .and_then(|rect| clip_to_cell(rect, cell, &geom, width, height))
        {
            None => {
                let already = cache_guard.get(&active) == Some(&(0,0,0,0,false));
                if !already {
                    let _ = webview.hide();
                    { let cache = &mut *cache_guard;
                        cache.insert(active.clone(), (0, 0, 0, 0, false));
                    }
                }
            }
            Some((x, y, w, h)) => {
                // v0.8.3 fluidez: si el rect deseado ya es el aplicado
                // y visible, no tocar AppKit (show/set_bounds/verify
                // en cada sondeo de 4s era churn y jank). La caché se
                // invalida en resize/acciones; ver invalidate calls.
                let key = (
                    (x * 2.0).round() as i64,
                    (y * 2.0).round() as i64,
                    (w * 2.0).round() as i64,
                    (h * 2.0).round() as i64,
                    true,
                );
                if cache_guard.get(&active) == Some(&key) {
                    continue;
                }
                // v0.8.1 SIN salto por caché y bounds ATÓMICOS:
                // antes, si el rect deseado coincidía con la caché
                // se saltaba la llamada, pero la caché guardaba lo
                // DESEADO, no lo real: si AppKit movió el webview
                // (resize/fullscreen/cambio de pantalla/show-hide)
                // o una llamada falló en silencio, el desfase
                // quedaba PERMANENTE y solo el contenedor recién
                // creado se veía bien. Y set_position+set_size en
                // dos despachos async que leen los bounds actuales
                // podían mezclar posición de un relayout con tamaño
                // de otro. Ahora: show + set_bounds de una sola vez,
                // siempre, para las celdas visibles (son pocas).
                if atomic { to_show.push(active.clone()); } else { let _ = webview.show(); }
                let _ = webview.set_auto_resize(false);
                let _ = webview.set_bounds(tauri::Rect {
                    position: LogicalPosition::new(x, y).into(),
                    size: LogicalSize::new(w, h).into(),
                });
                // v0.8.2: verificar el bounds REAL que dejó AppKit.
                // Si el webview quedó por encima de lo pedido
                // (taparía la fila 2 del header), se re-aplica con
                // set_position/set_size y, si aún así no obedece,
                // se baja lo que falte. El header manda.
                if let Ok(pos) = webview.position() {
                    let real_y = pos.y as f64 / scale;
                    let real_x = pos.x as f64 / scale;
                    // v0.18: verificar x tambien; un webview corrido
                    // a la izquierda tapa sidebar/vecino (flotando).
                    if real_y < y - 1.5 || (real_x - x).abs() > 1.5 {
                        let _ = webview.set_position(LogicalPosition::new(x, y));
                        let _ = webview.set_size(LogicalSize::new(w, h));
                        if let Ok(pos2) = webview.position() {
                            let real_y2 = pos2.y as f64 / scale;
                            if real_y2 < y - 1.5 {
                                let deficit = y - real_y2;
                                let _ = webview.set_position(LogicalPosition::new(x, y + deficit));
                                let _ =
                                    webview.set_size(LogicalSize::new(w, (h - deficit).max(8.0)));
                            }
                        }
                    }
                }
                { let cache = &mut *cache_guard;
                    cache.insert(
                        active.clone(),
                        (
                            (x * 2.0).round() as i64,
                            (y * 2.0).round() as i64,
                            (w * 2.0).round() as i64,
                            (h * 2.0).round() as i64,
                            true,
                        ),
                    );
                }
            }
        }
    }
    if atomic {
        for label in to_show {
            if let Some(wv) = app.get_webview(&label) { let _ = wv.show(); }
        }
    }
    // v0.9.3 perfil: log solo relayouts lentos (>40ms) para
    // diagnosticar crashes/jank sin inundar el log.
    let ms = _t0.elapsed().as_millis();
    if ms > 40 {
        hub_log(app, &format!("relayout lento {ms}ms ventana={window_label} tabs={}", win.tabs.len()));
    }
}

/// v0.8.1: el frontend pide re-aplicar bounds en cada sondeo de
/// layout (5 s) y al abrir/cerrar el dropdown de tabs internas.
/// Auto-sanación: cualquier desfase que AppKit introduzca se
/// corrige solo en segundos, sin tocar sesiones.
#[tauri::command]
async fn relayout_window(app: AppHandle, window_label: String) -> Result<(), String> {
    schedule_relayout(&app, &window_label);
    Ok(())
}

/// v0.8.1: ocultar/mostrar SOLO el webview de un contenedor (para
/// que el dropdown de tabs internas, HTML, no quede tapado por el
/// webview nativo de su propio contenedor).
#[tauri::command]
async fn set_container_webview_visible(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    window_label: String,
    label: String,
    visible: bool,
) -> Result<(), String> {
    let active = with_window(&state, &window_label, |win| {
        win.tabs
            .iter()
            .find(|t| t.label == label)
            .map(|t| t.active_label())
    })?;
    if visible {
        schedule_relayout(&app, &window_label);
    } else if let Some(active) = active {
        let _ = on_main(&app, move |app| {
            if let Some(wv) = app.get_webview(&active) {
                let _ = wv.hide();
            }
        });
    }
    Ok(())
}

/// v0.8.4: dropdown Tabs abierto/cerrado. extra_top=Some(px)
/// baja el webview de ese contenedor debajo del menú HTML (sin
/// ocultarlo); None lo devuelve exacto bajo su header.
#[tauri::command]
async fn set_container_menu_overlay(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    window_label: String,
    label: String,
    extra_top: Option<f64>,
) -> Result<(), String> {
    let active = with_window(&state, &window_label, |win| {
        win.menu_overlay = extra_top
            .filter(|v| v.is_finite() && *v > 0.0)
            .map(|v| (label.clone(), v.min(2000.0)));
        win.tabs
            .iter()
            .find(|t| t.label == label)
            .map(|t| t.active_label())
    })?;
    if let Some(active) = active {
        invalidate_layout_cache(Some(&active));
    }
    schedule_relayout(&app, &window_label);
    Ok(())
}

/// Overlay HTML (tooltip/help card) abierto/cerrado: rect en
/// coordenadas de ventana o None. Relayout recorta los webviews
/// nativos que lo intersecten (avoid_overlay) para que el HTML
/// quede SIEMPRE encima y completo; al cerrar, los webviews
/// vuelven a su rect exacto. Sin esto la help card se escondía
/// atrás del contenedor (los webviews nativos pintan encima del
/// HTML sin importar z-index).
#[tauri::command]
async fn set_html_overlay(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    window_label: String,
    rect: Option<(f64, f64, f64, f64)>,
) -> Result<(), String> {
    with_window(&state, &window_label, |win| {
        win.html_overlay = rect.filter(|r| {
            [r.0, r.1, r.2, r.3].iter().all(|v| v.is_finite()) && r.2 > 0.0 && r.3 > 0.0
        });
    })?;
    invalidate_layout_cache(None);
    schedule_relayout(&app, &window_label);
    Ok(())
}

/// v0.17 sidebar columna real: TS manda 264/56 al abrir/cerrar/
/// resize; relayout mueve webviews pegados al borde exacto, sin
/// hueco ni primera columna recortada por overlay.
#[tauri::command]
async fn set_sidebar_width(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    window_label: String,
    width: f64,
) -> Result<(), String> {
    let want = if width.is_finite() && width <= SIDEBAR_RAIL_W + 1.0 { SIDEBAR_RAIL_W } else { SIDEBAR_OPEN_W };
    let changed = with_window(&state, &window_label, |win| {
        let c = (win.sidebar_w - want).abs() > 0.5;
        win.sidebar_w = want;
        c
    })?;
    if changed {
        invalidate_layout_cache(None);
        schedule_relayout(&app, &window_label);
    }
    Ok(())
}

/// v0.8.4 placement puro del dropdown Tabs (espejo en main.ts):
/// ancho constreñido a su contenedor y left dentro del header, así
/// nunca se sale sobre el vecino cuyo webview nativo taparía el
/// menú HTML (captura container 3, 5 columnas, zoom 50%).
fn tabs_menu_placement(header_left: f64, header_right: f64, viewport_width: f64) -> (f64, f64) {
    let header_w = (header_right - header_left).max(0.0);
    let width = 320.0_f64.min((header_w - 8.0).max(160.0));
    let max_left = (header_right - width - 4.0).max(4.0);
    let left = (header_left + 4.0).clamp(4.0, max_left);
    let left = left.min((viewport_width - width - 4.0).max(4.0));
    (left, width)
}

fn with_window<R>(
    state: &State<'_, Mutex<AppState>>,
    label: &str,
    f: impl FnOnce(&mut WindowState) -> R,
) -> Result<R, String> {
    let mut guard = state.lock().map_err(|_| "Estado bloqueado.".to_string())?;
    let win = guard
        .windows
        .iter_mut()
        .find(|w| w.label == label)
        .ok_or_else(|| "Esa ventana ya no existe.".to_string())?;
    Ok(f(win))
}

/// Registra en historial desde cualquier comando (v0.7.7).
fn record_history_app(app: &AppHandle, url: &str, title: &str, source: &str, window_label: &str) {
    let state = app.state::<Mutex<AppState>>();
    match state.lock() {
        Ok(mut guard) => guard.record_history(url, title, source, window_label),
        Err(_) => {}
    };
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

/// ¿Qué servicio compartido corresponde a este host? (v0.6.11)
/// Solo hosts de login/OAuth del servicio; el resto de la navegación
/// del popup se queda en el perfil donde ya está.
fn shared_service_for_host(host: &str) -> Option<&'static str> {
    let host = host.to_ascii_lowercase();
    if host == "github.com" || host.ends_with(".github.com") {
        Some("github")
    } else if host == "accounts.google.com" || host == "myaccount.google.com" {
        Some("google")
    } else if host == "login.microsoftonline.com"
        || host == "login.live.com"
        || host == "account.microsoft.com"
    {
        Some("microsoft")
    } else if host == "app.tonakayo.com"
        || host.contains("leadconnector")
        || host.contains("gohighlevel")
    {
        Some("ghl")
    } else if host == "facebook.com" || host.ends_with(".facebook.com") {
        Some("facebook")
    } else if host == "dash.cloudflare.com" || host == "cloudflare.com" {
        Some("cloudflare")
    } else if host == "dashboard.stripe.com" || host == "connect.stripe.com" {
        Some("stripe")
    } else {
        None
    }
}

fn shared_profile_enabled(app: &AppHandle, service: &str) -> bool {
    let state = app.state::<Mutex<AppState>>();
    // Fix v0.6.13 (E0597): ligar el guard a una variable; el temporal
    // de `state.lock()` en el match de retorno soltaba `state` antes.
    let Ok(guard) = state.lock() else {
        return false;
    };
    guard
        .shared_profiles
        .iter()
        .any(|p| p.id == service && p.enabled)
}

/// profile_identifier estable del perfil compartido de un servicio
/// (v0.6.11). Namespace propio (seed distinta a profile_id) para que
/// jamás colisione con el perfil de una pestaña: la sesión Muse de
/// cada pestaña y la sesión compartida del servicio nunca se mezclan.
fn shared_profile_id(service: &str) -> [u8; 16] {
    fn splitmix64(mut x: u64) -> u64 {
        x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = x;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    // FNV-1a del id del servicio: estable entre versiones.
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in service.bytes() {
        hash ^= byte as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    const SEED: u64 = 0x5348_4152_4544_7631; // "SHAREDv1"
    let a = splitmix64(SEED ^ hash);
    let b = splitmix64(a ^ SEED.rotate_left(23) ^ hash.rotate_left(11));
    let mut id = [0u8; 16];
    id[..8].copy_from_slice(&a.to_le_bytes());
    id[8..].copy_from_slice(&b.to_le_bytes());
    id
}

/// En qué perfil debe vivir un popup según la URL (v0.6.11).
#[derive(Clone, PartialEq)]
enum PopupProfile {
    /// Perfil propio de la pestaña que abrió el popup (su Muse).
    Tab,
    /// Perfil compartido persistente de ese servicio.
    Shared(String),
}

fn desired_popup_profile(
    app: &AppHandle,
    url: &tauri::Url,
    current: &PopupProfile,
) -> PopupProfile {
    let host = url.host_str().unwrap_or("");
    // La parte Muse del flujo SIEMPRE en el perfil de la pestaña:
    // ahí está la sesión de ESA cuenta Muse que está conectando.
    if host == "muse.ai"
        || host.ends_with(".muse.ai")
        || host == "agent.meta.ai"
        || host.ends_with(".meta.ai")
    {
        return PopupProfile::Tab;
    }
    if let Some(service) = shared_service_for_host(host) {
        if shared_profile_enabled(app, service) {
            return PopupProfile::Shared(service.to_string());
        }
        // Servicio apagado: comportamiento anterior, todo en la pestaña.
        return PopupProfile::Tab;
    }
    // Host neutro (redirect intermedio, about:blank, etc.): no cambiar.
    current.clone()
}

fn popup_profile_bytes(kind: &PopupProfile, tab_profile: [u8; 16]) -> [u8; 16] {
    match kind {
        PopupProfile::Tab => tab_profile,
        PopupProfile::Shared(service) => shared_profile_id(service),
    }
}

fn popup_title(kind: &PopupProfile) -> String {
    match kind {
        PopupProfile::Tab => "Inicio de sesión".to_string(),
        PopupProfile::Shared(service) => {
            let label = default_shared_profiles()
                .into_iter()
                .find(|p| &p.id == service)
                .map(|p| p.label)
                .unwrap_or_else(|| service.clone());
            format!("Inicio de sesión — {label} (compartido)")
        }
    }
}

/// Crea la ventana popup de OAuth (v0.6.11). Con `route_oauth`, cada
/// navegación se reevalúa por host: si el flujo pasa de muse.ai al
/// servicio compartido (o de vuelta al callback), se abre la ventana
/// de reemplazo en el perfil correcto y esta se cierra. Así el
/// authorize de GitHub/Google usa la sesión compartida persistente
/// y el callback de muse.ai vuelve al perfil de esa pestaña, sin
/// mezclar sesiones Muse entre las 25/50.

/// Perfil persistente por pestaña: macOS usa profile_identifier;
/// Windows (WebView2) usa carpeta de datos propia por perfil.
fn profile_dir(app: &AppHandle, profile: [u8; 16]) -> std::path::PathBuf {
    let hex: String = profile.iter().map(|b| format!("{b:02x}")).collect();
    let dir = app
        .path()
        .app_data_dir()
        .unwrap_or_else(|_| std::env::temp_dir())
        .join("profiles")
        .join(hex);
    // v0.9.8 Windows/WebView2: la carpeta debe existir antes de
    // crear el entorno; si no, el primer webview puede fallar.
    let _ = std::fs::create_dir_all(&dir);
    dir
}

fn create_oauth_popup(
    app: &AppHandle,
    window_label: &str,
    tab_profile: [u8; 16],
    url: tauri::Url,
    features: Option<tauri::webview::NewWindowFeatures>,
    route_oauth: bool,
    forced_title: Option<String>,
) -> Option<tauri::WebviewWindow> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static POPUP_SEQ: AtomicU64 = AtomicU64::new(1);
    let label = format!("popup-{}", POPUP_SEQ.fetch_add(1, Ordering::Relaxed));
    let kind = if route_oauth {
        desired_popup_profile(app, &url, &PopupProfile::Tab)
    } else {
        // Ventana manual de "iniciar sesión compartida": el llamador
        // pasa el perfil compartido como tab_profile.
        PopupProfile::Tab
    };
    let profile = popup_profile_bytes(&kind, tab_profile);
    let mut builder = WebviewWindowBuilder::new(app, &label, WebviewUrl::External(url))
        .title(forced_title.unwrap_or_else(|| popup_title(&kind)))
        .inner_size(560.0, 720.0)
        .disable_drag_drop_handler();
    #[cfg(target_os = "macos")]
    {
        builder = builder.profile_identifier(profile);
    }
    #[cfg(not(target_os = "macos"))]
    {
        builder = builder.data_directory(profile_dir(app, profile));
    }
    if let Some(features) = features {
        builder = builder.window_features(features);
    }
    if route_oauth {
        let app_nav = app.clone();
        let win_nav = window_label.to_string();
        let label_nav = label.clone();
        let kind_nav = kind.clone();
        builder = builder.on_navigation(move |next_url| {
            if next_url.as_str() == "about:blank" {
                return true;
            }
            let desired = desired_popup_profile(&app_nav, next_url, &kind_nav);
            if desired == kind_nav {
                return true;
            }
            // Cambio de perfil a mitad del flujo: ventana nueva en el
            // perfil correcto con la URL destino y cerrar esta.
            let _ = create_oauth_popup(
                &app_nav,
                &win_nav,
                tab_profile,
                next_url.clone(),
                None,
                true,
                None,
            );
            let app_close = app_nav.clone();
            let label_close = label_nav.clone();
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(700));
                let handle = app_close.clone();
                let _ = app_close.run_on_main_thread(move || {
                    if let Some(window) = handle.get_webview_window(&label_close) {
                        let _ = window.close();
                    }
                });
            });
            false
        });
    }
    let app2 = app.clone();
    let win2 = window_label.to_string();
    builder
        .on_new_window(move |u, f| popup_response(&app2, &win2, tab_profile, u, f))
        .build()
        .ok()
}

/// Respuesta a window.open (v0.6.1; enrutado por perfil v0.6.11):
/// OAuth = ventana popup en la app; link normal = selector en la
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
        if let Some(window) = create_oauth_popup(
            app,
            window_label,
            profile,
            url.clone(),
            Some(features),
            true,
            None,
        ) {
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


/// Arranque/spawn conservador reanudable (2026-12-26: crash también
/// SOLO abriendo los 28 contenedores, sin broadcast ni resize).
/// Antes: pausa 400-900 ms, sin esperar a que la página cargara,
/// todas las tabs internas de golpe y sin checkpoint: si crasheaba
/// a mitad, al reabrir repetía los 28 desde cero en el mismo orden
/// y volvía a crashear en el mismo punto (loop).
/// Ahora, en tandas grandes (>=6, no paneles/solo):
/// - UN contenedor a la vez en la cola global, solo su webview
///   activo (las internas nacen al seleccionarlas);
/// - no se pasa al siguiente hasta que el anterior terminó de
///   cargar (on_page_load Finished) o venció el timeout de carga;
/// - pausa real larga entre contenedores, con la compuerta global
///   tomada (ninguna otra operación pesada se cuela en la pausa);
/// - todo nace oculto tras el splash y se revela con UN relayout
///   al estabilizar (sin "entrar ahora" ni failsafe corto);
/// - checkpoint en disco (spawn-checkpoint-<ventana>.json, atómico
///   tmp+sync+rename) ANTES de abrir cada contenedor (in_flight) y
///   DESPUÉS de confirmarlo (next_index), igual que broadcast;
/// - log last-op con op=spawn y el contenedor exacto abriendo.
/// Reanudación tras crash abriendo: al reabrir, si la tanda pedida
/// es la misma ventana con los mismos contenedores en el mismo
/// orden, los ya confirmados nacen dormidos (about:blank, sesión
/// intacta), el in_flight sospechoso queda en cuarentena dormido
/// (no se carga en este arranque) y se CONTINÚA con el siguiente;
/// al terminar los restantes, los confirmados se despiertan uno
/// por uno (backfill, misma pausa/espera) en su orden original.
/// El orden de la cuadrícula y los perfiles/sesiones no cambian:
/// el checkpoint solo guarda labels/slots/posiciones, sin URLs ni
/// contenido. Al completar la tanda el checkpoint se borra y el
/// siguiente arranque limpio vuelve a intentar todos (incluido el
/// sospechoso, que mientras tanto se puede despertar a mano ▶).
const SPAWN_LOAD_TIMEOUT_MS: u64 = 4_000; // v0.25 tope menor, página sigue en fondo // tope por oleada paralela, no por contenedor
const SPAWN_WAVE: usize = 4; // v0.21 pipeline: 4 cargando a la vez (antes 1 serial = minutos)
const SPAWN_DORMANT_LOAD_TIMEOUT_MS: u64 = 0; // v0.19 dormidos no esperan carga

/// Registro de carga terminada por webview (on_page_load Finished).
/// La cola de spawn espera aquí antes de abrir el siguiente.
fn webview_loaded() -> &'static Mutex<HashMap<String, std::time::Instant>> {
    use std::sync::OnceLock;
    static LOADED: OnceLock<Mutex<HashMap<String, std::time::Instant>>> = OnceLock::new();
    LOADED.get_or_init(|| Mutex::new(HashMap::new()))
}
fn webview_spawned() -> &'static Mutex<HashMap<String, std::time::Instant>> {
    use std::sync::OnceLock;
    static SPAWNED: OnceLock<Mutex<HashMap<String, std::time::Instant>>> = OnceLock::new();
    SPAWNED.get_or_init(|| Mutex::new(HashMap::new()))
}
fn webview_ready_to_show(label: &str) -> bool {
    if webview_loaded().lock().map(|m| m.contains_key(label)).unwrap_or(false) {
        return true;
    }
    // Sin registro de spawn (webview viejo) o failsafe: mostrar.
    match webview_spawned().lock().ok().and_then(|m| m.get(label).copied()) {
        None => true,
        Some(t) => t.elapsed() > std::time::Duration::from_secs(20),
    }
}
fn clear_webview_loaded(label: &str) {
    if let Ok(mut map) = webview_loaded().lock() {
        map.remove(label);
    }
    if let Ok(mut map) = webview_spawned().lock() {
        map.insert(label.to_string(), std::time::Instant::now());
    }
}
fn mark_webview_loaded(label: &str) {
    if let Ok(mut map) = webview_loaded().lock() {
        map.insert(label.to_string(), std::time::Instant::now());
    }
}
/// Espera (fuera del hilo principal) a que el webview reporte carga
/// terminada. true = cargó; false = timeout (se sigue igual, el
/// contenedor queda oculto hasta el relayout final).
fn wait_webview_loaded(label: &str, timeout_ms: u64) -> bool {
    let start = std::time::Instant::now();
    loop {
        if webview_loaded()
            .lock()
            .map(|map| map.contains_key(label))
            .unwrap_or(false)
        {
            return true;
        }
        if start.elapsed().as_millis() as u64 >= timeout_ms {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

/// Tandas de spawn en curso (para que el despertar de suspendidas
/// del arranque y el marcador de modo seguro esperen a que la
/// apertura estabilice en vez de competir con ella).
fn spawn_active() -> &'static std::sync::atomic::AtomicUsize {
    use std::sync::OnceLock;
    static ACTIVE: OnceLock<std::sync::atomic::AtomicUsize> = OnceLock::new();
    ACTIVE.get_or_init(|| std::sync::atomic::AtomicUsize::new(0))
}

#[derive(Serialize, Deserialize, Clone)]
struct SpawnJobCheckpoint {
    label: String,
    slot: u64,
    #[serde(default)]
    position: u64,
}

#[derive(Serialize, Deserialize, Clone)]
struct SpawnCheckpoint {
    version: u32,
    id: String,
    window_label: String,
    window_index: u64,
    /// Contenedores de la tanda en orden de apertura (= orden de la
    /// cuadrícula). Solo identidad, jamás URLs/contenido/sesiones.
    jobs: Vec<SpawnJobCheckpoint>,
    /// Siguiente índice (0-based) por abrir en la fase opening;
    /// todo lo anterior ya quedó confirmado en un arranque previo.
    next_index: usize,
    /// Índice abriendo sin confirmar (crash a mitad de ese spawn o
    /// de su despertar en backfill): sospechoso, va a cuarentena.
    #[serde(default)]
    in_flight: Option<usize>,
    /// Labels en cuarentena acumulados entre reanudaciones.
    #[serde(default)]
    suspect: Vec<String>,
    /// opening | backfill
    #[serde(default = "spawn_phase_opening")]
    phase: String,
    /// Índices confirmados a despertar en backfill (orden original).
    #[serde(default)]
    backfill: Vec<usize>,
    #[serde(default)]
    backfill_next: usize,
    opened: usize,
    started_at: u64,
    updated_at: u64,
    /// running | finished (finished se borra de disco).
    status: String,
}
fn spawn_phase_opening() -> String {
    "opening".to_string()
}

impl SpawnCheckpoint {
    /// Desde dónde continuar sin repetir el sospechoso: nunca antes
    /// del siguiente confirmado y nunca el in_flight sin confirmar.
    fn resume_index(&self) -> usize {
        let base = match self.in_flight {
            Some(i) if self.phase != "backfill" => {
                self.next_index.max(i.saturating_add(1))
            }
            _ => self.next_index,
        };
        base.min(self.jobs.len())
    }
    fn resumable(&self) -> bool {
        self.status != "finished" && !self.jobs.is_empty()
    }
    /// La tanda pedida es exactamente la del checkpoint (misma
    /// ventana, mismos contenedores, mismo orden): solo así se
    /// reanuda; si Damian agregó/quitó/reordenó, arranque fresco.
    fn matches(&self, window_label: &str, window_index: u64, tabs: &[TabInfo]) -> bool {
        self.window_label == window_label
            && self.window_index == window_index
            && self.jobs.len() == tabs.len()
            && self
                .jobs
                .iter()
                .zip(tabs.iter())
                .all(|(job, tab)| job.label == tab.label && job.slot == tab.slot)
    }
}

/// Plan de apertura derivado del checkpoint (puro, testeable):
/// qué índices nacen dormidos, cuál va a cuarentena y cuáles se
/// despiertan en backfill al final, siempre en orden original.
#[derive(Debug, PartialEq)]
struct SpawnPlan {
    /// Primer índice que se abre cargando en esta pasada.
    resume_index: usize,
    /// Índice sospechoso en cuarentena dormida (si lo hay).
    suspect_index: Option<usize>,
    /// Confirmados previos a despertar tras los restantes.
    backfill: Vec<usize>,
    /// Labels en cuarentena (acumulados + el nuevo sospechoso).
    suspect_labels: Vec<String>,
}
fn spawn_plan(checkpoint: Option<&SpawnCheckpoint>) -> SpawnPlan {
    let Some(ck) = checkpoint.filter(|c| c.resumable()) else {
        return SpawnPlan {
            resume_index: 0,
            suspect_index: None,
            backfill: Vec::new(),
            suspect_labels: Vec::new(),
        };
    };
    let mut suspect_labels = ck.suspect.clone();
    let suspect_index = ck.in_flight.filter(|i| *i < ck.jobs.len());
    if let Some(i) = suspect_index {
        let label = ck.jobs[i].label.clone();
        if !suspect_labels.contains(&label) {
            suspect_labels.push(label);
        }
    }
    if ck.phase == "backfill" {
        // Crash despertando confirmados: todos nacen dormidos y el
        // backfill repite en orden sin los sospechosos (los webviews
        // del arranque anterior murieron con el crash).
        let backfill: Vec<usize> = (0..ck.jobs.len())
            .filter(|i| !suspect_labels.contains(&ck.jobs[*i].label))
            .collect();
        return SpawnPlan {
            resume_index: ck.jobs.len(),
            suspect_index,
            backfill,
            suspect_labels,
        };
    }
    let resume_index = ck.resume_index();
    let backfill: Vec<usize> = (0..ck.next_index.min(ck.jobs.len()))
        .filter(|i| !suspect_labels.contains(&ck.jobs[*i].label))
        .collect();
    SpawnPlan {
        resume_index,
        suspect_index,
        backfill,
        suspect_labels,
    }
}

fn spawn_checkpoint_path(app: &AppHandle, window_label: &str) -> Option<std::path::PathBuf> {
    let dir = app.path().app_data_dir().ok()?;
    let _ = std::fs::create_dir_all(&dir);
    let safe: String = window_label
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    Some(dir.join(format!("spawn-checkpoint-{safe}.json")))
}
/// Escritura atómica con sync, igual que broadcast: un crash a
/// mitad de guardar deja el checkpoint anterior intacto.
fn save_spawn_checkpoint_to(
    path: &std::path::Path,
    checkpoint: &SpawnCheckpoint,
) -> Result<(), String> {
    use std::io::Write;
    let json = serde_json::to_string_pretty(checkpoint)
        .map_err(|e| format!("checkpoint spawn no serializable: {e}"))?;
    let tmp = path.with_extension("json.tmp");
    let mut file = std::fs::File::create(&tmp)
        .map_err(|e| format!("no se pudo escribir el checkpoint spawn: {e}"))?;
    file.write_all(json.as_bytes())
        .and_then(|()| file.sync_all())
        .map_err(|e| format!("no se pudo escribir el checkpoint spawn: {e}"))?;
    drop(file);
    std::fs::rename(&tmp, path)
        .map_err(|e| format!("no se pudo guardar el checkpoint spawn: {e}"))
}
fn load_spawn_checkpoint_from(path: &std::path::Path) -> Option<SpawnCheckpoint> {
    let raw = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&raw).ok()
}
fn save_spawn_checkpoint(
    app: &AppHandle,
    checkpoint: &SpawnCheckpoint,
) -> Result<(), String> {
    let path = spawn_checkpoint_path(app, &checkpoint.window_label)
        .ok_or_else(|| "sin carpeta de datos para el checkpoint spawn".to_string())?;
    save_spawn_checkpoint_to(&path, checkpoint)
}
fn clear_spawn_checkpoint(app: &AppHandle, window_label: &str) {
    if let Some(path) = spawn_checkpoint_path(app, window_label) {
        let _ = std::fs::remove_file(path);
    }
}

/// Crea UN webview hijo con el perfil dado (v0.6.19, extraído de
/// spawn_tabs para reusarlo en tabs internas: mismo profile = misma
/// sesión/cookies que su contenedor).
#[allow(clippy::too_many_arguments)]
fn spawn_one_webview(
    app: &AppHandle,
    window: &tauri::Window,
    window_label: &str,
    label: &str,
    raw_url: &str,
    profile: [u8; 16],
    zoom: f64,
    muted: bool,
    suspended: bool,
) -> bool {
    if app.get_webview(label).is_some() {
        return false;
    }
    let Ok(url) = normalize_url(raw_url) else {
        return false;
    };
    let url = if suspended {
        tauri::Url::parse("about:blank").unwrap_or(url)
    } else {
        url
    };
    // Carga terminada -> registro que la cola de spawn espera
    // antes de abrir el siguiente contenedor (2026-12-26).
    clear_webview_loaded(label);
    if let Ok(mut m) = webview_spawned().lock() {
        m.insert(label.to_string(), std::time::Instant::now());
    }
    let label_for_load = label.to_string();
    let app_for_load = app.clone();
    let win_for_load = window_label.to_string();
    let app_for_link = app.clone();
    let win_for_link = window_label.to_string();
    let app_for_nav = app.clone();
    let win_for_nav = window_label.to_string();
    // v0.10.0 drag/drop: sin handler nativo de Tauri, el drop de
    // archivos/imágenes llega como HTML5 al contenedor (muse.ai
    // lo adjunta igual que en navegador). Con handler, Tauri lo
    // interceptaba y la imagen nunca caía en el contenedor.
    let mut child_builder = WebviewBuilder::new(label, WebviewUrl::External(url)).disable_drag_drop_handler().background_color(tauri::webview::Color(25, 24, 48, 255));
    #[cfg(target_os = "macos")]
    {
        child_builder = child_builder.profile_identifier(profile);
    }
    #[cfg(not(target_os = "macos"))]
    {
        child_builder = child_builder.data_directory(profile_dir(app, profile));
    }
    let result = window.add_child(
        child_builder
            // OAuth sin popup (v0.6.11): si la propia pestaña
            // navega al login/authorize de un servicio compartido
            // activado, se intercepta y se abre el popup en el
            // perfil compartido; la pestaña se queda en su Muse.
            .on_navigation(move |next_url| {
                let host = next_url.host_str().unwrap_or("");
                let path = next_url.path().to_ascii_lowercase();
                let oauth_path = path.contains("/oauth")
                    || path.contains("/authorize")
                    || path.contains("/login")
                    || path.contains("/signin")
                    || path.contains("/auth");
                if oauth_path {
                    if let Some(service) = shared_service_for_host(host) {
                        if shared_profile_enabled(&app_for_nav, service) {
                            let _ = create_oauth_popup(
                                &app_for_nav,
                                &win_for_nav,
                                profile,
                                next_url.clone(),
                                None,
                                true,
                                None,
                            );
                            return false;
                        }
                    }
                }
                true
            })
            // Popups / window.open (v0.6.1): selector en la barra.
            .on_new_window(move |url, features| {
                popup_response(&app_for_link, &win_for_link, profile, url, features)
            })
            .on_page_load(move |_webview, payload| {
                if payload.event() == PageLoadEvent::Finished {
                    mark_webview_loaded(&label_for_load);
                    schedule_relayout(&app_for_load, &win_for_load);
                }
            }),
        LogicalPosition::new(0.0, CONTROL_BAR_EXPANDED), // pagina arriba; toolbar va en franja muerta abajo
        LogicalSize::new(100.0, 100.0),
    );
    if let Err(e) = result {
        hub_log(app, &format!("spawn error label={label}: {e}"));
        return false;
    }
    // Oculta hasta que relayout la ponga en su celda (v0.6.7).
    if let Some(wv) = app.get_webview(label) {
        let _ = wv.set_auto_resize(false);
        let _ = wv.hide();
        if (zoom - 1.0).abs() > f64::EPSILON {
            let _ = wv.set_zoom(zoom);
        }
        if muted {
            let _ = wv.eval(MUTE_JS);
        }
    }
    invalidate_layout_cache(Some(label));
    true
}

fn spawn_tabs(
    app: &AppHandle,
    window_label: &str,
    tabs: &[TabInfo],
    window_index: u64,
    force_dormant: bool,
) -> u32 {
    let Some(window) = app.get_window(window_label) else {
        return 0;
    };
    let mut opened = 0;
    for tab in tabs {
        let (p_index, p_slot) = tab.effective_profile(window_index);
        let profile = profile_id(p_index, p_slot);
        // 2026-12-26 arranque conservador: SOLO el webview activo
        // del contenedor. Antes nacían también todas las tabs
        // internas (hasta 10 webviews por contenedor en el mismo
        // turno del hilo principal); ahora cada interna nace al
        // seleccionarla (select_inner_tab), misma sesión/perfil.
        let active = tab.active_label();
        for (id, label, url) in tab.all_inners() {
            if label != active {
                continue;
            }
            let dormant = force_dormant || tab.suspended;
            if spawn_one_webview(
                app,
                &window,
                window_label,
                &label,
                &url,
                profile,
                tab.zoom,
                tab.muted,
                dormant,
            ) && id == 0
            {
                opened += 1;
            } else if app.get_webview(&label).is_some() && id == 0 {
                // Ya existía (reanudación/reintento): cuenta como
                // presente, no se duplica.
                opened += 1;
            }
        }
    }
    // Relayout diferido/coalescido: con splash activo la compuerta
    // lo frena y el contenedor sigue oculto; sin splash, la
    // compuerta global tomada por la cola difiere el relayout
    // hasta que este contenedor cargó + pausa (no se muestra ni
    // se activa a mitad de carga).
    schedule_relayout(app, window_label);
    opened
}

/// Pausa REAL larga entre webviews (2026-12-26, crash solo
/// abriendo 28): antes 400-900 ms y sin esperar carga; 28
/// WKWebView naciendo/cargando casi juntos saturaban memoria e
/// hilo principal. Ahora la pausa va DESPUÉS de que el anterior
/// cargó (o venció su timeout) y con la compuerta global tomada:
/// 28 contenedores = 3 s de pausa entre cada uno, a propósito.
/// Tandas chicas (abrir 1-5 a mano) siguen ágiles.
fn spawn_pause_ms(total: usize) -> u64 {
    // v0.18 arranque rápido: la seguridad anti-crash es la
    // compuerta global + esperar carga del anterior, no dormir
    // 3 s extra por contenedor (29 x 3 s + wake = minutos).
    if total > 30 {
        80
    } else if total > 15 {
        60
    } else if total >= BOOT_SPLASH_MIN_TABS {
        300
    } else {
        250
    }
}
/// Pausa tras crear un webview dormido (about:blank, sin carga de
/// página): menor que la de uno cargando, pero nunca cero.
fn spawn_dormant_pause_ms(total: usize) -> u64 {
    if total >= BOOT_SPLASH_MIN_TABS { 200 } else { 100 }
}

fn spawn_busy() -> &'static std::sync::atomic::AtomicBool {
    use std::sync::OnceLock;
    static BUSY: OnceLock<std::sync::atomic::AtomicBool> = OnceLock::new();
    BUSY.get_or_init(|| std::sync::atomic::AtomicBool::new(false))
}

/// Espera a que la ventana deje de moverse/redimensionarse antes
/// de tocar webviews (tope 10 s para no trabarse).
fn wait_window_settled(window_label: &str) {
    let start = std::time::Instant::now();
    while window_motion_recent(window_label, 400)
        && start.elapsed() < std::time::Duration::from_secs(10)
    {
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

/// UN contenedor por la cola global: compuerta única tomada desde
/// antes de crear el webview hasta que cargó (o timeout) + pausa
/// larga. Ninguna otra operación pesada (broadcast/bulk/relayout/
/// wake) se cuela entre contenedores. last-op queda con
/// op=spawn|spawn-dormido|spawn-backfill y el contenedor exacto.
/// Devuelve true si la página reportó carga terminada.
fn spawn_one_queued(
    app: &AppHandle,
    window_label: &str,
    tab: &TabInfo,
    window_index: u64,
    force_dormant: bool,
    total: usize,
    op: &str,
) -> bool { spawn_one_queued_wait(app, window_label, tab, window_index, force_dormant, total, op, true) }
fn spawn_one_queued_wait(
    app: &AppHandle,
    window_label: &str,
    tab: &TabInfo,
    window_index: u64,
    force_dormant: bool,
    total: usize,
    op: &str,
    wait_load: bool,
) -> bool {
    use std::sync::atomic::Ordering;
    wait_window_settled(window_label);
    while spawn_busy()
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        std::thread::sleep(std::time::Duration::from_millis(120));
    }
    // Compuerta global + log last-op ANTES de ejecutar, con el
    // contenedor exacto que se está abriendo.
    let _gate = acquire_heavy(app, op, &tab.label);
    hub_log(
        app,
        &format!(
            "{op} abriendo contenedor={} ventana={window_label} total={total}",
            tab.label
        ),
    );
    let dormant = force_dormant || tab.suspended;
    let active_label = tab.active_label();
    clear_webview_loaded(&active_label);
    let (done_tx, done_rx) = std::sync::mpsc::channel::<()>();
    let h = app.clone();
    let l = window_label.to_string();
    let chunk = vec![tab.clone()];
    let h2 = h.clone();
    enqueue_heavy(
        &format!("spawn:{l}:{}", tab.label),
        move || {
            let _ = h2.run_on_main_thread(move || {
                if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    spawn_tabs(&h, &l, &chunk, window_index, force_dormant);
                }))
                .is_err()
                {
                    hub_log(&h, &format!("spawn panic recuperado ventana={l}"));
                }
                spawn_busy().store(false, Ordering::SeqCst);
                let _ = done_tx.send(());
            });
        },
    );
    if done_rx
        .recv_timeout(std::time::Duration::from_secs(20))
        .is_err()
    {
        spawn_busy().store(false, Ordering::SeqCst);
        hub_log(
            app,
            &format!(
                "spawn: timeout cola/hilo principal contenedor={}",
                tab.label
            ),
        );
    }
    // No mostrar ni activar el siguiente hasta que este cargó o
    // venció el timeout; mientras tanto sigue oculto tras el
    // splash (relayout diferido por la compuerta tomada).
    // v0.19: dormido = about:blank, NO esperar carga (antes 3 s de
    // timeout x 23 placeholders = ~70 s antes de que wake pudiera
    // empezar; por eso la carga progresiva se veía en 0%).
    let loaded = if dormant || !wait_load {
        true
    } else {
        wait_webview_loaded(&active_label, SPAWN_LOAD_TIMEOUT_MS)
    };
    if !loaded {
        hub_log(
            app,
            &format!(
                "{op} timeout de carga contenedor={} timeout_ms={SPAWN_LOAD_TIMEOUT_MS}",
                tab.label
            ),
        );
        log_last_op(app, &format!("{op}-timeout"), &tab.label);
    }
    let pause = if dormant {
        spawn_dormant_pause_ms(total)
    } else {
        spawn_pause_ms(total)
    };
    std::thread::sleep(std::time::Duration::from_millis(pause));
    loaded
}

/// Despierta UN contenedor dormido (backfill tras reanudación):
/// navega su webview blank a su URL por la misma cola global, con
/// espera de carga y pausa larga. Sesión/perfil intactos.
fn wake_one_queued(
    app: &AppHandle,
    window_label: &str,
    tab: &TabInfo,
    total: usize,
) -> bool {
    use std::sync::atomic::Ordering;
    wait_window_settled(window_label);
    while spawn_busy()
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        std::thread::sleep(std::time::Duration::from_millis(120));
    }
    let _gate = acquire_heavy(app, "spawn-backfill", &tab.label);
    hub_log(
        app,
        &format!(
            "spawn-backfill despertando contenedor={} ventana={window_label}",
            tab.label
        ),
    );
    let active_label = tab.active_label();
    let url = tab
        .all_inners()
        .into_iter()
        .find(|(_, label, _)| label == &active_label)
        .map(|(_, _, url)| url)
        .unwrap_or_else(|| tab.url.clone());
    clear_webview_loaded(&active_label);
    let (done_tx, done_rx) = std::sync::mpsc::channel::<()>();
    let h = app.clone();
    let l = window_label.to_string();
    let label = active_label.clone();
    let h2 = h.clone();
    enqueue_heavy(&format!("spawn-backfill:{l}:{}", tab.label), move || {
        let _ = h2.run_on_main_thread(move || {
            if let Some(wv) = h.get_webview(&label) {
                if let Ok(target) = normalize_url(&url) {
                    let _ = wv.navigate(target);
                }
            }
            spawn_busy().store(false, Ordering::SeqCst);
            let _ = done_tx.send(());
        });
    });
    if done_rx
        .recv_timeout(std::time::Duration::from_secs(20))
        .is_err()
    {
        spawn_busy().store(false, Ordering::SeqCst);
        hub_log(
            app,
            &format!("spawn-backfill: timeout contenedor={}", tab.label),
        );
    }
    let loaded = wait_webview_loaded(&active_label, SPAWN_LOAD_TIMEOUT_MS);
    if !loaded {
        hub_log(
            app,
            &format!("spawn-backfill timeout de carga contenedor={}", tab.label),
        );
        log_last_op(app, "spawn-backfill-timeout", &tab.label);
    }
    std::thread::sleep(std::time::Duration::from_millis(spawn_pause_ms(total)));
    loaded
}

fn spawn_tabs_staggered(app: &AppHandle, window_label: &str, tabs: &[TabInfo], window_index: u64) {
    if tabs.is_empty() {
        schedule_relayout(app, window_label);
        return;
    }
    let total = tabs.len();
    let conservative = boot_splash_wanted(window_label, total);
    // Checkpoint solo en tandas grandes con splash; abrir 1-5 a
    // mano no necesita reanudación ni splash.
    let existing = if conservative {
        spawn_checkpoint_path(app, window_label)
            .and_then(|path| load_spawn_checkpoint_from(&path))
            .filter(|ck| ck.matches(window_label, window_index, tabs))
    } else {
        None
    };
    let plan = spawn_plan(existing.as_ref());
    if existing.is_some() {
        hub_log(
            app,
            &format!(
                "spawn reanudando ventana={window_label} total={total} continua_en={} sospechoso={:?} backfill={}",
                plan.resume_index + 1,
                plan.suspect_labels,
                plan.backfill.len()
            ),
        );
    }
    // Splash cubre apertura + backfill: nada se revela hasta que
    // todo estabilizó.
    // v0.18: el splash revela al cargar los visibles (no
    // suspendidos); los placeholders dormidos no bloquean.
    // v0.20 splash X de TOTAL real (29), no solo visibles/cap:
    // tick por contenedor que carga real, despierta en wake/backfill
    // o queda en cuarentena; nunca "5 de 6" con 29 cuentas.
    boot_begin(app, window_label, total);
    let handle = app.clone();
    let label = window_label.to_string();
    let tabs: Vec<TabInfo> = tabs.to_vec();
    spawn_active().fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    std::thread::spawn(move || {
        // Dejar pintar la ventana principal (y el splash) antes del
        // primer webview hijo.
        std::thread::sleep(std::time::Duration::from_millis(150)); // v0.18 shell inmediato
        let mut checkpoint: Option<SpawnCheckpoint> = if conservative {
            let mut ck = existing.unwrap_or_else(|| SpawnCheckpoint {
                version: 1,
                id: format!("s-{}", now_secs()),
                window_label: label.clone(),
                window_index,
                jobs: tabs
                    .iter()
                    .map(|tab| SpawnJobCheckpoint {
                        label: tab.label.clone(),
                        slot: tab.slot,
                        position: tab.position,
                    })
                    .collect(),
                next_index: 0,
                in_flight: None,
                suspect: Vec::new(),
                phase: "opening".to_string(),
                backfill: Vec::new(),
                backfill_next: 0,
                opened: 0,
                started_at: now_secs(),
                updated_at: now_secs(),
                status: "running".to_string(),
            });
            ck.suspect = plan.suspect_labels.clone();
            ck.phase = "opening".to_string();
            ck.backfill = plan.backfill.clone();
            ck.backfill_next = 0;
            ck.status = "running".to_string();
            ck.updated_at = now_secs();
            if let Err(e) = save_spawn_checkpoint(&handle, &ck) {
                hub_log(&handle, &format!("spawn checkpoint no guardado: {e}"));
            }
            Some(ck)
        } else {
            None
        };
        // Cuarentena visible: el sospechoso queda suspendido en el
        // estado (▶ lo despierta a mano); sesión intacta.
        if let Some(i) = plan.suspect_index {
            if let Some(tab) = tabs.get(i) {
                let state = handle.state::<Mutex<AppState>>();
                if let Ok(mut guard) = state.lock() {
                    if let Some(win) = guard.windows.iter_mut().find(|w| w.label == label) {
                        if let Some(t) = win.tabs.iter_mut().find(|t| t.label == tab.label) {
                            t.suspended = true;
                        }
                    }
                }
                persist(&handle);
                hub_log(
                    &handle,
                    &format!(
                        "spawn sospechoso en cuarentena dormido contenedor={} ventana={label}",
                        tab.label
                    ),
                );
            }
        }
        // Fase opening, en orden original: confirmados previos y
        // sospechoso nacen dormidos; desde resume_index cargan uno
        // por uno. Checkpoint ANTES (in_flight) y DESPUÉS
        // (next_index) de cada contenedor que carga.
        let mut wave: Vec<(usize, String)> = Vec::new();
        let mut wave_start = std::time::Instant::now();
        for (i, tab) in tabs.iter().enumerate() {
            let dormant = i < plan.resume_index || plan.suspect_index == Some(i);
            if !dormant {
                if let Some(ck) = checkpoint.as_mut() {
                    ck.in_flight = Some(i);
                    ck.updated_at = now_secs();
                    if let Err(e) = save_spawn_checkpoint(&handle, ck) {
                        hub_log(&handle, &format!("spawn checkpoint no guardado: {e}"));
                    }
                }
            }
            if wave.is_empty() { wave_start = std::time::Instant::now(); }
            spawn_one_queued_wait(
                &handle,
                &label,
                tab,
                window_index,
                dormant,
                total,
                if dormant { "spawn-dormido" } else { "spawn" },
                false,
            );
            if dormant {
                if plan.suspect_index == Some(i) { boot_tick(&handle, &label); }
            } else {
                wave.push((i, tab.active_label()));
                if wave.len() >= SPAWN_WAVE || i + 1 == tabs.len() {
                    // Espera compartida de la oleada: 4 cargas en
                    // paralelo con un solo tope de 6 s (antes 4x6 s).
                    for (wi, active) in wave.drain(..) {
                        let remain = SPAWN_LOAD_TIMEOUT_MS.saturating_sub(wave_start.elapsed().as_millis() as u64);
                        let loaded = wait_webview_loaded(&active, remain);
                        if !loaded { hub_log(&handle, &format!("spawn timeout oleada contenedor={active}")); }
                        if let Some(ck) = checkpoint.as_mut() {
                            ck.next_index = wi + 1;
                            ck.in_flight = None;
                            ck.opened += 1;
                            ck.updated_at = now_secs();
                            let _ = save_spawn_checkpoint(&handle, ck);
                        }
                        boot_tick(&handle, &label);
                    }
                }
            }
        }
        // Oleada final parcial (dormidos al final).
        for (wi, active) in wave.drain(..) {
            let remain = SPAWN_LOAD_TIMEOUT_MS.saturating_sub(wave_start.elapsed().as_millis() as u64);
            let _ = wait_webview_loaded(&active, remain);
            if let Some(ck) = checkpoint.as_mut() { ck.next_index = wi + 1; ck.in_flight = None; ck.opened += 1; ck.updated_at = now_secs(); let _ = save_spawn_checkpoint(&handle, ck); }
            boot_tick(&handle, &label);
        }
        // Fase backfill: despertar confirmados previos uno por uno
        // en orden original (sin sospechosos ni suspendidos por
        // cap/usuario: esos los despierta su propio flujo).
        if !plan.backfill.is_empty() {
            if let Some(ck) = checkpoint.as_mut() {
                ck.phase = "backfill".to_string();
                ck.in_flight = None;
                ck.updated_at = now_secs();
                let _ = save_spawn_checkpoint(&handle, ck);
            }
            for (pos, i) in plan.backfill.iter().enumerate() {
                let Some(tab) = tabs.get(*i) else { continue };
                if tab.suspended {
                    continue;
                }
                if let Some(ck) = checkpoint.as_mut() {
                    ck.in_flight = Some(*i);
                    ck.backfill_next = pos;
                    ck.updated_at = now_secs();
                    if let Err(e) = save_spawn_checkpoint(&handle, ck) {
                        hub_log(&handle, &format!("spawn checkpoint no guardado: {e}"));
                    }
                }
                wake_one_queued(&handle, &label, tab, total);
                boot_tick(&handle, &label);
                if let Some(ck) = checkpoint.as_mut() {
                    ck.in_flight = None;
                    ck.backfill_next = pos + 1;
                    ck.opened += 1;
                    ck.updated_at = now_secs();
                    if let Err(e) = save_spawn_checkpoint(&handle, ck) {
                        hub_log(&handle, &format!("spawn checkpoint no guardado: {e}"));
                    }
                }
            }
        }
        // Tanda completa: checkpoint fuera. El siguiente arranque
        // limpio intenta todos de nuevo, sospechoso incluido.
        if conservative {
            clear_spawn_checkpoint(&handle, &label);
            hub_log(
                &handle,
                &format!("spawn completo ventana={label} total={total}"),
            );
        }
        spawn_active().fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
        schedule_relayout(&handle, &label);
    });
}

/// Puntaje de una ventana para elegir el grupo correcto en
/// restore/recovery (bug v0.16): contenedores + nombrados (un
/// nombrado vale doble). Grupo de 28 (aunque sin nombre: 28) le
/// gana a la ventana separada de 7 nombrados (14); 25 bots
/// nombrados (50) le ganan a 26 sin nombre (26, incidente
/// 2026-12-23). La última enfocada/cerrada NO entra en la cuenta.
fn window_score(win: &WindowState) -> usize {
    win.tabs.len() + win.tabs.iter().filter(|t| tab_is_named(t)).count()
}

/// Grupo correcto a mostrar/sugerir: mayor puntaje entre ventanas
/// con contenedores; desempate por conteo, foco reciente e índice.
/// Nunca "la última separada".
fn suggested_window_label(state: &AppState) -> Option<String> {
    state
        .windows
        .iter()
        .filter(|w| !w.tabs.is_empty())
        .max_by_key(|w| (window_score(w), w.tabs.len(), w.last_focused_at, w.index))
        .map(|w| w.label.clone())
}

/// Ventana a abrir al arrancar (v0.18, reporte Damian v0.17:
/// abrió como 40 ventanas): UNA sola ventana, el grupo correcto
/// sugerido (29) por puntaje. El merge v0.16 de todas las was_open
/// acumuladas abría decenas de ventanas y la lista enorme tardaba
/// minutos. Las demás ventanas/grupos quedan guardados intactos
/// (tabs, sesiones, was_open) y se abren a demanda desde
/// Grupos/recovery; cerrar fuera de orden sigue sin pisarlas.
/// Sin contenedores en ninguna: main.
fn startup_window_labels(state: &AppState) -> Vec<String> {
    match suggested_window_label(state) {
        Some(label) => vec![label],
        None => vec!["main".to_string()],
    }
}

/// Cerrar UNA ventana (bug v0.16): solo apaga el was_open de ESA
/// ventana; las demás ventanas/grupos quedan byte a byte intactos
/// (tabs, conteo, estado). Si es la última ventana de
/// contenedores abierta, es salida de la app: la sesión se
/// preserva tal cual para el merge al reabrir. Paneles, popups y
/// ventanas solo no cuentan como sesión. Devuelve si cambió algo.
fn close_window_in_state(state: &mut AppState, label: &str, other_open: &[String]) -> bool {
    if label.starts_with("panel-") || label.starts_with("popup-") || label.starts_with("solo-") {
        return false;
    }
    let others: Vec<&String> = other_open
        .iter()
        .filter(|l| {
            l.as_str() != label
                && !l.starts_with("panel-")
                && !l.starts_with("popup-")
                && !l.starts_with("solo-")
        })
        .collect();
    if others.is_empty() {
        return false; // última abierta = salir; sesión intacta
    }
    let mut changed = false;
    if let Some(win) = state.windows.iter_mut().find(|w| w.label == label) {
        if win.was_open {
            win.was_open = false;
            changed = true;
        }
    }
    if changed && state.last_window_label == label {
        // La cerrada ya no manda: el foco pasa al grupo correcto
        // entre las que siguen abiertas, no a "la última".
        state.last_window_label = state
            .windows
            .iter()
            .filter(|w| w.was_open && !w.tabs.is_empty())
            .max_by_key(|w| (window_score(w), w.tabs.len(), w.last_focused_at, w.index))
            .map(|w| w.label.clone())
            .unwrap_or_default();
    }
    changed
}

/// Recuperación tras crash (incidente 2026-12-23): al reabrir tras
/// una salida no limpia, el frontend muestra un selector de ventanas
/// guardadas con conteo de contenedores en vez de abrir la última en
/// silencio (Damian vio "solo 6" porque la última era Soporte Tona,
/// 26 contenedores sin nombre; sus 25 bots vivían en otra ventana).
/// También avisa si la ventana restaurada es mayormente contenedores
/// sin nombre/cuenta habiendo otra con bots nombrados.
#[derive(Clone, Serialize)]
struct SavedWindowInfo {
    label: String,
    title: String,
    tabs: usize,
    named: usize,
    unnamed: usize,
    /// Estaba abierta en la sesión (merge al restaurar). Las
    /// cerradas a mano siguen listadas con su conteo real.
    was_open: bool,
}

#[derive(Clone, Serialize)]
struct StartupRecovery {
    unclean_exit: bool,
    safe_mode: bool,
    restored_label: String,
    warning: Option<String>,
    suggested_label: Option<String>,
    windows: Vec<SavedWindowInfo>,
    /// Conteo REAL total: suma de todas las ventanas guardadas,
    /// no el de la última ventana separada.
    total_tabs: usize,
}

fn tab_is_named(tab: &TabInfo) -> bool {
    !tab.name.trim().is_empty() || !tab.account.trim().is_empty()
}

fn build_startup_recovery(
    state: &AppState,
    restored_label: &str,
    unclean_exit: bool,
    safe_mode: bool,
) -> StartupRecovery {
    let windows: Vec<SavedWindowInfo> = state
        .windows
        .iter()
        .filter(|w| !w.tabs.is_empty() || w.label == "main")
        .map(|w| {
            let named = w.tabs.iter().filter(|t| tab_is_named(t)).count();
            SavedWindowInfo {
                label: w.label.clone(),
                title: if w.title.trim().is_empty() {
                    window_title(w)
                } else {
                    w.title.clone()
                },
                tabs: w.tabs.len(),
                named,
                unnamed: w.tabs.len() - named,
                was_open: w.was_open,
            }
        })
        .collect();
    let restored = windows.iter().find(|w| w.label == restored_label);
    // Recovery elige el grupo correcto (28/29) por puntaje, nunca
    // la última ventana separada (7) que quedó enfocada al cerrar
    // fuera de orden (bug v0.16).
    let suggested_label = suggested_window_label(state);
    let suggested = suggested_label
        .as_ref()
        .and_then(|label| windows.iter().find(|w| &w.label == label));
    let warning = match (restored, suggested) {
        (Some(r), Some(best))
            if best.label != r.label
                && (best.tabs > r.tabs
                    || (r.tabs >= 4 && r.unnamed * 2 > r.tabs && best.named > r.named)) =>
        {
            Some(format!(
                "La ventana restaurada ({}) trae {} contenedores. Tus bots están en {} ({} contenedores, {} con nombre). Nada se borró.",
                r.title, r.tabs, best.title, best.tabs, best.named
            ))
        }
        _ => None,
    };
    let total_tabs = windows.iter().map(|w| w.tabs).sum();
    StartupRecovery {
        unclean_exit,
        safe_mode,
        restored_label: restored_label.to_string(),
        warning,
        suggested_label,
        windows,
        total_tabs,
    }
}

fn startup_recovery() -> &'static Mutex<Option<StartupRecovery>> {
    use std::sync::OnceLock;
    static RECOVERY: OnceLock<Mutex<Option<StartupRecovery>>> = OnceLock::new();
    RECOVERY.get_or_init(|| Mutex::new(None))
}

/// Compuerta de recuperación (2026-12-26, 29 contenedores encimados):
/// si el selector va a salir, NINGÚN webview de arranque se crea
/// antes de que Damian elija. Antes el setup hacía spawn de la
/// ventana restaurada y el frontend esperaba a que el boot
/// terminara para mostrar el modal: los 29 ya habían cargado atrás.
/// El spawn retenido (y el wake lazy) se libera solo al resolver.
fn recovery_gate_needed(recovery: &StartupRecovery) -> bool {
    (recovery.unclean_exit || recovery.warning.is_some()) && !recovery.windows.is_empty()
}

/// Elegir otra ventana NO carga la restaurada retenida; quedarse
/// (o elegir la misma) sí la restaura staggered con checkpoint.
fn recovery_choice_spawns_held(choice: Option<&str>, restored_label: &str) -> bool {
    choice.map(|c| c == restored_label).unwrap_or(true)
}

struct PendingStartup {
    restored_label: String,
    held: Vec<(String, u64)>,
    wake_queue: Vec<(String, String, String)>,
}

fn pending_startup() -> &'static Mutex<Option<PendingStartup>> {
    use std::sync::OnceLock;
    static PENDING: OnceLock<Mutex<Option<PendingStartup>>> = OnceLock::new();
    PENDING.get_or_init(|| Mutex::new(None))
}

/// v0.18 carga progresiva COMPLETA (captura Damian 29 suspendidos
/// con spinner): los primeros `cap` cargan real al abrir aunque
/// vinieran guardados suspendidos, y TODOS los demás entran a la
/// cola de wake en orden, también los que ya venían suspendidos.
/// Antes la cola solo incluía los recién suspendidos por el cap;
/// como el wake persistía suspended=true, al siguiente arranque
/// esos 23 nunca se encolaban y quedaban en spinner hasta
/// reanudarlos a mano uno por uno. La suspensión manual dentro de
/// la sesión sigue existiendo; al reabrir la ventana, carga sola.
fn queue_progressive_wake(
    win_label: &str,
    tabs: &mut [TabInfo],
    cap: usize,
) -> Vec<(String, String, String)> {
    let mut queue = Vec::new();
    for (i, tab) in tabs.iter_mut().enumerate() {
        if i < cap {
            tab.suspended = false;
        } else {
            tab.suspended = true;
            queue.push((win_label.to_string(), tab.label.clone(), tab.url.clone()));
        }
    }
    queue
}

/// Despertar lazy post-arranque (extraído del setup para poder
/// retenerlo tras la compuerta de recuperación): espera a que el
/// spawn estabilice y despierta uno por uno por la cola global.
fn launch_wake_queue(app: &AppHandle, wake_queue: Vec<(String, String, String)>) {
    if wake_queue.is_empty() {
        return;
    }
    hub_log(app, &format!("lazy startup: {} pestañas se despiertan gradual", wake_queue.len()));
    let wake_app = app.clone();
    std::thread::spawn(move || {
        // v0.19: wake arranca en cuanto los visibles cargaron
        // (boot gate inactivo), sin esperar a que nazcan los 23
        // placeholders dormidos. La compuerta global serializa
        // contra spawn; si un placeholder aún no existe, se
        // reintenta ese contenedor (abajo), nunca se marca
        // despierto sin navegar.
        let wait_start = std::time::Instant::now();
        while spawn_active().load(std::sync::atomic::Ordering::SeqCst) > 0
            && boot_gate_state(&wake_queue[0].0).0
            && wait_start.elapsed() < std::time::Duration::from_secs(15 * 60)
        {
            std::thread::sleep(std::time::Duration::from_millis(500));
        }
        std::thread::sleep(std::time::Duration::from_millis(800));
        let total_wake = wake_queue.len();
        for (wake_i, (win_label, tab_label, url)) in wake_queue.into_iter().enumerate() {
          for _attempt in 0..40 {
            let tab_snapshot = {
                let state = wake_app.state::<Mutex<AppState>>();
                state.lock().ok().and_then(|guard| {
                    guard
                        .windows
                        .iter()
                        .find(|w| w.label == win_label)
                        .and_then(|w| w.tabs.iter().find(|t| t.label == tab_label).cloned())
                })
            };
            let Some(mut tab) = tab_snapshot else { break };
            if !tab.suspended {
                break;
            }
            if wake_app.get_webview(&tab.active_label()).is_none() {
                // Placeholder aún naciendo: esperar y reintentar,
                // sin marcar despierto (antes quedaba blank para siempre).
                std::thread::sleep(std::time::Duration::from_millis(400));
                continue;
            }
            tab.suspended = false;
            let wake_url = tab
                .all_inners()
                .into_iter()
                .find(|(_, label, _)| label == &tab.active_label())
                .map(|(_, _, u)| u)
                .unwrap_or_else(|| url.clone());
            let _gate = acquire_heavy(&wake_app, "wake", &tab_label);
            log_last_op(&wake_app, "wake", &tab_label);
            let h = wake_app.clone();
            let wl = win_label.clone();
            let tl = tab_label.clone();
            let active_label = tab.active_label();
            let nav_label = active_label.clone();
            let nav_url = wake_url.clone();
            clear_webview_loaded(&active_label);
            let _ = wake_app.run_on_main_thread(move || {
                if let Ok(mut guard) = h.state::<Mutex<AppState>>().lock() {
                    if let Some(win) = guard.windows.iter_mut().find(|w| w.label == wl) {
                        if let Some(tab) = win.tabs.iter_mut().find(|t| t.label == tl) {
                            tab.suspended = false;
                        }
                    }
                }
                if let Some(wv) = h.get_webview(&nav_label) {
                    if let Ok(target) = normalize_url(&nav_url) {
                        let _ = wv.navigate(target);
                    }
                }
                if wake_i % 6 == 5 || wake_i + 1 == total_wake {
                    persist(&h);
                }
            });
            let loaded = wait_webview_loaded(&active_label, 1_500);
            if !loaded {
                hub_log(&wake_app, &format!("wake sigue cargando en fondo contenedor={tab_label}"));
            }
            // Visible dentro de su celda en cuanto cargó: relayout
            // clip-eado y estado claro en la lista/sidebar.
            schedule_relayout(&wake_app, &win_label);
            hub_log(
                &wake_app,
                &format!(
                    "carga progresiva {}/{} contenedor={} cargado={}",
                    wake_i + 1,
                    total_wake,
                    tab_label,
                    loaded
                ),
            );
            drop(_gate);
            boot_tick(&wake_app, &win_label);
            std::thread::sleep(std::time::Duration::from_millis(80));
            break;
          }
        }
    });
}

/// El frontend de la ventana restaurada pide esto al arrancar; si
/// hubo salida no limpia o aviso de ventana sin nombres, muestra el
/// selector. Al cerrarlo llama dismiss para no repetirlo.
#[tauri::command]
async fn get_startup_recovery() -> Option<StartupRecovery> {
    startup_recovery().lock().ok().and_then(|g| g.clone())
}

#[tauri::command]
async fn dismiss_startup_recovery() {
    if let Ok(mut guard) = startup_recovery().lock() {
        *guard = None;
    }
}

/// Damian eligió en el selector: recién aquí se crea webview alguno.
/// Quedarse/elegir la restaurada libera el spawn retenido staggered
/// one by one con su checkpoint existente + wake lazy. Elegir otra
/// abre esa (staggered/checkpoint igual) y la restaurada retenida
/// NO carga: queda guardada dormida. Idempotente: el pending se
/// toma una sola vez, doble clic no duplica spawn.
#[tauri::command]
async fn resolve_startup_recovery(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    choice_label: Option<String>,
) -> Result<String, String> {
    let pending = pending_startup()
        .lock()
        .map_err(|_| "Estado bloqueado.".to_string())?
        .take();
    if let Ok(mut guard) = startup_recovery().lock() {
        *guard = None;
    }
    let Some(pending) = pending else {
        // Sin compuerta (ya resuelto o arranque limpio): si pidieron
        // otra ventana, abrirla normal; quedarse no hace nada.
        return match choice_label {
            Some(label) => open_saved_window_inner(&app, &state, &label),
            None => Ok(String::new()),
        };
    };
    if recovery_choice_spawns_held(choice_label.as_deref(), &pending.restored_label) {
        let held_windows: Vec<WindowState> = {
            let guard = state.lock().map_err(|_| "Estado bloqueado.".to_string())?;
            pending
                .held
                .iter()
                .filter_map(|(label, _)| guard.windows.iter().find(|w| &w.label == label).cloned())
                .collect()
        };
        hub_log(
            &app,
            &format!(
                "recovery resuelto: restaura retenidas {:?} staggered con checkpoint",
                pending.held.iter().map(|(l, _)| l.as_str()).collect::<Vec<_>>()
            ),
        );
        for win in &held_windows {
            spawn_tabs_staggered(&app, &win.label, &win.tabs, win.index);
        }
        launch_wake_queue(&app, pending.wake_queue);
        Ok(pending.restored_label)
    } else {
        let label = choice_label.unwrap_or_default();
        hub_log(
            &app,
            &format!(
                "recovery resuelto: abre {label}; retenida {} no carga",
                pending.restored_label
            ),
        );
        open_saved_window_inner(&app, &state, &label)
    }
}

fn window_title(win: &WindowState) -> String {
    if win.title.is_empty() {
        if win.label == "main" {
            "Muse Hub".to_string()
        } else if win.label.starts_with("solo-") {
            format!("Muse Hub — Contenedor {}", win.index)
        } else {
            format!("Muse Hub — Grupo {}", win.index)
        }
    } else {
        format!("Muse Hub — {}", win.title)
    }
}

/// Foco de una ventana (v0.7.9, bug v0.16): marca SOLO esa
/// ventana como abierta/enfocada ahora. No toca el estado de
/// ninguna otra ni decide el restore: enfocar/cerrar la ventana
/// separada de 7 ya no tapa al grupo de 28/29. Paneles no cuentan.
fn mark_last_window(app: &AppHandle, label: &str) {
    if label.starts_with("panel-") || label.starts_with("popup-") {
        return;
    }
    let changed = {
        let state = app.state::<Mutex<AppState>>();
        let Ok(mut guard) = state.lock() else { return };
        let now = now_secs();
        let mut changed = guard.last_window_label != label;
        guard.last_window_label = label.to_string();
        if let Some(win) = guard.windows.iter_mut().find(|w| w.label == label) {
            if !win.was_open {
                win.was_open = true;
                changed = true;
            }
            if win.last_focused_at != now {
                win.last_focused_at = now;
                // El foco por segundo no amerita persistir solo:
                // se guarda con el próximo persist o si cambió algo más.
            }
        } else {
            return;
        }
        changed
    };
    if changed {
        persist(app);
    }
}

/// Cierre de una ventana de contenedores (bug v0.16): apaga solo
/// su was_open si quedan otras abiertas; si es la última, es la
/// salida de la app y la sesión completa se preserva para el
/// merge al reabrir. Ninguna otra ventana se sobrescribe/borra.
fn note_window_closed(app: &AppHandle, label: &str) {
    let other_open: Vec<String> = app.windows().keys().cloned().collect();
    let changed = {
        let state = app.state::<Mutex<AppState>>();
        let Ok(mut guard) = state.lock() else { return };
        close_window_in_state(&mut guard, label, &other_open)
    };
    if changed {
        hub_log(app, &format!("ventana cerrada {label}: solo su estado se apaga, las demás intactas"));
        persist(app);
    }
}

fn watch_resize(app: &AppHandle, window_label: &str) {
    // Sin duplicar handlers si la ventana se reabre (v0.7.9).
    {
        use std::sync::OnceLock;
        static WATCHED: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
        let watched = WATCHED.get_or_init(|| Mutex::new(HashSet::new()));
        let Ok(mut guard) = watched.lock() else {
            return;
        };
        if !guard.insert(window_label.to_string()) {
            return;
        }
    }
    if let Some(window) = app.get_window(window_label) {
        let handle = app.clone();
        let label = window_label.to_string();
        window.on_window_event(move |event| match event {
            // v0.9.10: Resized ya NO invalida toda la caché ni hace
            // relayout por evento; debounce hasta asentarse. Solo un
            // cambio de escala (otro monitor) invalida la caché.
            WindowEvent::Resized(_) => {
                schedule_relayout_after_resize(&handle, &label);
            }
            WindowEvent::ScaleFactorChanged { .. } => {
                invalidate_layout_cache(None);
                schedule_relayout_after_resize(&handle, &label);
            }
            // Mover la ventana no necesita relayout, pero pausa la
            // cola de spawn mientras Damian la está moviendo.
            WindowEvent::Moved(_) => {
                note_window_motion(&label);
            }
            WindowEvent::Focused(true) => {
                mark_last_window(&handle, &label);
            }
            // Bug v0.16: cerrar esta ventana solo apaga SU estado;
            // las demás ventanas/grupos no se pisan ni se borran.
            WindowEvent::CloseRequested { .. } => {
                note_window_closed(&handle, &label);
            }
            _ => {}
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
            let mut tab = TabInfo::new(slot, tab_label(&win.label, slot), url.to_string());
            tab.position = win.tabs.len() as u64 + 1;
            // Pestaña nueva en ventana de grupo nace en ese grupo.
            tab.group_id = win.group_id.clone();
            win.tabs.push(tab.clone());
            jobs.push(tab);
        }
        normalize_positions(&mut win.tabs);
        (jobs, win.index)
    })?;
    if jobs.is_empty() {
        return Err(format!(
            "Ya llegaste al límite de {MAX_TABS} pestañas en esta ventana."
        ));
    }
    let opened = jobs.len() as u32;
    spawn_tabs_staggered(&app, &window_label, &jobs, index);
    record_history_app(&app, url.as_str(), "", "Pestaña nueva", &window_label);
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
    record_history_app(&app, url.as_str(), "", "Grupo nuevo", &label);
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
        let source = guard
            .windows
            .iter()
            .find(|w| w.label == source_window_label)
            .ok_or_else(|| "Esa ventana ya no existe.".to_string())?;
        (
            format!("grupo-{}", guard.next_group),
            guard.next_group,
            source.index,
        )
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
        if let Some(source) = guard
            .windows
            .iter_mut()
            .find(|w| w.label == source_window_label)
        {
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
                if labels.contains(f) {
                    source.focused_label = None;
                }
            }
        }
        // Cerrar también las tabs internas viejas (v0.6.19).
        let moved_labels: Vec<String> = moved
            .iter()
            .flat_map(|t| t.all_inners().into_iter().map(|(_, l, _)| l))
            .collect();
        let mut win = WindowState::new(&label, index);
        let mut jobs = Vec::new();
        for (i, old) in moved.into_iter().enumerate() {
            let slot = i as u64 + 1;
            let (p_index, p_slot) = old.effective_profile(source_index);
            let tab = TabInfo {
                slot,
                position: slot,
                label: tab_label(&label, slot),
                zoom: old.zoom,
                url: old.url,
                profile_index: p_index,
                profile_slot: p_slot,
                name: old.name,
                account: old.account,
                avatar_url: old.avatar_url,
                avatar_manual: old.avatar_manual,
                tag: old.tag,
                group_id: old.group_id,
                color: old.color,
                muted: old.muted,
                suspended: old.suspended,
                inner_tabs: old.inner_tabs,
                inner_active: old.inner_active,
                inner_next: old.inner_next,
                notes: old.notes,
            };
            win.tabs.push(tab.clone());
            jobs.push(tab);
        }
        let extra = if jobs.is_empty() {
            count.clamp(1, MAX_TABS as u32)
        } else {
            count.min(MAX_TABS as u32)
        };
        for _ in 0..extra {
            if win.tabs.len() >= MAX_TABS {
                break;
            }
            let Some(slot) = win.free_slot() else { break };
            let tab = TabInfo::new(slot, tab_label(&label, slot), url.to_string());
            win.tabs.push(tab.clone());
            jobs.push(tab);
        }
        normalize_positions(&mut win.tabs);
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
    // v0.7.3: grupo independiente desde un contenedor en ventana
    // solo: si la solo quedó vacía, se borra su estado y se cierra.
    if source_window_label.starts_with("solo-") {
        let empty = {
            let mut guard = state.lock().map_err(|_| "Estado bloqueado.".to_string())?;
            let empty = guard
                .windows
                .iter()
                .any(|w| w.label == source_window_label && w.tabs.is_empty());
            if empty {
                guard.windows.retain(|w| w.label != source_window_label);
            }
            empty
        };
        if empty {
            persist(&app);
            let solo = source_window_label.clone();
            let _ = on_main(&app, move |app| {
                if let Some(window) = app.get_window(&solo) {
                    let _ = window.close();
                }
            });
        }
    }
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

/// Reorganizar (v0.6.16): drag o número editable. Solo cambia
/// position; slot/label/perfil (sesión) quedan intactos.
#[tauri::command]
async fn move_tab(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    window_label: String,
    label: String,
    to_position: u64,
) -> Result<u64, String> {
    let pos = with_window(&state, &window_label, |win| {
        move_tab_in_vec(&mut win.tabs, &label, to_position)
    })?
    .ok_or_else(|| "Esa pestaña ya no existe.".to_string())?;
    schedule_relayout(&app, &window_label);
    persist(&app);
    Ok(pos)
}

/// Búsqueda temporal (v0.6.16): labels coincidentes van al frente
/// (primera coincidencia = primer recuadro) mientras dura la
/// búsqueda. Lista vacía = terminó: cada una vuelve a su lugar.
#[tauri::command]
async fn set_search_preview(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    window_label: String,
    labels: Vec<String>,
) -> Result<(), String> {
    with_window(&state, &window_label, |win| {
        let valid: Vec<String> = labels
            .into_iter()
            .filter(|l| win.tabs.iter().any(|t| &t.label == l))
            .take(MAX_TABS)
            .collect();
        win.search_preview_labels = valid;
        if !win.search_preview_labels.is_empty() {
            win.scroll_y = 0.0;
        }
    })?;
    schedule_relayout(&app, &window_label);
    Ok(())
}

#[tauri::command]
async fn close_tab(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    window_label: String,
    label: String,
) -> Result<(), String> {
    let (inner_labels, removed, win_index, win_title) =
        with_window(&state, &window_label, |win| {
            let labels: Vec<String> = win
                .tabs
                .iter()
                .filter(|t| t.label == label)
                .flat_map(|t| t.all_inners().into_iter().map(|(_, l, _)| l))
                .collect();
            let removed = win.tabs.iter().find(|t| t.label == label).cloned();
            win.tabs.retain(|t| t.label != label);
            normalize_positions(&mut win.tabs);
            win.search_preview_labels.retain(|l| l != &label);
            if win.focused_label.as_deref() == Some(label.as_str()) {
                win.focused_label = None;
            }
            (labels, removed, win.index, win.title.clone())
        })?;
    // v0.7.7: queda recuperable en Herramientas → Historial.
    if let Some(tab) = removed {
        if let Ok(mut guard) = state.lock() {
            guard.record_closed(&window_label, win_index, &win_title, "", tab);
        }
    }
    on_main(&app, move |app| {
        for l in &inner_labels {
            invalidate_layout_cache(Some(l));
            if let Some(webview) = app.get_webview(l) {
                let _ = webview.close();
            }
        }
    })?;
    schedule_relayout(&app, &window_label);
    persist(&app);
    Ok(())
}

/// Abrir tab interna en un contenedor (v0.6.19): webview nuevo con
/// el MISMO perfil del contenedor (misma sesión/cookies), queda
/// activa. Máximo 10 tabs por contenedor (principal + 9).
#[tauri::command]
async fn open_inner_tab(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    window_label: String,
    label: String,
    url: Option<String>,
) -> Result<u64, String> {
    let (tab, index, id, url_text) = with_window(&state, &window_label, |win| {
        let tab = win
            .tabs
            .iter_mut()
            .find(|t| t.label == label)
            .ok_or_else(|| "Ese contenedor ya no existe.".to_string())?;
        if tab.inner_tabs.len() >= 9 {
            return Err("Máximo 10 tabs por contenedor.".to_string());
        }
        let url_text = match url.as_deref().map(str::trim).filter(|u| !u.is_empty()) {
            Some(u) => normalize_url(u)?.to_string(),
            None => tab.url.clone(),
        };
        let id = tab.inner_next.max(1);
        tab.inner_next = id + 1;
        tab.inner_tabs.push(InnerTabInfo {
            id,
            url: url_text.clone(),
        });
        tab.inner_active = id;
        Ok::<_, String>((tab.clone(), win.index, id, url_text))
    })??;
    record_history_app(
        &app,
        &url_text,
        &tab_display_name(&tab),
        "Tab interna",
        &window_label,
    );
    let inner_label = tab.inner_label(id);
    let (p_index, p_slot) = tab.effective_profile(index);
    let profile = profile_id(p_index, p_slot);
    let win_label = window_label.clone();
    on_main(&app, move |app| {
        if let Some(window) = app.get_window(&win_label) {
            spawn_one_webview(
                &app,
                &window,
                &win_label,
                &inner_label,
                &url_text,
                profile,
                tab.zoom,
                tab.muted,
                tab.suspended,
            );
        }
        relayout(&app, &win_label);
    })?;
    persist(&app);
    Ok(id)
}

/// Cambiar la tab interna activa de un contenedor (v0.6.19).
#[tauri::command]
async fn select_inner_tab(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    window_label: String,
    label: String,
    id: u64,
) -> Result<(), String> {
    with_window(&state, &window_label, |win| {
        let tab = win
            .tabs
            .iter_mut()
            .find(|t| t.label == label)
            .ok_or_else(|| "Ese contenedor ya no existe.".to_string())?;
        if id != 0 && !tab.inner_tabs.iter().any(|t| t.id == id) {
            return Err("Esa tab ya no existe.".to_string());
        }
        tab.inner_active = id;
        Ok::<(), String>(())
    })??;
    // v0.8.5: si nació dormida (about:blank), carga su URL ahora.
    {
        let state2 = app.state::<Mutex<AppState>>();
        let target = state2.lock().ok().and_then(|guard| {
            guard
                .windows
                .iter()
                .find(|w| w.label == window_label)
                .and_then(|w| w.tabs.iter().find(|t| t.label == label))
                .map(|t| {
                    let url = if id == 0 {
                        t.url.clone()
                    } else {
                        t.inner_tabs
                            .iter()
                            .find(|i| i.id == id)
                            .map(|i| i.url.clone())
                            .unwrap_or_else(|| t.url.clone())
                    };
                    (t.clone(), t.inner_label(id), url)
                })
        });
        if let Some((tab, inner_label, url)) = target {
            let win_label = window_label.clone();
            let _ = on_main(&app, move |app| {
                // 2026-12-26: las internas ya no nacen en el spawn
                // (solo el webview activo); al seleccionar una que
                // aún no existe se crea aquí, mismo perfil/sesión.
                if app.get_webview(&inner_label).is_none() {
                    if let Some(window) = app.get_window(&win_label) {
                        let win_index = {
                            let state = app.state::<Mutex<AppState>>();
                            state
                                .lock()
                                .ok()
                                .and_then(|g| {
                                    g.windows
                                        .iter()
                                        .find(|w| w.label == win_label)
                                        .map(|w| w.index)
                                })
                                .unwrap_or(1)
                        };
                        let (p_index, p_slot) = tab.effective_profile(win_index);
                        spawn_one_webview(
                            &app,
                            &window,
                            &win_label,
                            &inner_label,
                            &url,
                            profile_id(p_index, p_slot),
                            tab.zoom,
                            tab.muted,
                            tab.suspended,
                        );
                    }
                    return;
                }
                if let Some(wv) = app.get_webview(&inner_label) {
                    let blank = wv
                        .url()
                        .map(|u| u.as_str() == "about:blank")
                        .unwrap_or(false);
                    if blank {
                        if let Ok(parsed) = normalize_url(&url) {
                            let _ = wv.navigate(parsed);
                        }
                    }
                }
            });
        }
    }
    schedule_relayout(&app, &window_label);
    persist(&app);
    Ok(())
}

/// Cerrar una tab interna extra (v0.6.19); la principal no se cierra
/// por aquí (eso es cerrar el contenedor). La sesión no se borra.
#[tauri::command]
async fn close_inner_tab(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    window_label: String,
    label: String,
    id: u64,
) -> Result<(), String> {
    if id == 0 {
        return Err("La tab principal se cierra con el contenedor.".to_string());
    }
    let (inner_label, snapshot, win_index, win_title) =
        with_window(&state, &window_label, |win| {
            let win_index = win.index;
            let win_title = win.title.clone();
            let tab = win
                .tabs
                .iter_mut()
                .find(|t| t.label == label)
                .ok_or_else(|| "Ese contenedor ya no existe.".to_string())?;
            let inner_label = tab.inner_label(id);
            let closed_inner = tab.inner_tabs.iter().find(|t| t.id == id).cloned();
            tab.inner_tabs.retain(|t| t.id != id);
            if tab.inner_active == id {
                tab.inner_active = 0;
            }
            // Snapshot restaurable: mismo contenedor, solo esa interna.
            let snapshot = closed_inner.map(|inner| {
                let mut snap = tab.clone();
                snap.url = inner.url.clone();
                snap.inner_tabs = vec![inner];
                snap.inner_active = id;
                snap
            });
            Ok::<_, String>((inner_label, snapshot, win_index, win_title))
        })??;
    if let Some(tab) = snapshot {
        if let Ok(mut guard) = state.lock() {
            guard.record_closed(&window_label, win_index, &win_title, &label, tab);
        }
    }
    on_main(&app, move |app| {
        invalidate_layout_cache(Some(&inner_label));
        if let Some(wv) = app.get_webview(&inner_label) {
            let _ = wv.close();
        }
    })?;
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
        let webview = app
            .get_webview(&label)
            .ok_or_else(|| "Esa pestaña ya no existe.".to_string())?;
        webview
            .clear_all_browsing_data()
            .map_err(|e| format!("No se pudieron borrar los datos: {e}"))?;
        let _ = webview.reload();
        Ok::<(), String>(())
    })?
}

#[tauri::command]
async fn set_tab_zoom(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    window_label: String,
    label: String,
    zoom: f64,
) -> Result<f64, String> {
    let zoom = zoom.clamp(MIN_ZOOM, MAX_ZOOM);
    // Zoom a todas las tabs internas del contenedor (v0.6.19).
    let labels: Vec<String> = with_window(&state, &window_label, |win| {
        win.tabs
            .iter()
            .filter(|t| t.label == label)
            .flat_map(|t| t.all_inners().into_iter().map(|(_, l, _)| l))
            .collect()
    })?;
    if labels.is_empty() {
        return Err("Esa pestaña ya no existe.".to_string());
    }
    on_main(&app, move |app| {
        for l in &labels {
            if let Some(wv) = app.get_webview(l) {
                let _ = wv.set_zoom(zoom);
            }
        }
    })?;
    let _ = with_window(&state, &window_label, |win| {
        if let Some(tab) = win.tabs.iter_mut().find(|t| t.label == label) {
            tab.zoom = zoom;
        }
    });
    persist(&app);
    Ok(zoom)
}

/// Zoom general (v0.7.2): nuevo zoom de un contenedor al moverlos
/// todos. Con `absolute` todos quedan en ese valor (reset a 100%);
/// sin él, cada uno se mueve `delta` conservando su diferencia.
/// Redondeo a décimas para que 0.1+0.1 no deje 90.0000001%.
fn zoomed(current: f64, delta: f64, absolute: Option<f64>) -> f64 {
    let next = absolute.unwrap_or(current + delta);
    ((next * 10.0).round() / 10.0).clamp(MIN_ZOOM, MAX_ZOOM)
}

#[tauri::command]
async fn set_all_tabs_zoom(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    window_label: String,
    delta: f64,
    zoom: Option<f64>,
) -> Result<usize, String> {
    // Todos los contenedores de ESTA ventana (aunque el filtro de
    // grupo oculte algunos: su sesión/zoom guardado también se mueve,
    // y al reaparecer ya va con el zoom nuevo). Suspendidos sin
    // webview: solo se guarda y se aplica al despertar (spawn).
    let targets: Vec<(String, f64)> = with_window(&state, &window_label, |win| {
        let mut out = Vec::new();
        for tab in win.tabs.iter_mut() {
            tab.zoom = zoomed(tab.zoom, delta, zoom);
            for (_, inner_label, _) in tab.all_inners() {
                out.push((inner_label, tab.zoom));
            }
        }
        out
    })?;
    let count = with_window(&state, &window_label, |win| win.tabs.len()).unwrap_or(0);
    {
        // v0.9.11 zoom-all coalescido y escalonado (5 por turno),
        // nunca 25-50 set_zoom síncronos por clic rápido.
        let handle = app.clone();
        enqueue_heavy(&format!("zoom-all:{window_label}"), move || {
            for chunk in targets.chunks(5) {
                let chunk: Vec<(String,f64)> = chunk.to_vec();
                let _ = on_main(&handle, move |app| {
                    for (label, z) in &chunk {
                        if let Some(wv) = app.get_webview(label) { let _ = wv.set_zoom(*z); }
                    }
                });
                std::thread::sleep(std::time::Duration::from_millis(60));
            }
        });
    }
    persist(&app);
    Ok(count)
}

#[tauri::command]
async fn close_all(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    window_label: String,
) -> Result<u32, String> {
    // Cierre explícito confirmado en UI (2 clics): este vacío sí persiste.
    explicit_empty_close().store(true, std::sync::atomic::Ordering::SeqCst);
    let (tabs, win_index, win_title) = with_window(&state, &window_label, |win| {
        win.focused_label = None;
        win.search_preview_labels.clear();
        (std::mem::take(&mut win.tabs), win.index, win.title.clone())
    })?;
    // v0.7.7: Cerrar todas ya no pierde nada; todo queda restaurable.
    if let Ok(mut guard) = state.lock() {
        for tab in tabs.iter().rev() {
            guard.record_closed(&window_label, win_index, &win_title, "", tab.clone());
        }
    }
    let closed = on_main(&app, move |app| {
        invalidate_layout_cache(None);
        let mut closed = 0;
        for tab in &tabs {
            for (_, l, _) in tab.all_inners() {
                if let Some(webview) = app.get_webview(&l) {
                    if webview.close().is_ok() && l == tab.label {
                        closed += 1;
                    }
                }
            }
        }
        closed
    })?;
    persist(&app);
    Ok(closed)
}

#[tauri::command]
async fn set_focus(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    window_label: String,
    label: Option<String>,
) -> Result<Option<String>, String> {
    let focused = with_window(&state, &window_label, |win| {
        win.focused_label = match label {
            Some(l) if win.focused_label.as_deref() == Some(l.as_str()) => None,
            Some(l) if win.tabs.iter().any(|t| t.label == l) => Some(l),
            _ => None,
        };
        if win.focused_label.is_some() { win.cards_mode = false; }
        win.focused_label.clone()
    })?;
    schedule_relayout(&app, &window_label);
    Ok(focused)
}

#[tauri::command]
async fn set_cards_mode(app: AppHandle, state: State<'_, Mutex<AppState>>, window_label: String, enabled: bool) -> Result<bool, String> {
    let v = with_window(&state, &window_label, |win| { win.cards_mode = enabled; if enabled { win.focused_label = None; } win.cards_mode })?;
    schedule_relayout(&app, &window_label);
    Ok(v)
}
#[tauri::command]
async fn set_cards_panel(app: AppHandle, state: State<'_, Mutex<AppState>>, window_label: String, open: bool) -> Result<bool, String> {
    let v = with_window(&state, &window_label, |win| { win.cards_panel_open = open; win.cards_panel_open })?;
    schedule_relayout(&app, &window_label);
    Ok(v)
}
#[tauri::command]
async fn get_layout(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    window_label: String,
    force_url_sync: Option<bool>,
) -> Result<LayoutInfo, String> {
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
    let mut navigated: Vec<(String, String)> = Vec::new();
    // v0.9.10: tamaño real antes del lock para calcular la geometría
    // dentro del mismo lock (antes: segundo lock + clone completo de
    // la ventana con todas sus tabs en cada sondeo).
    let window_size = app.get_window(&window_label).and_then(|window| {
        match (window.inner_size(), window.scale_factor()) {
            (Ok(inner), Ok(scale)) => Some((inner.width as f64 / scale, inner.height as f64 / scale)),
            _ => None,
        }
    });
    let layout = {
        let mut guard = state.lock().map_err(|_| "Estado bloqueado.".to_string())?;
        let default_url = guard.default_url.clone();
        let restore_last_window_only = guard.restore_last_window_only;
        // v0.9.10: conteos por grupo en UNA pasada (antes: por cada
        // grupo se recorrían todas las ventanas/tabs: O(grupos×tabs)
        // en cada sondeo de layout).
        let mut group_counts: HashMap<&str, (usize, usize)> = HashMap::new();
        for w in &guard.windows {
            for t in &w.tabs {
                if !t.group_id.is_empty() {
                    let entry = group_counts.entry(t.group_id.as_str()).or_default();
                    entry.0 += 1;
                    if w.label == window_label {
                        entry.1 += 1;
                    }
                }
            }
        }
        let groups_info: Vec<BotGroupInfo> = guard
            .groups
            .iter()
            .map(|g| {
                let (total, here) = group_counts.get(g.id.as_str()).copied().unwrap_or((0, 0));
                BotGroupInfo {
                    id: g.id.clone(),
                    name: g.name.clone(),
                    color: g.color.clone(),
                    total,
                    here,
                    window_label: guard
                        .windows
                        .iter()
                        .find(|w| w.group_id == g.id)
                        .map(|w| w.label.clone())
                        .unwrap_or_default(),
                }
            })
            .collect();
        let win = guard
            .windows
            .iter_mut()
            .find(|w| w.label == window_label)
            .ok_or_else(|| "Esa ventana ya no existe.".to_string())?;
        for tab in win.tabs.iter_mut() {
            if !sync_urls {
                break;
            }
            for (id, l, _) in tab.all_inners() {
                if let Some(wv) = app.get_webview(&l) {
                    if let Ok(current) = wv.url() {
                        let current = current.to_string();
                        if current.starts_with("http://") || current.starts_with("https://") {
                            if id == 0 && current != tab.url {
                                tab.url = current.clone();
                                navigated.push((current, tab_display_name(tab)));
                                changed = true;
                            } else if let Some(inner) =
                                tab.inner_tabs.iter_mut().find(|t| t.id == id)
                            {
                                if inner.url != current {
                                    inner.url = current.clone();
                                    navigated.push((current, tab_display_name(tab)));
                                    changed = true;
                                }
                            }
                        }
                    }
                }
            }
        }
        LayoutInfo {
            tabs: win.tabs.clone(),
            focused_label: win.focused_label.clone(),
            cards_mode: win.cards_mode,
            cards_panel_open: win.cards_panel_open,
            preset: win.preset.clone(),
            columns: win.columns,
            rows: win.rows,
            capture_hidden: win.capture_hidden,
            scroll_y: win.scroll_y,
            control_bar_height: control_bar_height_win(win),
            header_height: HEADER_HEIGHT,
            gap: GAP,
            max_tabs: MAX_TABS,
            window_label: win.label.clone(),
            groups: groups_info,
            window_group_id: win.group_id.clone(),
            window_title: win.title.clone(),
            active_group_id: win.active_group_id.clone(),
            default_url,
            search_preview_labels: win.search_preview_labels.clone(),
            toolkit_collapsed: win.toolkit_collapsed,
            restore_last_window_only,
            // v0.8.1 geometría autoritativa: rects exactos de Rust.
            geometry: window_size.and_then(|(w, h)| compute_geometry(win, w, h)),
        }
    };
    // v0.7.7: cada navegación real entra al historial (dedupe por URL).
    for (url, name) in &navigated {
        record_history_app(&app, url, name, "Navegación", &window_label);
    }
    if changed {
        persist(&app);
    }
    Ok(layout)
}

#[tauri::command]
async fn set_preset(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    window_label: String,
    preset: String,
) -> Result<String, String> {
    let preset = if valid_preset(&preset) {
        preset
    } else {
        "libre".to_string()
    };
    with_window(&state, &window_label, |win| {
        win.preset = preset.clone();
        // v0.8.6: tamaño fijo manda, filas vuelven a Auto.
        if preset != "libre" {
            win.rows = 0;
        }
        win.scroll_y = 0.0;
    })?;
    schedule_relayout(&app, &window_label);
    persist(&app);
    Ok(preset)
}

#[tauri::command]
async fn set_columns(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    window_label: String,
    columns: u8,
) -> Result<u8, String> {
    let columns = if columns <= 20 { columns } else { 0 };
    with_window(&state, &window_label, |win| {
        win.columns = columns;
        win.scroll_y = 0.0;
    })?;
    schedule_relayout(&app, &window_label);
    persist(&app);
    Ok(columns)
}

/// v0.8.6 grid libre: columnas y filas con número que guste
/// (0=Auto, 1-20). Ambos puestos fuerzan Tamaño=Libre porque la
/// celda ya no puede respetar 1080x1920 etc.
#[tauri::command]
async fn set_grid(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    window_label: String,
    columns: u8,
    rows: u8,
) -> Result<(u8, u8, String), String> {
    let columns = if columns <= 20 { columns } else { 0 };
    let rows = if rows <= 20 { rows } else { 0 };
    let preset = with_window(&state, &window_label, |win| {
        win.columns = columns;
        win.rows = rows;
        win.scroll_y = 0.0;
        if columns > 0 && rows > 0 {
            win.preset = "libre".into();
        }
        win.preset.clone()
    })?;
    schedule_relayout(&app, &window_label);
    persist(&app);
    Ok((columns, rows, preset))
}

/// v0.8.7 snap puro de scroll (testeable sin ventana): fila
/// completa, clamp a [0, max encajado], NaN/infinito -> 0.
fn snap_scroll_offset(scroll_y: f64, row_h: f64, raw_max: f64, area_height: f64) -> f64 {
    if !scroll_y.is_finite() { return 0.0; }
    if row_h > 0.0 && area_height > 0.0 {
        let max_scroll = (raw_max.max(0.0) / row_h).ceil() * row_h;
        ((scroll_y.clamp(0.0, max_scroll) / row_h).round() * row_h).min(max_scroll)
    } else {
        scroll_y.max(0.0)
    }
}

#[tauri::command]
async fn set_scroll(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    window_label: String,
    scroll_y: f64,
) -> Result<f64, String> {
    // v0.7.5: encajar a fila completa con la geometría real de la
    // ventana (misma matemática que relayout/main.ts) y devolver el
    // offset aplicado: una sola fuente de verdad, sin desfase entre
    // headers HTML y webviews nativos.
    let (grid_width, area_height) = match app.get_window(&window_label) {
        Some(window) => {
            let inner = window.inner_size().map_err(|e| e.to_string())?;
            let scale = window.scale_factor().map_err(|e| e.to_string())?;
            let collapsed = {
                let guard = state.lock().map_err(|_| "Estado bloqueado.".to_string())?;
                guard
                    .windows
                    .iter()
                    .find(|w| w.label == window_label)
                    .map(|w| control_bar_height_win(w))
                    .unwrap_or(CONTROL_BAR_EXPANDED)
            };
            (
                (inner.width as f64 / scale - SIDEBAR_OPEN_W - SCROLLBAR_WIDTH).max(0.0), // v0.17 aprox sidebar; relayout exacto manda
                (inner.height as f64 / scale - collapsed).max(0.0),
            )
        }
        None => (0.0, 0.0),
    };
    let (applied, changed) = with_window(&state, &window_label, |win| {
        let n = visible_tabs(win).len();
        let rects = cell_rects_grid(
            n,
            None,
            grid_width,
            area_height,
            &win.preset,
            win.columns,
            win.rows,
            true,
        );
        let row_h = rects.first().map(|r| r.3).unwrap_or(0.0);
        let raw_max = (content_height_grid(n, None, grid_width, area_height, &win.preset, win.columns, win.rows)
            - area_height)
            .max(0.0);
        let next = snap_scroll_offset(scroll_y, row_h, raw_max, area_height);
        let changed = (win.scroll_y - next).abs() > 0.5;
        win.scroll_y = next;
        (win.scroll_y, changed)
    })?;
    if changed {
        schedule_relayout(&app, &window_label);
    }
    Ok(applied)
}

/// Scroll por filas vía Rust: encaja por fila igual que la rueda
/// en la ventana de contenedores, con el alto real de la cuadrícula
/// (descontando el toolkit pegado expandido/colapsado).
#[tauri::command]
async fn scroll_grid_by(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    window_label: String,
    rows: f64,
) -> Result<f64, String> {
    let window = app
        .get_window(&window_label)
        .ok_or_else(|| "Esa ventana ya no existe.".to_string())?;
    let (inner, scale) = (
        window.inner_size().map_err(|e| e.to_string())?,
        window.scale_factor().map_err(|e| e.to_string())?,
    );
    let width = inner.width as f64 / scale;
    let collapsed = {
        let guard = state.lock().map_err(|_| "Estado bloqueado.".to_string())?;
        guard
            .windows
            .iter()
            .find(|w| w.label == window_label)
            .map(|w| control_bar_height_win(w))
            .unwrap_or(CONTROL_BAR_EXPANDED)
    };
    let area_height = (inner.height as f64 / scale - collapsed).max(0.0);
    // v0.7.1: mismo ancho útil que relayout (sin scrollbar principal).
    let grid_width = (width - SIDEBAR_OPEN_W - SCROLLBAR_WIDTH).max(0.0); // v0.17 sidebar
    let applied = with_window(&state, &window_label, |win| {
        let n = visible_tabs(win).len();
        let rects = cell_rects_grid(
            n,
            None,
            grid_width,
            area_height,
            &win.preset,
            win.columns,
            win.rows,
            true,
        );
        let row_h = rects.first().map(|r| r.3).unwrap_or(0.0);
        let raw_max = (content_height_grid(n, None, grid_width, area_height, &win.preset, win.columns, win.rows)
            - area_height)
            .max(0.0);
        if row_h > 0.0 {
            // v0.7.5: fondo también encajado a fila completa.
            let max_scroll = (raw_max / row_h).ceil() * row_h;
            win.scroll_y =
                ((win.scroll_y + rows * row_h).clamp(0.0, max_scroll) / row_h).round() * row_h;
            win.scroll_y = win.scroll_y.min(max_scroll);
        }
        win.scroll_y
    })?;
    schedule_relayout(&app, &window_label);
    Ok(applied)
}

/// Abrir link en el navegador predeterminado de la Mac (v0.6.1).
#[tauri::command]
async fn open_external(app: AppHandle, url: String) -> Result<(), String> {
    let url = normalize_url(&url)?;
    #[cfg(target_os = "windows")]
    let spawned = std::process::Command::new("cmd")
        .args(["/C", "start", "", url.as_str()])
        .spawn();
    #[cfg(target_os = "macos")]
    let spawned = std::process::Command::new("open").arg(url.as_str()).spawn();
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let spawned = std::process::Command::new("xdg-open")
        .arg(url.as_str())
        .spawn();
    spawned
        .map_err(|e| format!("No se pudo abrir el navegador: {e}"))?;
    record_history_app(&app, url.as_str(), "", "Navegador del sistema", "");
    persist(&app);
    Ok(())
}

/// Navegar una pestaña existente a otra URL (selector de links, v0.6.1;
/// URL editable por celda, v0.6.9: también actualiza la URL guardada).
#[tauri::command]
async fn navigate_tab(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    window_label: String,
    label: String,
    url: String,
) -> Result<String, String> {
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
        for tab in win.tabs.iter_mut() {
            if tab.label == label {
                tab.url = url_text.clone();
            } else {
                let prefix = format!("{}-i", tab.label);
                if let Some(inner) = tab
                    .inner_tabs
                    .iter_mut()
                    .find(|t| format!("{prefix}{}", t.id) == label)
                {
                    inner.url = url_text.clone();
                }
            }
        }
    });
    record_history_app(&app, &url_text, "", "Link abierto", &window_label);
    persist(&app);
    Ok(url_text)
}

/// Atrás/adelante por celda (v0.6.9). Tauri/WKWebView no expone
/// historial nativo; history.back()/forward() de la página sí.
#[tauri::command]
async fn tab_history(app: AppHandle, label: String, direction: String) -> Result<(), String> {
    let js = if direction == "back" {
        "history.back();"
    } else {
        "history.forward();"
    };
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
        let wv = app
            .get_webview(&label)
            .ok_or_else(|| "Esa pestaña ya no existe.".to_string())?;
        wv.url()
            .map(|u| u.to_string())
            .map_err(|e| format!("No se pudo leer la URL: {e}"))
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
async fn tab_session_info(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    window_label: String,
    label: String,
) -> Result<TabSessionInfo, String> {
    let (tab, window_index) = {
        let guard = state.lock().map_err(|_| "Estado bloqueado.".to_string())?;
        let win = guard
            .windows
            .iter()
            .find(|w| w.label == window_label)
            .ok_or_else(|| "Esa ventana ya no existe.".to_string())?;
        let tab = win
            .tabs
            .iter()
            .find(|t| t.label == label)
            .cloned()
            .ok_or_else(|| "Esa pestaña ya no existe.".to_string())?;
        (tab, win.index)
    };
    let (profile_window, profile_slot) = tab.effective_profile(window_index);
    let url = app
        .get_webview(&label)
        .and_then(|wv| wv.url().ok())
        .map(|u| u.to_string())
        .unwrap_or_else(|| tab.url.clone());
    let host = tauri::Url::parse(&url)
        .ok()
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
async fn set_tabs_visible(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    window_label: String,
    visible: bool,
) -> Result<(), String> {
    let labels: Vec<String> = with_window(&state, &window_label, |win| {
        win.tabs
            .iter()
            .flat_map(|t| t.all_inners().into_iter().map(|(_, l, _)| l))
            .collect()
    })?;
    let _gate = acquire_heavy(&app, if visible { "show-tabs" } else { "hide-tabs" }, &window_label);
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

/// Perfiles compartidos OAuth (v0.6.11): config para Herramientas.
#[tauri::command]
async fn get_shared_profiles(
    state: State<'_, Mutex<AppState>>,
) -> Result<Vec<SharedProfile>, String> {
    let guard = state.lock().map_err(|_| "Estado bloqueado.".to_string())?;
    Ok(guard.shared_profiles.clone())
}

#[tauri::command]
async fn set_shared_profile_enabled(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    id: String,
    enabled: bool,
) -> Result<Vec<SharedProfile>, String> {
    let profiles = {
        let mut guard = state.lock().map_err(|_| "Estado bloqueado.".to_string())?;
        let profile = guard
            .shared_profiles
            .iter_mut()
            .find(|p| p.id == id)
            .ok_or_else(|| "Ese servicio no existe.".to_string())?;
        profile.enabled = enabled;
        guard.shared_profiles.clone()
    };
    persist(&app);
    Ok(profiles)
}

/// Abrir la ventana de login del perfil compartido para iniciar
/// sesión UNA vez; esa sesión la usan los popups OAuth de todas las
/// pestañas y persiste tras reiniciar la app.
#[tauri::command]
async fn open_shared_login(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    window_label: String,
    id: String,
) -> Result<String, String> {
    let profile = {
        let guard = state.lock().map_err(|_| "Estado bloqueado.".to_string())?;
        guard
            .shared_profiles
            .iter()
            .find(|p| p.id == id)
            .cloned()
            .ok_or_else(|| "Ese servicio no existe.".to_string())?
    };
    let url = normalize_url(&profile.login_url)?;
    let label = profile.label.clone();
    let title = format!("Inicio de sesión — {label} (compartido)");
    on_main(&app, move |app| {
        create_oauth_popup(
            &app,
            &window_label,
            shared_profile_id(&id),
            url,
            None,
            false,
            Some(title),
        )
        .map(|_| format!("Ventana de {label} (compartido) abierta: inicia sesión una vez."))
        .ok_or_else(|| "No se pudo abrir la ventana de inicio de sesión.".to_string())
    })?
}

/// Borrar la sesión compartida de un servicio (cookies/datos de su
/// perfil). No toca las sesiones de las pestañas Muse.
#[tauri::command]
async fn clear_shared_profile(app: AppHandle, id: String) -> Result<String, String> {
    let known = default_shared_profiles().iter().any(|p| p.id == id);
    if !known {
        return Err("Ese servicio no existe.".into());
    }
    on_main(&app, move |app| {
        use std::sync::atomic::{AtomicU64, Ordering};
        static CLEAR_SEQ: AtomicU64 = AtomicU64::new(1);
        let label = format!("shared-clear-{}", CLEAR_SEQ.fetch_add(1, Ordering::Relaxed));
        let mut clear_builder = WebviewWindowBuilder::new(
            &app,
            &label,
            WebviewUrl::External(tauri::Url::parse("about:blank").map_err(|e| e.to_string())?),
        )
        .title("Limpiando perfil compartido")
        .inner_size(320.0, 240.0)
        .visible(false);
        #[cfg(target_os = "macos")]
        {
            clear_builder = clear_builder.profile_identifier(shared_profile_id(&id));
        }
        #[cfg(not(target_os = "macos"))]
        {
            clear_builder =
                clear_builder.data_directory(profile_dir(&app, shared_profile_id(&id)));
        }
        let window = clear_builder
        .build()
        .map_err(|e| format!("No se pudo abrir el perfil compartido: {e}"))?;
        let result = window
            .clear_all_browsing_data()
            .map_err(|e| format!("No se pudo borrar la sesión compartida: {e}"));
        let _ = window.close();
        result.map(|_| "Sesión compartida borrada.".to_string())
    })?
}

/// Sonda de passkeys (v0.6.12): pregunta a una pestaña si WKWebView
/// reporta autenticador de plataforma (Touch ID/iCloud Keychain).
/// Sin el entitlement restringido de Apple devuelve "no-disponible"
/// (ver PASSKEYS.md); con él, "disponible". Solo lectura, no crea
/// ni usa ninguna credencial.
#[tauri::command]
async fn probe_passkeys(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    window_label: String,
) -> Result<String, String> {
    let label = {
        let guard = state.lock().map_err(|_| "Estado bloqueado.".to_string())?;
        let win = guard
            .windows
            .iter()
            .find(|w| w.label == window_label)
            .ok_or_else(|| "Esa ventana ya no existe.".to_string())?;
        win.tabs
            .iter()
            .find(|t| !t.suspended)
            .map(|t| t.label.clone())
            .ok_or_else(|| "Abre una pestaña primero para probar passkeys.".to_string())?
    };
    const PROBE_JS: &str = r#"
(() => {
  window.__museHubPasskeyProbe = 'pending';
  try {
    if (!window.PublicKeyCredential) {
      window.__museHubPasskeyProbe = 'sin-PublicKeyCredential';
    } else if (!PublicKeyCredential.isUserVerifyingPlatformAuthenticatorAvailable) {
      window.__museHubPasskeyProbe = 'sin-isUVPAA';
    } else {
      PublicKeyCredential.isUserVerifyingPlatformAuthenticatorAvailable()
        .then(v => { window.__museHubPasskeyProbe = v ? 'disponible' : 'no-disponible'; })
        .catch(e => { window.__museHubPasskeyProbe = 'error:' + (e && e.name ? e.name : 'desconocido'); });
    }
  } catch (e) {
    window.__museHubPasskeyProbe = 'error:' + (e && e.name ? e.name : 'desconocido');
  }
  return 'ok';
})()
"#;
    let label2 = label.clone();
    on_main(&app, move |app| {
        app.get_webview(&label2)
            .ok_or_else(|| "Esa pestaña ya no existe.".to_string())?
            .eval(PROBE_JS)
            .map_err(|e| format!("No se pudo sondear la pestaña: {e}"))
    })??;
    // eval no espera promesas: dar tiempo y leer el resultado.
    std::thread::sleep(std::time::Duration::from_millis(700));
    let (tx, rx) = std::sync::mpsc::channel::<String>();
    let _ = on_main(&app, move |app| {
        if let Some(wv) = app.get_webview(&label) {
            let _ = wv.eval_with_callback(
                "String(window.__museHubPasskeyProbe || 'sin-resultado')",
                move |raw| {
                    let _ = tx.send(parse_eval_string(&raw));
                },
            );
        }
    });
    let result = rx
        .recv_timeout(std::time::Duration::from_secs(3))
        .unwrap_or_else(|_| "sin-resultado".to_string());
    Ok(match result.as_str() {
        "disponible" => "Passkeys disponibles en WKWebView: el autenticador de plataforma responde.".to_string(),
        "no-disponible" => "Passkeys NO disponibles todavía: WKWebView no reporta autenticador de plataforma (falta el entitlement de Apple, ver PASSKEYS.md). Usa 'Try another way' (SMS/authenticator) o el perfil compartido.".to_string(),
        "sin-PublicKeyCredential" => "Este WKWebView no expone PublicKeyCredential: passkeys no disponibles (ver PASSKEYS.md).".to_string(),
        other => format!("Sonda de passkeys: {other} (ver PASSKEYS.md)."),
    })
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
    matches!(url.host_str(), Some("muse.ai"))
        || url
            .host_str()
            .map(|h| h.ends_with(".muse.ai"))
            .unwrap_or(false)
}

#[derive(Serialize)]
struct BroadcastResult {
    total: usize,
    /// Posición ya cubierta en la lista completa (reanudar/desde N):
    /// el indicador arranca en `done de total`, no en 0.
    done: usize,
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
    format!(
        r#"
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
"#
    )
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
static BROADCAST_DELAY_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(5000); // v0.6.20: 5s (2s era muy rápido)

fn clamp_delay_ms(delay_secs: f64) -> u64 {
    if !delay_secs.is_finite() {
        return 2000;
    }
    (delay_secs.clamp(0.5, 60.0) * 1000.0) as u64 // v0.9.4 mínimo 500ms: 0 saturaba
}


/// Envío masivo reanudable (2026-12-26: la app crasheó a medio envío
/// en el contenedor 9 y no había manera de seguir desde el 10).
/// Checkpoint atómico en app_data/broadcast-checkpoint.json: se
/// escribe ANTES de intentar cada contenedor (in_flight) y DESPUÉS de
/// confirmarlo (next_index/detalle), con tmp+sync+rename, antes de
/// pasar al siguiente. Si la app muere a mitad, al reabrir se ofrece
/// reanudar desde el siguiente sin reenviar los confirmados. Un
/// contenedor in_flight sin confirmar se SALTA al reanudar (pudo
/// haberse enviado justo antes del crash) para no duplicar; queda
/// anotado en details y se puede reenviar a mano con "desde N".
#[derive(Serialize, Deserialize, Clone)]
struct BroadcastJobCheckpoint {
    label: String,
    slot: u64,
    #[serde(default)]
    name: String,
    message: String,
}

#[derive(Serialize, Deserialize, Clone)]
struct BroadcastCheckpoint {
    version: u32,
    id: String,
    window_label: String,
    jobs: Vec<BroadcastJobCheckpoint>,
    /// Siguiente índice (0-based) por intentar; todo lo anterior ya
    /// quedó confirmado o saltado a propósito (desde N).
    next_index: usize,
    /// Índice intentado sin confirmar (crash a mitad de ese envío).
    #[serde(default)]
    in_flight: Option<usize>,
    sent: usize,
    details: Vec<String>,
    started_at: u64,
    updated_at: u64,
    delay_ms: u64,
    /// running | cancelled | finished (finished se borra de disco).
    status: String,
}

impl BroadcastCheckpoint {
    /// Desde dónde reanudar sin duplicar: nunca antes del siguiente
    /// confirmado y nunca repite el in_flight sin confirmar.
    fn resume_index(&self) -> usize {
        let base = match self.in_flight {
            Some(i) => self.next_index.max(i.saturating_add(1)),
            None => self.next_index,
        };
        base.min(self.jobs.len())
    }

    fn resumable(&self) -> bool {
        self.status != "finished" && self.resume_index() < self.jobs.len()
    }
}

#[derive(Serialize)]
struct BroadcastCheckpointSummary {
    total: usize,
    done: usize,
    /// Número humano (1-based) del próximo contenedor al reanudar.
    resume_at: usize,
    sent: usize,
    status: String,
    window_label: String,
    updated_at: u64,
    preview: String,
    unconfirmed: bool,
    running: bool,
}

fn broadcast_checkpoint_path(app: &AppHandle) -> Option<std::path::PathBuf> {
    let dir = app.path().app_data_dir().ok()?;
    let _ = std::fs::create_dir_all(&dir);
    Some(dir.join("broadcast-checkpoint.json"))
}

/// Escritura atómica con sync: un crash a mitad de guardar deja el
/// checkpoint anterior intacto, nunca un JSON a medias.
fn save_broadcast_checkpoint_to(
    path: &std::path::Path,
    checkpoint: &BroadcastCheckpoint,
) -> Result<(), String> {
    use std::io::Write;
    let json = serde_json::to_string_pretty(checkpoint)
        .map_err(|e| format!("checkpoint no serializable: {e}"))?;
    let tmp = path.with_extension("json.tmp");
    let mut file = std::fs::File::create(&tmp)
        .map_err(|e| format!("no se pudo escribir el checkpoint: {e}"))?;
    file.write_all(json.as_bytes())
        .and_then(|()| file.sync_all())
        .map_err(|e| format!("no se pudo escribir el checkpoint: {e}"))?;
    drop(file);
    std::fs::rename(&tmp, path)
        .map_err(|e| format!("no se pudo guardar el checkpoint: {e}"))
}

fn load_broadcast_checkpoint_from(path: &std::path::Path) -> Option<BroadcastCheckpoint> {
    let raw = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&raw).ok()
}

fn save_broadcast_checkpoint(
    app: &AppHandle,
    checkpoint: &BroadcastCheckpoint,
) -> Result<(), String> {
    let path = broadcast_checkpoint_path(app)
        .ok_or_else(|| "sin carpeta de datos para el checkpoint".to_string())?;
    save_broadcast_checkpoint_to(&path, checkpoint)
}

fn clear_broadcast_checkpoint(app: &AppHandle) {
    if let Some(path) = broadcast_checkpoint_path(app) {
        let _ = std::fs::remove_file(path);
    }
}

fn broadcast_checkpoint_summary(
    checkpoint: &BroadcastCheckpoint,
    running: bool,
) -> BroadcastCheckpointSummary {
    let resume = checkpoint.resume_index();
    BroadcastCheckpointSummary {
        total: checkpoint.jobs.len(),
        done: resume,
        resume_at: resume + 1,
        sent: checkpoint.sent,
        status: checkpoint.status.clone(),
        window_label: checkpoint.window_label.clone(),
        updated_at: checkpoint.updated_at,
        preview: checkpoint
            .jobs
            .first()
            .map(|j| j.message.chars().take(80).collect())
            .unwrap_or_default(),
        unconfirmed: checkpoint
            .in_flight
            .map(|i| i >= checkpoint.next_index)
            .unwrap_or(false),
        running,
    }
}

/// ¿Quedó un envío sin terminar (crash/cancelado)? La UI ofrece
/// "Reanudar desde el N" con esto al abrir.
#[tauri::command]
async fn broadcast_checkpoint_status(
    app: AppHandle,
) -> Result<Option<BroadcastCheckpointSummary>, String> {
    let Some(path) = broadcast_checkpoint_path(&app) else {
        return Ok(None);
    };
    let Some(checkpoint) = load_broadcast_checkpoint_from(&path) else {
        return Ok(None);
    };
    if !checkpoint.resumable() {
        return Ok(None);
    }
    Ok(Some(broadcast_checkpoint_summary(
        &checkpoint,
        BROADCAST_RUNNING.load(std::sync::atomic::Ordering::Relaxed),
    )))
}

#[tauri::command]
async fn broadcast_discard_checkpoint(app: AppHandle) -> Result<(), String> {
    if BROADCAST_RUNNING.load(std::sync::atomic::Ordering::Relaxed) {
        return Err("Hay un envío en curso; cancélalo antes de descartar.".into());
    }
    clear_broadcast_checkpoint(&app);
    Ok(())
}

/// Reanudar el envío guardado en el checkpoint desde donde quedó,
/// sin reenviar confirmados ni el in_flight sin confirmar.
#[tauri::command]
async fn broadcast_resume(
    app: AppHandle,
    window_label: String,
    delay_secs: Option<f64>,
) -> Result<BroadcastResult, String> {
    let path = broadcast_checkpoint_path(&app)
        .ok_or_else(|| "sin carpeta de datos para el checkpoint".to_string())?;
    let mut checkpoint = load_broadcast_checkpoint_from(&path)
        .ok_or_else(|| "No hay envío guardado para reanudar.".to_string())?;
    if !checkpoint.resumable() {
        return Err("El envío guardado ya terminó; nada que reanudar.".into());
    }
    if BROADCAST_RUNNING.swap(true, std::sync::atomic::Ordering::Relaxed) {
        return Err("Ya hay un envío en curso; cancélalo o espera a que termine.".into());
    }
    BROADCAST_CANCEL.store(false, std::sync::atomic::Ordering::Relaxed);
    BROADCAST_PAUSED.store(false, std::sync::atomic::Ordering::Relaxed);
    match delay_secs {
        Some(secs) => {
            BROADCAST_DELAY_MS.store(clamp_delay_ms(secs), std::sync::atomic::Ordering::Relaxed)
        }
        // Sin delay nuevo, reanuda con el escalonado guardado.
        None => BROADCAST_DELAY_MS.store(
            checkpoint.delay_ms.clamp(500, 60_000),
            std::sync::atomic::Ordering::Relaxed,
        ),
    }
    if let Some(i) = checkpoint.in_flight {
        if i >= checkpoint.next_index {
            checkpoint.details.push(format!(
                "Contenedor {}: sin confirmar tras el cierre, saltado para no duplicar",
                i + 1
            ));
        }
    }
    checkpoint.next_index = checkpoint.resume_index();
    checkpoint.in_flight = None;
    checkpoint.status = "running".into();
    checkpoint.window_label = window_label.clone();
    checkpoint.delay_ms = BROADCAST_DELAY_MS.load(std::sync::atomic::Ordering::Relaxed);
    checkpoint.updated_at = now_secs();
    // Pestañas actuales por label (todas las ventanas): el orden y
    // los mensajes salen del checkpoint, no de la cuadrícula actual.
    let tabs: Vec<Option<TabInfo>> = {
        let state = app.state::<Mutex<AppState>>();
        let locked = state.lock();
        match &locked {
            Ok(guard) => checkpoint
                .jobs
                .iter()
                .map(|job| {
                    guard
                        .windows
                        .iter()
                        .flat_map(|w| w.tabs.iter())
                        .find(|t| t.label == job.label)
                        .cloned()
                })
                .collect(),
            Err(_) => {
                BROADCAST_RUNNING.store(false, std::sync::atomic::Ordering::Relaxed);
                return Err("Estado bloqueado.".into());
            }
        }
    };
    if let Err(e) = save_broadcast_checkpoint(&app, &checkpoint) {
        BROADCAST_RUNNING.store(false, std::sync::atomic::Ordering::Relaxed);
        return Err(e);
    }
    Ok(launch_broadcast(&app, window_label, checkpoint, tabs))
}

#[tauri::command]
async fn broadcast_pause(paused: bool) -> Result<(), String> {
    BROADCAST_PAUSED.store(paused, std::sync::atomic::Ordering::Relaxed);
    Ok(())
}

#[tauri::command]
async fn broadcast_set_delay(delay_secs: f64) -> Result<(), String> {
    BROADCAST_DELAY_MS.store(
        clamp_delay_ms(delay_secs),
        std::sync::atomic::Ordering::Relaxed,
    );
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
    window_label: String,
    message: String,
    labels: Option<Vec<String>>,
    delay_secs: Option<f64>,
    start_at: Option<usize>,
) -> Result<BroadcastResult, String> {
    start_broadcast(&app, window_label, message, labels, delay_secs, start_at)
}

/// v0.9.9 Lista/array: plantilla {item}/{n}, un item por contenedor
/// en orden visible (position, luego slot). Sobrantes no se envían;
/// si hay menos items, solo los primeros contenedores reciben.
#[tauri::command]
async fn broadcast_list(
    app: AppHandle,
    window_label: String,
    template: String,
    items: Vec<String>,
    labels: Option<Vec<String>>,
    delay_secs: Option<f64>,
    start_at: Option<usize>,
) -> Result<BroadcastResult, String> {
    let template = template.trim().to_string();
    if !template.contains("{item}") && !template.contains("{n}") {
        return Err("La plantilla necesita {item} o {n}.".into());
    }
    let items: Vec<String> = items.into_iter().map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect();
    if items.is_empty() { return Err("Pega la lista, un item por línea.".into()); }
    let tabs: Vec<TabInfo> = {
        let state = app.state::<Mutex<AppState>>();
        let locked = state.lock();
        match &locked {
            Ok(guard) => guard.windows.iter().find(|w| w.label == window_label)
                .map(|w| w.tabs.clone())
                .ok_or_else(|| "Esa ventana ya no existe.".to_string())?,
            Err(_) => return Err("Estado bloqueado.".into()),
        }
    };
    let mut selected: Vec<TabInfo> = match &labels {
        Some(list) if !list.is_empty() => tabs.into_iter().filter(|t| list.contains(&t.label)).collect(),
        _ => tabs,
    };
    selected.sort_by_key(|t| (if t.position == 0 { t.slot } else { t.position }, t.slot));
    let assignments: Vec<(TabInfo, String)> = selected.into_iter().zip(items.iter()).enumerate()
        .map(|(i, (tab, item))| {
            let msg = template.replace("{item}", item).replace("{n}", &(i + 1).to_string());
            (tab, msg)
        }).collect();
    start_broadcast_assignments(&app, window_label, assignments, delay_secs, start_at)
}

/// Núcleo compartido UI/API local (v0.6.14): mismo drip, cancelación
/// y verificación, sin duplicar lógica de envío.
fn start_broadcast(
    app: &AppHandle,
    window_label: String,
    message: String,
    labels: Option<Vec<String>>,
    delay_secs: Option<f64>,
    start_at: Option<usize>,
) -> Result<BroadcastResult, String> {
    let tabs: Vec<TabInfo> = {
        let state = app.state::<Mutex<AppState>>();
        // Fix v0.6.17 (E0597): guard ligado a variable, no temporal.
        let locked = state.lock();
        match &locked {
            Ok(guard) => guard
                .windows
                .iter()
                .find(|w| w.label == window_label)
                .map(|w| w.tabs.clone())
                .ok_or_else(|| "Esa ventana ya no existe.".to_string())?,
            Err(_) => return Err("Estado bloqueado.".into()),
        }
    };
    let selected: Vec<TabInfo> = match &labels {
        Some(list) if !list.is_empty() => tabs
            .into_iter()
            .filter(|t| list.contains(&t.label))
            .collect(),
        _ => tabs,
    };
    start_broadcast_tabs(app, window_label, message, selected, delay_secs, start_at)
}

/// Núcleo drip con pestañas ya resueltas (v0.7.8): el puente puede
/// mandar a un grupo/todos aunque vivan en OTRA ventana; el progreso
/// se emite a `window_label`.
fn start_broadcast_tabs(
    app: &AppHandle,
    window_label: String,
    message: String,
    selected: Vec<TabInfo>,
    delay_secs: Option<f64>,
    start_at: Option<usize>,
) -> Result<BroadcastResult, String> {
    let assignments = selected.into_iter().map(|t| (t, message.clone())).collect();
    start_broadcast_assignments(app, window_label, assignments, delay_secs, start_at)
}

fn start_broadcast_assignments(
    app: &AppHandle,
    window_label: String,
    selected: Vec<(TabInfo, String)>,
    delay_secs: Option<f64>,
    start_at: Option<usize>,
) -> Result<BroadcastResult, String> {
    // Orden visible de la cuadrícula: "desde el contenedor N" y el
    // checkpoint hablan del mismo orden que ve Damian.
    let mut selected = selected;
    selected.sort_by_key(|(t, _)| (if t.position == 0 { t.slot } else { t.position }, t.slot));
    if selected.iter().any(|(_, m)| m.trim().is_empty()) {
        return Err("Escribe el mensaje primero.".into());
    }
    if selected.iter().any(|(_, m)| m.chars().count() > 4000) {
        return Err("Mensaje demasiado largo (máx. 4000 caracteres).".into());
    }
    let total = selected.len();
    if total == 0 {
        return Err("No hay pestañas seleccionadas.".into());
    }
    let start_at = start_at.unwrap_or(1);
    if start_at == 0 || start_at > total {
        return Err(format!(
            "Empezar desde el {start_at}: solo hay {total} contenedor(es) en este envío."
        ));
    }
    if BROADCAST_RUNNING.swap(true, std::sync::atomic::Ordering::Relaxed) {
        return Err("Ya hay un envío en curso; cancélalo o espera a que termine.".into());
    }
    BROADCAST_CANCEL.store(false, std::sync::atomic::Ordering::Relaxed);
    BROADCAST_PAUSED.store(false, std::sync::atomic::Ordering::Relaxed);
    if let Some(secs) = delay_secs {
        BROADCAST_DELAY_MS.store(clamp_delay_ms(secs), std::sync::atomic::Ordering::Relaxed);
    }
    use std::sync::atomic::{AtomicU64, Ordering};
    static BROADCAST_SEQ: AtomicU64 = AtomicU64::new(1);
    let broadcast_id = format!(
        "b{}-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0),
        BROADCAST_SEQ.fetch_add(1, Ordering::Relaxed)
    );
    let now = now_secs();
    let mut details: Vec<String> = Vec::new();
    if start_at > 1 {
        details.push(format!(
            "Saltados 1-{} a propósito (empezar desde el {start_at})",
            start_at - 1
        ));
    }
    let checkpoint = BroadcastCheckpoint {
        version: 1,
        id: broadcast_id,
        window_label: window_label.clone(),
        jobs: selected
            .iter()
            .map(|(tab, msg)| BroadcastJobCheckpoint {
                label: tab.label.clone(),
                slot: tab.slot,
                name: tab.name.clone(),
                message: msg.trim().to_string(),
            })
            .collect(),
        next_index: start_at - 1,
        in_flight: None,
        sent: 0,
        details,
        started_at: now,
        updated_at: now,
        delay_ms: BROADCAST_DELAY_MS.load(Ordering::Relaxed),
        status: "running".into(),
    };
    // Sin checkpoint en disco no se envía nada: si no se puede
    // guardar, un crash dejaría duplicados al reintentar.
    if let Err(e) = save_broadcast_checkpoint(app, &checkpoint) {
        BROADCAST_RUNNING.store(false, Ordering::Relaxed);
        return Err(format!("No se inició el envío: {e}"));
    }
    let tabs: Vec<Option<TabInfo>> = selected.into_iter().map(|(tab, _)| Some(tab)).collect();
    Ok(launch_broadcast(app, window_label, checkpoint, tabs))
}

/// Hilo gota a gota compartido por envío nuevo y reanudado. Exige
/// BROADCAST_RUNNING ya reclamado y checkpoint ya guardado. Un
/// contenedor a la vez con pausa escalonada (anti-crash), checkpoint
/// antes y después de cada uno; pausar/cancelar en vivo. Cancelar
/// deja el checkpoint reanudable; terminar lo borra.
fn launch_broadcast(
    app: &AppHandle,
    window_label: String,
    mut checkpoint: BroadcastCheckpoint,
    tabs: Vec<Option<TabInfo>>,
) -> BroadcastResult {
    use std::sync::atomic::Ordering;
    let handle = app.clone();
    let total = checkpoint.jobs.len();
    let done_at_start = checkpoint.next_index;
    std::thread::spawn(move || {
        let mut cancelled = false;
        let mut i = checkpoint.next_index;
        while i < total {
            // Pausa: espera sin enviar; cancelar sigue funcionando.
            let mut announced_pause = false;
            while BROADCAST_PAUSED.load(Ordering::Relaxed)
                && !BROADCAST_CANCEL.load(Ordering::Relaxed)
            {
                if !announced_pause {
                    announced_pause = true;
                    let _ = handle.emit_to(
                        &window_label,
                        "broadcast-progress",
                        serde_json::json!({
                            "done": i, "total": total, "sent": checkpoint.sent,
                            "detail": "pausado", "finished": false, "cancelled": false,
                        }),
                    );
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            if BROADCAST_CANCEL.load(Ordering::Relaxed) {
                cancelled = true;
                break;
            }
            // Checkpoint ANTES de intentar: si la app muere en este
            // contenedor, al reanudar se salta y no se duplica. Si no
            // se puede guardar, se aborta antes de enviar.
            checkpoint.in_flight = Some(i);
            checkpoint.updated_at = now_secs();
            if let Err(e) = save_broadcast_checkpoint(&handle, &checkpoint) {
                checkpoint.in_flight = None;
                checkpoint.details.push(format!(
                    "Abortado antes del contenedor {}: {e}",
                    i + 1
                ));
                cancelled = true;
                break;
            }
            let job = checkpoint.jobs[i].clone();
            let attempt_id = format!(
                "{}-{}-{}",
                checkpoint.id,
                i,
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_millis())
                    .unwrap_or(0)
            );
            let detail = match &tabs[i] {
                Some(tab) => {
                    let _gate = acquire_heavy(&handle, "broadcast", &tab.label);
                    let d = drip_one(
                    &handle,
                    tab,
                    &broadcast_js(&job.message, &attempt_id),
                    &broadcast_check_js(&attempt_id),
                    );
                    d
                }
                None => format!("Pestaña {}: skip:ya-no-existe", job.slot),
            };
            if detail.contains(": ok:") {
                checkpoint.sent += 1;
            }
            checkpoint.details.push(detail.clone());
            checkpoint.next_index = i + 1;
            checkpoint.in_flight = None;
            checkpoint.updated_at = now_secs();
            // Checkpoint confirmado ANTES de pasar al siguiente.
            let save_error = save_broadcast_checkpoint(&handle, &checkpoint).err();
            let _ = handle.emit_to(
                &window_label,
                "broadcast-progress",
                serde_json::json!({
                    "done": i + 1, "total": total, "sent": checkpoint.sent,
                    "detail": detail, "finished": false, "cancelled": false,
                }),
            );
            i += 1;
            if let Some(e) = save_error {
                checkpoint.details.push(format!(
                    "Abortado tras el contenedor {i}: no se pudo guardar el checkpoint ({e}); reanudar puede repetirlo"
                ));
                cancelled = true;
                break;
            }
            // Escalonado anti-crash: pausa configurable en vivo entre
            // contenedores, nunca envíos simultáneos; pausar congela
            // la cuenta y cancelar corta.
            if i < total {
                let mut waited_ms: u64 = 0;
                loop {
                    if BROADCAST_CANCEL.load(Ordering::Relaxed) {
                        break;
                    }
                    if waited_ms >= BROADCAST_DELAY_MS.load(Ordering::Relaxed) {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(100));
                    if !BROADCAST_PAUSED.load(Ordering::Relaxed) {
                        waited_ms += 100;
                    }
                }
            }
        }
        if cancelled {
            checkpoint.status = "cancelled".into();
            checkpoint.in_flight = None;
            checkpoint.updated_at = now_secs();
            let _ = save_broadcast_checkpoint(&handle, &checkpoint);
        } else {
            clear_broadcast_checkpoint(&handle);
        }
        BROADCAST_RUNNING.store(false, Ordering::Relaxed);
        let _ = handle.emit_to(
            &window_label,
            "broadcast-progress",
            serde_json::json!({
                "done": checkpoint.next_index, "total": total, "sent": checkpoint.sent,
                "detail": if cancelled { "cancelado".to_string() } else { "terminado".to_string() },
                "details": checkpoint.details, "finished": true, "cancelled": cancelled,
            }),
        );
    });
    BroadcastResult {
        total,
        done: done_at_start,
        sent: 0,
        skipped: total - done_at_start,
        details: vec!["iniciado".into()],
    }
}

fn drip_one(app: &AppHandle, tab: &TabInfo, js: &str, check_js: &str) -> String {
    if tab.suspended {
        return format!("Pestaña {}: skip:suspendida", tab.slot);
    }
    let (tx, rx) = std::sync::mpsc::channel::<String>();
    let label = tab.active_label(); // broadcast a la tab activa (v0.6.19)
    let js = js.to_string();
    let injected = on_main(app, move |app| {
        let Some(wv) = app.get_webview(&label) else {
            return "error:no-existe".to_string();
        };
        match wv.url() {
            Ok(url) if is_muse_url(&url) => {}
            Ok(url) => return format!("skip:no-muse-{}", url.host_str().unwrap_or("")),
            Err(_) => return "error:url-desconocida".to_string(),
        }
        match wv.eval_with_callback(js, move |raw| {
            let _ = tx.send(parse_eval_string(&raw));
        }) {
            Ok(()) => "injected".to_string(),
            Err(_) => "error:no-se-pudo-inyectar".to_string(),
        }
    });
    match injected {
        Ok(s) if s == "injected" => {}
        Ok(s) => return format!("Pestaña {}: {s}", tab.slot),
        Err(e) => return format!("Pestaña {}: error:{e}", tab.slot),
    }
    let first = rx
        .recv_timeout(std::time::Duration::from_secs(3))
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
            let _ = wv.eval_with_callback(check_js, move |raw| {
                let _ = tx2.send(parse_eval_string(&raw));
            });
        }
    });
    let result = rx2
        .recv_timeout(std::time::Duration::from_secs(3))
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
    /// Botón visible de aprobación en el chat (solo detección para
    /// la sidebar; nunca se hace clic solo, sin allow-all).
    approval: bool,
    /// v0.19 cola aprobaciones: true solo si la tarjeta es de
    /// permiso de Muse y pasa el filtro duro (sin pago/login/etc).
    approval_safe: bool,
    approval_detail: String,
    /// v0.20 cola todas las ventanas: ventana dueña + conteo real
    /// de tarjetas por contenedor (esmy traía 2 en uno).
    window_label: String,
    window_title: String,
    approval_count: u64,
    approval_safe_count: u64,
    approval_kind: String,
    expired: bool,
    email: String,
    account: String,
    avatar_url: String,
    suspended: bool,
    muted: bool,
    detail: String,
}

const STATUS_JS: &str = r#"
(() => {
  try {
    const text = (document.body && document.body.innerText || '').slice(0, 30000);
    const lower = text.toLowerCase();
    const emailMatch = text.match(/[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}/);
    const email = emailMatch ? emailMatch[0] : '';
    const composer = !!document.querySelector('textarea, [contenteditable="true"], [role="textbox"]');
    const busy = lower.includes('stop task') || lower.includes('detener tarea') || !!document.querySelector('[aria-label*="Stop" i]');
    // v0.20 cola real: Needs review/Use browser, A task needs
    // review/Review y Approve/Allow; conteo por contenedor.

    const FORBIDDEN = /(pay\s|payment|pago|pagar|checkout|purchase|comprar|compra|credit card|debit card|card number|tarjeta de cr[eé]dito|tarjeta de d[eé]bito|billing|facturaci|password|contrase|2fa|two.factor|verification code|c[oó]digo de verificaci|one-time code|delete|borrar|eliminar|remove account|transfer money|enviar dinero|enter your credentials|sign in with|log in with|iniciar sesi[oó]n con|inicia sesi[oó]n con)/i;
    const labelOf = (b) => (b.innerText || b.getAttribute('aria-label') || '').trim().replace(/\s+/g, ' ').toLowerCase();
    const ctxOf = (btn) => {
      let node = btn; let best = '';
      for (let d = 0; d < 10 && node; d++) {
        node = node.parentElement;
        if (!node) break;
        const txt = (node.innerText || '').trim().replace(/\s+/g, ' ');
        if (txt.length >= 12 && txt.length <= 2400) {
          best = txt;
          if (/needs review|signed-in browser|wants to start|permission|permiso|necesita revisi/i.test(txt)) break;
        }
        if (txt.length > 2400) break;
      }
      return best;
    };
    // v0.20: elemento real con tamaño >0 aunque esté bajo el fold
    // del contenedor (beats/ghl): no exigir dentro del viewport.
    const btns = [...document.querySelectorAll('button, [role="button"], a')].filter((b) => {
      const r = b.getBoundingClientRect();
      return r.width >= 8 && r.height >= 8 && !b.disabled;
    });
    const cards = [];
    for (const b of btns) {
      const label = labelOf(b);
      let kind = '';
      if (/^(use browser|usar navegador|usar el navegador)$/.test(label)) kind = 'use-browser';
      else if (/^(review|revisar)$/.test(label)) kind = 'review';
      else if (/^(approve|allow|aprobar|permitir)(\s+(once|una vez))?$/.test(label)) kind = 'permission';
      else if (/^(approve|allow|aprobar|permitir)(\s+(always|siempre))$/.test(label)) kind = 'always';
      else continue;
      const ctx = ctxOf(b);
      let safe = false; let reason = 'contexto-incierto-manual';
      if (kind === 'always') reason = 'solo-always-manual';
      else if (!ctx) reason = 'sin-contexto-manual';
      else if (FORBIDDEN.test(ctx)) reason = 'contexto-prohibido-manual';
      else if (kind === 'use-browser' && /(needs review|signed-in browser|wants to start|necesita revisi|usar tu navegador|navegador con sesi)/i.test(ctx)) { safe = true; reason = 'needs-review-browser'; }
      else if (kind === 'review' && /(a task needs review|task needs review|needs review|una tarea necesita revisi|necesita revisi)/i.test(ctx)) { safe = true; reason = 'task-needs-review'; }
      else if (kind === 'permission' && /(permission|permiso|approve|approval|aprobaci|allow|permitir|tool|herramienta|access|acceso|wants to|quiere|request|solicitud)/i.test(ctx)) { safe = true; reason = 'permiso'; }
      // Review suelto sin barra "needs review" no es tarjeta.
      if (kind === 'review' && !/(needs review|necesita revisi)/i.test(ctx)) continue;
      cards.push({ btn: b, label, kind, ctx, safe, reason });
    }

    const approval = cards.length > 0;
    const safeCards = cards.filter((c) => c.safe);
    const approval_safe = safeCards.length > 0;
    const approval_count = cards.length;
    const approval_safe_count = safeCards.length;
    const approval_kind = [...new Set(cards.map((c) => c.kind))].join(',');
    const manualReasons = [...new Set(cards.filter((c) => !c.safe).map((c) => c.reason))];
    const approval_detail = approval
      ? (approval_count + ' tarjeta(s) [' + approval_kind + '] seguras ' + approval_safe_count
         + (manualReasons.length ? ' manual: ' + manualReasons.join(',') : '')
         + ' · ' + (cards[0].ctx || '').slice(0, 140))
      : '';
    const loginInput = !!document.querySelector('input[type="email"], input[type="tel"], input[autocomplete="username"], input[placeholder*="Mobile number or email" i], input[placeholder*="correo" i]');
    const expired = !composer && loginInput && (lower.includes('log in or create an account') || lower.includes('sign in') || lower.includes('iniciar sesión') || lower.includes('inicia sesión'));
    // PFP (v0.6.14): imagen de perfil visible. Se puntúan alt/clase/
    // aria y tamaño; se descartan logos/iconos y URLs no https.
    const imgs = [...document.images].map((img) => {
      let src = img.currentSrc || img.src || '';
      if (!src.startsWith('https://') && img.srcset) {
        const cand = img.srcset.split(',').map((x) => x.trim().split(/\s+/)[0]).filter((x) => x.startsWith('https://'));
        if (cand.length) src = cand[cand.length - 1];
      }
      if (!src.startsWith('https://')) {
        const bg = img.parentElement ? getComputedStyle(img.parentElement).backgroundImage : '';
        const m = /url\(["']?(https:[^"')]+)["']?\)/.exec(bg || '');
        if (m) src = m[1];
      }
      const hint = [img.alt, img.className, img.getAttribute('aria-label'),
        img.parentElement && img.parentElement.getAttribute('aria-label')]
        .filter(Boolean).join(' ').toLowerCase();
      const r = img.getBoundingClientRect();
      let score = 0;
      if (email && hint.includes(email.toLowerCase())) score += 100;
      if (/avatar|profile|pfp|user|account|perfil|foto/.test(hint)) score += 50;
      if (r.width >= 24 && r.width <= 180 && Math.abs(r.width - r.height) < 24) score += 20;
      // v0.9.2: los iconos MD de adjuntos del chat salían como
      // avatar de todos. Fuera archivos/adjuntos/documentos y
      // cualquier imagen dentro de mensajes; solo perfil real.
      const inMsg = img.closest('[class*="message" i],[class*="attachment" i],[class*="file" i],article');
      if (inMsg) score -= 200;
      if (/logo|icon|favicon|sprite|emoji|attachment|document|filetype|\.md\b/.test(hint + ' ' + src.toLowerCase())) score -= 200;
      return { src, score, w: r.width, h: r.height };
    }).filter((x) => x.src.startsWith('https://') && x.w >= 16 && x.h >= 16)
      .sort((a, b) => b.score - a.score);
    // Exige señal de perfil (avatar/cuenta/correo), no solo tamaño.
    const avatar = imgs.length && (imgs[0].score >= 50 || (imgs[0].score >= 20 && /avatar|profile|pfp/i.test(imgs[0].src))) ? imgs[0].src : '';
    return JSON.stringify({ composer, busy, approval, approval_safe, approval_detail, approval_count, approval_safe_count, approval_kind, expired, email, avatar_url: avatar, title: document.title || '' });
  } catch (e) {
    return JSON.stringify({ composer: false, busy: false, approval: false, approval_safe: false, approval_detail: '', approval_count: 0, approval_safe_count: 0, approval_kind: '', expired: false, email: '', avatar_url: '', title: '', error: String(e) });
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
    // v0.20: escanea TODAS las ventanas abiertas (was_open), no
    // solo la actual: la cola de aprobaciones es global. La
    // ventana que pide va primero para el panel de estado.
    let mut all_tabs: Vec<(String, String, TabInfo)> = {
        let guard = state.lock().map_err(|_| "Estado bloqueado.".to_string())?;
        let mut wins: Vec<&WindowState> = guard.windows.iter()
            .filter(|w| w.was_open && !w.tabs.is_empty()).collect();
        wins.sort_by_key(|w| if w.label == window_label { 0 } else { 1 });
        wins.iter().flat_map(|w| w.tabs.iter()
            .map(|t| (w.label.clone(), w.title.clone(), t.clone()))
            .collect::<Vec<_>>()).collect()
    };
    if all_tabs.is_empty() {
        all_tabs = with_window(&state, &window_label, |win| {
            win.tabs.iter().map(|t| (win.label.clone(), win.title.clone(), t.clone())).collect()
        })?;
    }
    let _gate = acquire_heavy(&app, "check-status", &window_label);
    let (tx, rx) = std::sync::mpsc::channel::<(String, String)>();
    let mut statuses: Vec<TabStatus> = on_main(&app, move |app| {
        let mut out: Vec<TabStatus> = Vec::new();
        for (win_label, win_title, tab) in &all_tabs {
            let mut st = TabStatus {
                slot: tab.slot,
                label: tab.label.clone(),
                name: tab.name.clone(),
                url: tab.url.clone(),
                host: String::new(),
                is_muse: false,
                composer: false,
                busy: false,
                approval: false,
                approval_safe: false,
                approval_detail: String::new(),
                window_label: win_label.clone(),
                window_title: win_title.clone(),
                approval_count: 0,
                approval_safe_count: 0,
                approval_kind: String::new(),
                expired: false,
                email: tab.account.clone(),
                account: tab.account.clone(),
                avatar_url: tab.avatar_url.clone(),
                suspended: tab.suspended,
                muted: tab.muted,
                detail: String::new(),
            };
            if tab.suspended {
                st.detail = "suspendida".into();
                out.push(st);
                continue;
            }
            let Some(wv) = app.get_webview(&tab.active_label()) else {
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
            let key = tab.label.clone();
            let _ = wv.eval_with_callback(STATUS_JS, move |raw| {
                let _ = sender.send((key.clone(), parse_eval_string(&raw)));
            });
            out.push(st);
        }
        out
    })?;
    let expected = statuses
        .iter()
        .filter(|s| !s.suspended && s.detail.is_empty())
        .count();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(6);
    let mut received = 0usize;
    while received < expected {
        let Some(remaining) = deadline.checked_duration_since(std::time::Instant::now()) else {
            break;
        };
        match rx.recv_timeout(remaining) {
            Ok((key, raw)) => {
                received += 1;
                if let Some(st) = statuses.iter_mut().find(|s| s.label == key) {
                    if let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) {
                        st.composer = v.get("composer").and_then(|x| x.as_bool()).unwrap_or(false);
                        st.busy = v.get("busy").and_then(|x| x.as_bool()).unwrap_or(false);
                        st.approval = v.get("approval").and_then(|x| x.as_bool()).unwrap_or(false);
                        st.approval_safe = v.get("approval_safe").and_then(|x| x.as_bool()).unwrap_or(false);
                        st.approval_detail = v.get("approval_detail").and_then(|x| x.as_str()).unwrap_or("").chars().take(260).collect();
                        st.approval_count = v.get("approval_count").and_then(|x| x.as_u64()).unwrap_or(if st.approval { 1 } else { 0 });
                        st.approval_safe_count = v.get("approval_safe_count").and_then(|x| x.as_u64()).unwrap_or(if st.approval_safe { 1 } else { 0 });
                        st.approval_kind = v.get("approval_kind").and_then(|x| x.as_str()).unwrap_or("").chars().take(80).collect();
                        st.expired = v.get("expired").and_then(|x| x.as_bool()).unwrap_or(false);
                        st.email =
                            sanitize_account(v.get("email").and_then(|x| x.as_str()).unwrap_or(""));
                        st.account = st.email.clone();
                        let avatar = sanitize_avatar_url(
                            v.get("avatar_url").and_then(|x| x.as_str()).unwrap_or(""),
                        );
                        if !avatar.is_empty() {
                            st.avatar_url = avatar;
                        }
                    } else {
                        st.detail = "sin datos".into();
                    }
                }
            }
            Err(_) => break,
        }
    }
    // Identidad automática (v0.6.14): cuenta y pfp siempre se
    // actualizan; el nombre manual NO se pisa con el correo.
    let mut changed = false;
    let _ = (|| -> Result<(), String> {
        let mut guard = state.lock().map_err(|_| "Estado bloqueado.".to_string())?;
        for win in guard.windows.iter_mut() {
        for st in statuses.iter().filter(|st| st.window_label == win.label) {
            if let Some(tab) = win.tabs.iter_mut().find(|t| t.label == st.label) {
                if !st.account.is_empty() && tab.account != st.account {
                    tab.account = st.account.clone();
                    changed = true;
                }
                // v0.19: foto real NUNCA se borra porque una ronda
                // no la detectó (causa RD/iniciales). Solo se
                // reemplaza con otra foto real detectada.
                if !tab.avatar_manual && !st.avatar_url.is_empty() && tab.avatar_url != st.avatar_url {
                    tab.avatar_url = st.avatar_url.clone();
                    changed = true;
                }
                if (tab.name.is_empty() || tab.name.contains('@'))
                    && !st.account.is_empty()
                    && tab.name != st.account
                {
                    tab.name = st.account.clone();
                    changed = true;
                }
            }
        }
        }
        Ok(())
    })();
    if changed {
        persist(&app);
    }
    for st in statuses.iter_mut() {
        if st.name.is_empty() || st.name.contains('@') {
            if !st.account.is_empty() {
                st.name = st.account.clone();
            }
        }
    }
    Ok(statuses)
}

/// v0.19 cola de aprobaciones: clic seguro SOLO en tarjeta de
/// permiso de Muse. Revalida en el momento del clic con el mismo
/// filtro duro de STATUS_JS (botón exacto once/approve, contexto
/// permiso, cero pago/login/password/2FA/compra/borrado, nunca
/// always). Incierto = no clic, queda manual. Un intento por llamada.
const APPROVE_JS: &str = r#"
(() => {
  try {
    const FORBIDDEN = /(pay\s|payment|pago|pagar|checkout|purchase|comprar|compra|credit card|debit card|card number|tarjeta de cr[eé]dito|tarjeta de d[eé]bito|billing|facturaci|password|contrase|2fa|two.factor|verification code|c[oó]digo de verificaci|one-time code|delete|borrar|eliminar|remove account|transfer money|enviar dinero|enter your credentials|sign in with|log in with|iniciar sesi[oó]n con|inicia sesi[oó]n con)/i;
    const labelOf = (b) => (b.innerText || b.getAttribute('aria-label') || '').trim().replace(/\s+/g, ' ').toLowerCase();
    const ctxOf = (btn) => {
      let node = btn; let best = '';
      for (let d = 0; d < 10 && node; d++) {
        node = node.parentElement;
        if (!node) break;
        const txt = (node.innerText || '').trim().replace(/\s+/g, ' ');
        if (txt.length >= 12 && txt.length <= 2400) {
          best = txt;
          if (/needs review|signed-in browser|wants to start|permission|permiso|necesita revisi/i.test(txt)) break;
        }
        if (txt.length > 2400) break;
      }
      return best;
    };
    // v0.20: elemento real con tamaño >0 aunque esté bajo el fold
    // del contenedor (beats/ghl): no exigir dentro del viewport.
    const btns = [...document.querySelectorAll('button, [role="button"], a')].filter((b) => {
      const r = b.getBoundingClientRect();
      return r.width >= 8 && r.height >= 8 && !b.disabled;
    });
    const cards = [];
    for (const b of btns) {
      const label = labelOf(b);
      let kind = '';
      if (/^(use browser|usar navegador|usar el navegador)$/.test(label)) kind = 'use-browser';
      else if (/^(review|revisar)$/.test(label)) kind = 'review';
      else if (/^(approve|allow|aprobar|permitir)(\s+(once|una vez))?$/.test(label)) kind = 'permission';
      else if (/^(approve|allow|aprobar|permitir)(\s+(always|siempre))$/.test(label)) kind = 'always';
      else continue;
      const ctx = ctxOf(b);
      let safe = false; let reason = 'contexto-incierto-manual';
      if (kind === 'always') reason = 'solo-always-manual';
      else if (!ctx) reason = 'sin-contexto-manual';
      else if (FORBIDDEN.test(ctx)) reason = 'contexto-prohibido-manual';
      else if (kind === 'use-browser' && /(needs review|signed-in browser|wants to start|necesita revisi|usar tu navegador|navegador con sesi)/i.test(ctx)) { safe = true; reason = 'needs-review-browser'; }
      else if (kind === 'review' && /(a task needs review|task needs review|needs review|una tarea necesita revisi|necesita revisi)/i.test(ctx)) { safe = true; reason = 'task-needs-review'; }
      else if (kind === 'permission' && /(permission|permiso|approve|approval|aprobaci|allow|permitir|tool|herramienta|access|acceso|wants to|quiere|request|solicitud)/i.test(ctx)) { safe = true; reason = 'permiso'; }
      // Review suelto sin barra "needs review" no es tarjeta.
      if (kind === 'review' && !/(needs review|necesita revisi)/i.test(ctx)) continue;
      cards.push({ btn: b, label, kind, ctx, safe, reason });
    }

    const direct = cards.find((c) => c.safe && c.kind !== 'review');
    const review = cards.find((c) => c.safe && c.kind === 'review');
    const target = direct || review;
    if (!target) {
      if (!cards.length) return 'skipped:sin-tarjetas';
      return 'skipped:' + ([...new Set(cards.map((c) => c.reason))].join(',') || 'manual');
    }
    target.btn.click();
    return 'clicked:' + target.kind + ':' + target.label;
  } catch (e) { return 'error:' + String(e); }
})()
"#;

#[tauri::command]
async fn approve_tab(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    window_label: String,
    label: String,
) -> Result<String, String> {
    let tab = with_window(&state, &window_label, |win| {
        win.tabs.iter().find(|t| t.label == label).cloned()
    })?
    .ok_or_else(|| "Ese contenedor ya no existe.".to_string())?;
    if tab.suspended {
        return Ok("skipped:suspendido".into());
    }
    let _gate = acquire_heavy(&app, "approve", &label);
    // v0.20: un contenedor puede traer varias tarjetas (esmy x2).
    // Clic seguro, espera, re-escanea; "Review" abre la tarjeta y
    // el siguiente ciclo clica "Use browser" si pasa el filtro.
    // Máx 12 ciclos, cooldown entre clics, nunca doble Review.
    let mut clicked = 0u64;
    let mut review_clicks = 0u64;
    let mut last = "skipped:sin-tarjetas".to_string();
    for _ in 0..12 {
        let (tx, rx) = std::sync::mpsc::channel::<String>();
        let active = tab.active_label();
        let injected = on_main(&app, move |app| {
            let Some(wv) = app.get_webview(&active) else {
                return "skipped:no-existe".to_string();
            };
            match wv.url() {
                Ok(url) if is_muse_url(&url) => {}
                _ => return "skipped:no-muse".to_string(),
            }
            match wv.eval_with_callback(APPROVE_JS, move |raw| {
                let _ = tx.send(parse_eval_string(&raw));
            }) {
                Ok(()) => "injected".to_string(),
                Err(_) => "error:no-se-pudo-inyectar".to_string(),
            }
        })?;
        if injected != "injected" {
            last = injected;
            break;
        }
        last = rx
            .recv_timeout(std::time::Duration::from_secs(4))
            .unwrap_or_else(|_| "error:timeout".to_string());
        if last.starts_with("clicked:review") {
            review_clicks += 1;
            if review_clicks > 2 {
                last = "skipped:review-sin-use-browser".into();
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(900));
            continue;
        }
        if last.starts_with("clicked:") {
            clicked += 1;
            review_clicks = 0;
            std::thread::sleep(std::time::Duration::from_millis(700));
            continue;
        }
        break;
    }
    if clicked > 0 {
        Ok(format!("clicked:{clicked}"))
    } else {
        Ok(last)
    }
}

/// v0.20 cola global: Abrir enfoca el contenedor correcto aunque
/// viva en otra ventana Hub (foco de esa ventana + set_focus ahí).
#[tauri::command]
async fn focus_approval_container(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    window_label: String,
    label: String,
) -> Result<String, String> {
    let found = with_window(&state, &window_label, |win| {
        let ok = win.tabs.iter().any(|t| t.label == label);
        if ok {
            win.focused_label = Some(label.clone());
            win.cards_mode = false;
        }
        ok
    })?;
    if !found {
        return Ok("skipped:no-existe".into());
    }
    schedule_relayout(&app, &window_label);
    if let Some(window) = app.get_window(&window_label) {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
    Ok("focused".into())
}

/// % de uso semanal por contenedor (pedido Damian 2026-12-22).
/// Fuente real: muse.ai no tiene API pública de uso; el dato
/// vive en Settings → General → Usage y lo sirve la server action
/// `fetchSubscriptionAction` del diálogo de Settings (POST
/// same-origin a `/`, header Next-Action, body
/// `[{"includeAgreement":false}]`, respuesta text/x-component con
/// `percentUsed` y `resetsAt`). El ID de la action cambia en cada
/// deploy: se descubre buscando `fetchSubscriptionAction` en los
/// chunks `_next/static/...` de la propia página (sin cookies en
/// los chunks estáticos) y se reusa en los demás contenedores.
/// Todo corre DENTRO de cada webview con su sesión; ninguna cookie
/// sale del contenedor. Si Settings ya está abierto, se lee el
/// "% used" del DOM y no se hace POST.
#[derive(Serialize, Clone)]
struct TabUsage {
    label: String,
    percent_used: Option<f64>,
    resets_at: i64,
    detail: String,
}

static USAGE_ACTION_ID: Mutex<Option<String>> = Mutex::new(None);
static USAGE_RUNNING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

const USAGE_JS: &str = r#"
(() => {
  const KNOWN = __ACTION_ID_JSON__;
  window.__museHubUsage = { state: 'pending', detail: '' };
  const done = (o) => { window.__museHubUsage = o; };
  (async () => {
    try {
      if (!(location.hostname === 'muse.ai' || location.hostname.endsWith('.muse.ai'))) {
        return done({ state: 'error', detail: 'no-muse' });
      }
      const text = (document.body && document.body.innerText || '');
      if (/weekly limit|usage|uso semanal/i.test(text)) {
        const m = text.match(/(\d{1,3})\s*%\s*(?:used|usado)/i);
        if (m) return done({ state: 'ok', percentUsed: Math.min(100, +m[1]), resetsAt: 0, actionId: KNOWN || '', detail: 'settings-dom' });
      }
      const parse = (t) => {
        const pm = t.match(/percentUsed\\?"?\s*:\s*([0-9]+(?:\.[0-9]+)?)/);
        if (!pm) return null;
        const rm = t.match(/resetsAt\\?"?\s*:\s*([0-9]{9,})/);
        return {
          percentUsed: Math.max(0, Math.min(100, parseFloat(pm[1]))),
          resetsAt: rm ? parseInt(rm[1], 10) : 0,
        };
      };
      const tryId = async (id) => {
        if (!id) return null;
        const r = await fetch('/', {
          method: 'POST',
          credentials: 'same-origin',
          headers: { 'Next-Action': id, 'Content-Type': 'text/plain;charset=UTF-8' },
          body: '[{"includeAgreement":false}]',
        });
        if (r.status === 429) return { rateLimited: true, status: 429 };
        const p = parse(await r.text());
        if (p) return { ...p, actionId: id, status: r.status };
        return { stale: [400, 404, 409].includes(r.status), status: r.status };
      };
      let res = await tryId(KNOWN || window.__museHubUsageActionId || '');
      if (res && res.percentUsed !== undefined) return done({ state: 'ok', ...res, detail: 'server-action' });
      if (res && res.rateLimited) return done({ state: 'error', detail: 'rate-limit' });
      // Descubrimiento del ID (cambia por deploy): chunks de la
      // página + chunks que esos chunks referencian (loader de
      // Settings), acotado y en lotes chicos.
      const seen = new Set();
      const queue = [];
      const add = (u) => {
        try {
          const abs = new URL(u, location.origin).pathname;
          if (/_next\/static\/(?:immutable\/)?chunks\/.+\.js$/.test(abs)
            && !seen.has(abs) && seen.size < 224) {
            seen.add(abs);
            queue.push(abs);
          }
        } catch (e) { /* URL inválida: fuera */ }
      };
      const harvest = (t) => {
        const un = t.replace(/\\\//g, '/');
        for (const m of un.matchAll(/_next\/static\/(?:immutable\/)?chunks\/[A-Za-z0-9._\/-]+\.js/g)) add('/' + m[0]);
        for (const m of un.matchAll(/(?:^|["'(])((?:static\/)?chunks\/[A-Za-z0-9._\/-]+\.js)/g)) {
          add('/_next/' + (m[1].startsWith('static/') ? m[1] : 'static/' + m[1]));
        }
      };
      document.querySelectorAll('script[src]').forEach((s) => add(s.getAttribute('src')));
      try {
        const html = await (await fetch('/', { credentials: 'same-origin' })).text();
        harvest(html);
      } catch (e) { /* sin HTML igual se intenta con los scripts */ }
      const findId = (t) => {
        let idx = t.indexOf('fetchSubscriptionAction');
        while (idx >= 0) {
          const from = Math.max(0, idx - 500);
          const win = t.slice(from, idx + 500);
          const ids = [...win.matchAll(/[0-9a-f]{40,}/gi)]
            .map((m) => ({ id: m[0], dist: Math.abs(from + m.index - idx) }));
          if (ids.length) {
            ids.sort((a, b) => a.dist - b.dist);
            return ids[0].id;
          }
          idx = t.indexOf('fetchSubscriptionAction', idx + 1);
        }
        return '';
      };
      let found = '';
      while (queue.length && !found) {
        const batch = queue.splice(0, 6);
        const texts = await Promise.all(batch.map(async (u) => {
          try {
            const r = await fetch(u, { credentials: 'omit' });
            return r.ok ? await r.text() : '';
          } catch (e) { return ''; }
        }));
        for (const t of texts) {
          if (!t) continue;
          found = findId(t);
          if (found) break;
          harvest(t);
        }
      }
      if (!found) return done({ state: 'error', detail: 'action-no-encontrada' });
      window.__museHubUsageActionId = found;
      res = await tryId(found);
      if (res && res.percentUsed !== undefined) return done({ state: 'ok', ...res, detail: 'server-action-descubierta' });
      if (res && res.rateLimited) return done({ state: 'error', detail: 'rate-limit', actionId: found });
      return done({ state: 'error', detail: 'sin-percentUsed-' + ((res && res.status) || '?'), actionId: found });
    } catch (e) {
      done({ state: 'error', detail: String((e && e.message) || e).slice(0, 120) });
    }
  })();
  return 'pending';
})()
"#;

/// Lee el % de uso de cada contenedor muse.ai de la ventana,
/// UNO por vez con pausa (anti-crash y anti rate-limit: si un
/// contenedor responde 429 se corta la ronda). El descubrimiento
/// del action ID lo hace el primer contenedor que lo necesite;
/// los demás reusan el ID cacheado y solo hacen el POST.
#[tauri::command]
async fn check_tabs_usage(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    window_label: String,
) -> Result<Vec<TabUsage>, String> {
    if USAGE_RUNNING
        .compare_exchange(
            false,
            true,
            std::sync::atomic::Ordering::SeqCst,
            std::sync::atomic::Ordering::SeqCst,
        )
        .is_err()
    {
        return Ok(Vec::new()); // ya hay una ronda corriendo
    }
    let result = check_tabs_usage_inner(&app, &state, &window_label);
    USAGE_RUNNING.store(false, std::sync::atomic::Ordering::SeqCst);
    result
}

fn check_tabs_usage_inner(
    app: &AppHandle,
    state: &State<'_, Mutex<AppState>>,
    window_label: &str,
) -> Result<Vec<TabUsage>, String> {
    let tabs: Vec<TabInfo> = with_window(state, window_label, |win| win.tabs.clone())?;
    let mut out: Vec<TabUsage> = Vec::new();
    let mut rate_limited = false;
    for tab in &tabs {
        let mut usage = TabUsage {
            label: tab.label.clone(),
            percent_used: None,
            resets_at: 0,
            detail: String::new(),
        };
        if tab.suspended {
            usage.detail = "suspendida".into();
            out.push(usage);
            continue;
        }
        if rate_limited {
            usage.detail = "rate-limit-espera".into();
            out.push(usage);
            continue;
        }
        let known_id = USAGE_ACTION_ID
            .lock()
            .map(|g| g.clone().unwrap_or_default())
            .unwrap_or_default();
        let js = USAGE_JS.replace(
            "__ACTION_ID_JSON__",
            &serde_json::to_string(&known_id).unwrap_or_else(|_| "\"\"".into()),
        );
        let label = tab.active_label();
        let label2 = label.clone();
        let started = on_main(app, move |app| {
            app.get_webview(&label2).map(|wv| wv.eval(js).is_ok()).unwrap_or(false)
        })
        .unwrap_or(false);
        if !started {
            usage.detail = "no-existe".into();
            out.push(usage);
            continue;
        }
        // eval no espera promesas: sondear el resultado en la página.
        // Con descubrimiento de chunks la primera vez tarda más.
        let timeout = if known_id.is_empty() {
            std::time::Duration::from_secs(60)
        } else {
            std::time::Duration::from_secs(20)
        };
        let deadline = std::time::Instant::now() + timeout;
        loop {
            std::thread::sleep(std::time::Duration::from_millis(300));
            let (tx, rx) = std::sync::mpsc::channel::<String>();
            let label3 = label.clone();
            let _ = on_main(app, move |app| {
                if let Some(wv) = app.get_webview(&label3) {
                    let _ = wv.eval_with_callback(
                        "JSON.stringify(window.__museHubUsage || {state:'pending'})",
                        move |raw| {
                            let _ = tx.send(parse_eval_string(&raw));
                        },
                    );
                }
            });
            let raw = rx
                .recv_timeout(std::time::Duration::from_secs(3))
                .unwrap_or_default();
            let value = serde_json::from_str::<serde_json::Value>(&raw)
                .unwrap_or(serde_json::Value::Null);
            let state_str = value.get("state").and_then(|x| x.as_str()).unwrap_or("");
            if state_str == "ok" || state_str == "error" {
                if let Some(id) = value.get("actionId").and_then(|x| x.as_str()) {
                    if id.len() >= 40 {
                        if let Ok(mut guard) = USAGE_ACTION_ID.lock() {
                            *guard = Some(id.to_string());
                        }
                    }
                }
                usage.detail = value
                    .get("detail")
                    .and_then(|x| x.as_str())
                    .unwrap_or("")
                    .to_string();
                if state_str == "ok" {
                    usage.percent_used = value
                        .get("percentUsed")
                        .and_then(|x| x.as_f64())
                        .map(|p| p.clamp(0.0, 100.0));
                    usage.resets_at = value.get("resetsAt").and_then(|x| x.as_i64()).unwrap_or(0);
                }
                if usage.detail == "rate-limit" {
                    rate_limited = true;
                }
                break;
            }
            if std::time::Instant::now() >= deadline {
                usage.detail = "timeout".into();
                break;
            }
        }
        out.push(usage);
        // Pausa entre contenedores: nunca 25 POST de golpe.
        std::thread::sleep(std::time::Duration::from_millis(400));
    }
    Ok(out)
}

/// v0.9.4 anti-crash: acciones masivas ESCALONADAS, una webview
/// por vez con pausa según cantidad. Antes recargar/abrir URL en
/// 25 a la vez en el hilo principal saturaba memoria y crasheaba
/// haciendo mucho al mismo tiempo. Una sola acción masiva a la vez.
fn bulk_pause_ms(total: usize) -> u64 { if total > 25 { 650 } else if total > 10 { 450 } else { 250 } }
fn bulk_staggered(app: &AppHandle, jobs: Vec<(String, Option<String>)>, what: &str) -> Result<u32, String> {
    if jobs.is_empty() { return Ok(0); }
    let n = jobs.len() as u32;
    let handle = app.clone();
    let what = what.to_string();
    let labels: Vec<String> = jobs.iter().map(|(l,_)| l.clone()).collect();
    let key = coalesce_key(&format!("bulk-{what}"), &labels);
    // v0.9.11: cola global, duplicado rápido se coalesce, bulk
    // distintos esperan turno en vez de correr en paralelo.
    enqueue_heavy(&key, move || {
        hub_log(&handle, &format!("bulk {what} inicio n={}", jobs.len()));
        let pause = bulk_pause_ms(jobs.len());
        for (label, url) in &jobs {
            let _gate = acquire_heavy(&handle, &format!("bulk-{what}"), label);
            let label = label.clone(); let url = url.clone();
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let _ = on_main(&handle, move |app| {
                    if let Some(wv) = app.get_webview(&label) {
                        match &url {
                            Some(u) => { if let Ok(parsed) = tauri::Url::parse(u) { let _ = wv.navigate(parsed); } }
                            None => { let _ = wv.reload(); }
                        }
                    }
                });
            }));
            std::thread::sleep(std::time::Duration::from_millis(pause));
        }
        hub_log(&handle, &format!("bulk {what} fin"));
    });
    Ok(n)
}

#[tauri::command]
async fn reload_all(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    window_label: String,
) -> Result<u32, String> {
    let jobs: Vec<(String, Option<String>)> = with_window(&state, &window_label, |win| {
        win.tabs.iter().filter(|t| !t.suspended).map(|t| (t.active_label(), None)).collect()
    })?;
    bulk_staggered(&app, jobs, "recargar")
}

/// v0.9.4 Reiniciar todas: navega cada pestaña a su URL guardada,
/// una por una (sesión intacta), para destrabar sin cerrar nada.
#[tauri::command]
async fn restart_all_tabs(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    window_label: String,
) -> Result<u32, String> {
    let jobs: Vec<(String, Option<String>)> = with_window(&state, &window_label, |win| {
        win.tabs.iter().filter(|t| !t.suspended)
            .map(|t| (t.active_label(), Some(t.all_inners().into_iter().find(|(id,_,_)| *id == t.inner_active).map(|(_,_,u)| u).unwrap_or_else(|| t.url.clone())))).collect()
    })?;
    bulk_staggered(&app, jobs, "reiniciar")
}

#[tauri::command]
async fn open_url_all(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    window_label: String,
    url: String,
) -> Result<u32, String> {
    let url = normalize_url(&url)?;
    let tabs: Vec<TabInfo> = with_window(&state, &window_label, |win| win.tabs.clone())?;
    let jobs: Vec<(String, Option<String>)> = tabs.iter()
        .map(|t| (t.active_label(), Some(url.to_string()))).collect();
    let n = bulk_staggered(&app, jobs, "abrir-url-todas")?;
    let _ = with_window(&state, &window_label, |win| {
        for tab in win.tabs.iter_mut() {
            // URL nueva en la tab activa de cada contenedor (v0.6.19).
            if tab.inner_active == 0 {
                tab.url = url.to_string();
            } else if let Some(inner) = tab.inner_tabs.iter_mut().find(|t| t.id == tab.inner_active)
            {
                inner.url = url.to_string();
            }
            tab.suspended = false;
        }
    });
    record_history_app(&app, url.as_str(), "", "Abierta en todas", &window_label);
    persist(&app);
    Ok(n)
}

/// Cerrar duplicadas (v0.6.6): SOLO misma URL + mismo nombre/correo.
/// Nunca por URL sola: 25 cuentas Muse comparten muse.ai.
#[tauri::command]
async fn close_duplicates(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    window_label: String,
) -> Result<u32, String> {
    let (removed, win_index, win_title): (Vec<TabInfo>, u64, String) =
        with_window(&state, &window_label, |win| {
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
            normalize_positions(&mut win.tabs);
            win.search_preview_labels
                .retain(|l| win.tabs.iter().any(|t| &t.label == l));
            (removed, win.index, win.title.clone())
        })?;
    if let Ok(mut guard) = state.lock() {
        for tab in removed.iter().rev() {
            guard.record_closed(&window_label, win_index, &win_title, "", tab.clone());
        }
    }
    let count = removed.len() as u32;
    if count > 0 {
        on_main(&app, move |app| {
            for tab in &removed {
                for (_, l, _) in tab.all_inners() {
                    invalidate_layout_cache(Some(&l));
                    if let Some(wv) = app.get_webview(&l) {
                        let _ = wv.close();
                    }
                }
            }
        })?;
        schedule_relayout(&app, &window_label);
        persist(&app);
    }
    Ok(count)
}

#[tauri::command]
async fn duplicate_tab(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    window_label: String,
    label: String,
) -> Result<u64, String> {
    let (tab, index) = with_window(&state, &window_label, |win| {
        let source = win.tabs.iter().find(|t| t.label == label).cloned();
        match (source, win.free_slot()) {
            (Some(src), Some(slot)) => {
                let tab = TabInfo {
                    slot,
                    position: win.tabs.len() as u64 + 1,
                    label: tab_label(&win.label, slot),
                    zoom: src.zoom,
                    url: src.url,
                    profile_index: 0,
                    profile_slot: 0,
                    name: String::new(),
                    account: String::new(),
                    avatar_url: String::new(),
                    avatar_manual: false,
                    tag: src.tag,
                    group_id: src.group_id,
                    color: src.color,
                    muted: src.muted,
                    suspended: false,
                    inner_tabs: Vec::new(),
                    inner_active: 0,
                    inner_next: 1,
                    notes: Vec::new(),
                };
                win.tabs.push(tab.clone());
                normalize_positions(&mut win.tabs);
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

/// v0.9.2 avatar manual: subir imagen (data:image) o URL https;
/// vacío = quitar y volver a detección automática/iniciales.
#[tauri::command]
async fn set_tab_avatar(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    window_label: String,
    label: String,
    avatar_url: String,
) -> Result<(), String> {
    let clean = sanitize_avatar_url(&avatar_url);
    if !avatar_url.trim().is_empty() && clean.is_empty() {
        return Err("Esa imagen no sirve (usa PNG/JPG/WebP o URL https).".into());
    }
    with_window(&state, &window_label, |win| {
        if let Some(tab) = win.tabs.iter_mut().find(|t| t.label == label) {
            tab.avatar_manual = !clean.is_empty();
            tab.avatar_url = clean;
        }
    })?;
    persist(&app);
    Ok(())
}

/// v0.9.2 toolbar responsive: el frontend mide su alto real al
/// envolver botones (ventana angosta/ancha) y Rust posiciona
/// webviews debajo de ese alto exacto, sin cortes ni solapes.
#[tauri::command]
async fn set_control_bar_height(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    window_label: String,
    height: f64,
) -> Result<f64, String> {
    if !height.is_finite() { return Err("Alto inválido.".into()); }
    let applied = with_window(&state, &window_label, |win| {
        let next = height.clamp(36.0, if win.toolkit_collapsed { CONTROL_BAR_COLLAPSED } else { CONTROL_BAR_EXPANDED }); // v0.9.4 máximo 2 filas
        let changed = (win.bar_h_measured - next).abs() > 1.0;
        win.bar_h_measured = next;
        (next, changed)
    })?;
    if applied.1 { schedule_relayout(&app, &window_label); }
    Ok(applied.0)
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
    let solo_title = with_window(&state, &window_label, |win| {
        if let Some(tab) = win.tabs.iter_mut().find(|t| t.label == label) {
            tab.name = name.chars().take(120).collect();
            tab.tag = tag.chars().take(60).collect();
            tab.color = if color.starts_with('#') && color.len() <= 9 {
                color
            } else {
                String::new()
            };
        }
        // v0.7.0 renombrar contenedor: si vive en ventana
        // independiente, el título de la ventana sigue su nombre.
        if win.label.starts_with("solo-") {
            if let Some(tab) = win.tabs.iter().find(|t| t.label == label) {
                let raw = if !tab.name.trim().is_empty() {
                    tab.name.trim().to_string()
                } else if !tab.account.trim().is_empty() {
                    tab.account.trim().to_string()
                } else {
                    "Contenedor".to_string()
                };
                win.title = raw.chars().take(60).collect();
                return Some(win.title.clone());
            }
        }
        None
    })?;
    if let Some(title) = solo_title {
        let label2 = window_label.clone();
        let _ = on_main(&app, move |app| {
            if let Some(window) = app.get_window(&label2) {
                let _ = window.set_title(&format!("Muse Hub — {title}"));
            }
        });
    }
    persist(&app);
    Ok(())
}

#[tauri::command]
async fn suspend_tab(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    window_label: String,
    label: String,
    suspend: bool,
) -> Result<(), String> {
    // Suspender/reanudar todas las tabs internas, cada una vuelve
    // a su propia URL (v0.6.19).
    let pairs: Vec<(String, String)> = with_window(&state, &window_label, |win| {
        let mut pairs = Vec::new();
        if let Some(tab) = win.tabs.iter_mut().find(|t| t.label == label) {
            tab.suspended = suspend;
            pairs = tab
                .all_inners()
                .into_iter()
                .map(|(_, l, u)| (l, u))
                .collect();
        }
        pairs
    })?;
    on_main(&app, move |app| {
        for (l, url) in &pairs {
            if let Some(wv) = app.get_webview(l) {
                let target = if suspend {
                    tauri::Url::parse("about:blank").map_err(|e| e.to_string())?
                } else {
                    normalize_url(url)?
                };
                let _ = wv.navigate(target);
            }
        }
        Ok::<(), String>(())
    })??;
    persist(&app);
    Ok(())
}

#[tauri::command]
async fn suspend_inactive(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    window_label: String,
) -> Result<u32, String> {
    let labels: Vec<String> = with_window(&state, &window_label, |win| {
        let keep = win
            .focused_label
            .clone()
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
async fn set_tab_muted(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    window_label: String,
    label: String,
    muted: bool,
) -> Result<(), String> {
    // Silencio a todas las tabs internas (v0.6.19).
    let labels: Vec<String> = with_window(&state, &window_label, |win| {
        let mut labels = Vec::new();
        if let Some(tab) = win.tabs.iter_mut().find(|t| t.label == label) {
            tab.muted = muted;
            labels = tab.all_inners().into_iter().map(|(_, l, _)| l).collect();
        }
        labels
    })?;
    on_main(&app, move |app| {
        for l in &labels {
            if let Some(wv) = app.get_webview(l) {
                let _ = wv.eval(if muted { MUTE_JS } else { UNMUTE_JS });
            }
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
            if win.tabs.len() >= MAX_TABS {
                break;
            }
            let Ok(url) = normalize_url(raw) else {
                continue;
            };
            let Some(slot) = win.free_slot() else { break };
            let mut tab = TabInfo::new(slot, tab_label(&win.label, slot), url.to_string());
            tab.position = win.tabs.len() as u64 + 1;
            if let Some(name) = names.get(i) {
                tab.name = name.chars().take(120).collect();
            }
            win.tabs.push(tab.clone());
            jobs.push(tab);
        }
        normalize_positions(&mut win.tabs);
        (jobs, win.index)
    })?;
    let opened = jobs.len() as u32;
    if opened > 0 {
        spawn_tabs_staggered(&app, &window_label, &jobs, index);
        for job in &jobs {
            record_history_app(&app, &job.url, &job.name, "Pestaña nueva", &window_label);
        }
        persist(&app);
    }
    Ok(opened)
}

/// Grupo elegido (v0.6.15, filtro de cuadrícula v0.7.1): queda
/// activo (persistente por ventana), la cuadrícula muestra SOLO
/// ese grupo, filtra lista/búsqueda y el broadcast va solo a sus
/// bots. "" = Todos. El dropdown ↗ Ventana de grupo se queda.
#[tauri::command]
async fn set_active_group(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    window_label: String,
    group_id: String,
) -> Result<String, String> {
    let applied = {
        let mut guard = state.lock().map_err(|_| "Estado bloqueado.".to_string())?;
        if !group_id.is_empty() && !guard.groups.iter().any(|g| g.id == group_id) {
            return Err("Ese grupo no existe.".into());
        }
        let win = guard
            .windows
            .iter_mut()
            .find(|w| w.label == window_label)
            .ok_or_else(|| "Esa ventana ya no existe.".to_string())?;
        win.active_group_id = group_id;
        win.scroll_y = 0.0;
        win.active_group_id.clone()
    };
    persist(&app);
    schedule_relayout(&app, &window_label);
    Ok(applied)
}

/// Asignar bots a un grupo persistente (v0.6.15). Solo cambia la
/// etiqueta de grupo en state.json; perfil/cookies no se tocan.
#[tauri::command]
async fn assign_tab_group(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    window_label: String,
    labels: Vec<String>,
    group_id: String,
) -> Result<u32, String> {
    let changed = {
        let mut guard = state.lock().map_err(|_| "Estado bloqueado.".to_string())?;
        if !group_id.is_empty() && !guard.groups.iter().any(|g| g.id == group_id) {
            return Err("Ese grupo no existe.".into());
        }
        let win = guard
            .windows
            .iter_mut()
            .find(|w| w.label == window_label)
            .ok_or_else(|| "Esa ventana ya no existe.".to_string())?;
        let mut n = 0u32;
        for tab in win.tabs.iter_mut() {
            if labels.contains(&tab.label) {
                tab.group_id = group_id.clone();
                n += 1;
            }
        }
        n
    };
    persist(&app);
    // v0.7.1: si la cuadrícula está filtrada por grupo, reasignar
    // puede sacar/meter contenedores del filtro al instante.
    schedule_relayout(&app, &window_label);
    Ok(changed)
}

#[tauri::command]
async fn create_bot_group(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    name: String,
    color: String,
) -> Result<String, String> {
    let name: String = name.trim().chars().take(40).collect();
    if name.is_empty() {
        return Err("Escribe el nombre del grupo.".into());
    }
    let base: String = name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .trim_matches('-')
        .chars()
        .take(32)
        .collect();
    let base = if base.is_empty() {
        "grupo".to_string()
    } else {
        base
    };
    let id = {
        let mut guard = state.lock().map_err(|_| "Estado bloqueado.".to_string())?;
        if guard
            .groups
            .iter()
            .any(|g| g.name.eq_ignore_ascii_case(&name))
        {
            return Err("Ya existe un grupo con ese nombre.".into());
        }
        let mut id = base.clone();
        let mut n = 2;
        while guard.groups.iter().any(|g| g.id == id) {
            id = format!("{base}-{n}");
            n += 1;
        }
        guard.groups.push(BotGroup {
            id: id.clone(),
            name,
            color: if color.starts_with('#') && color.len() <= 9 {
                color
            } else {
                "#A259FF".into()
            },
        });
        id
    };
    persist(&app);
    Ok(id)
}

/// Renombrar/recolorear un grupo (v0.6.22): el id no cambia, así
/// bots asignados, ventana del grupo y sesiones quedan intactos.
/// El título guardado de su ventana sigue el nombre nuevo.
#[tauri::command]
async fn update_bot_group(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    group_id: String,
    name: String,
    color: String,
) -> Result<String, String> {
    let name: String = name.trim().chars().take(40).collect();
    if name.is_empty() {
        return Err("Escribe el nombre del grupo.".into());
    }
    {
        let mut guard = state.lock().map_err(|_| "Estado bloqueado.".to_string())?;
        if guard
            .groups
            .iter()
            .any(|g| g.id != group_id && g.name.eq_ignore_ascii_case(&name))
        {
            return Err("Ya existe un grupo con ese nombre.".into());
        }
        let group = guard
            .groups
            .iter_mut()
            .find(|g| g.id == group_id)
            .ok_or_else(|| "Ese grupo no existe.".to_string())?;
        group.name = name.clone();
        if color.starts_with('#') && color.len() <= 9 {
            group.color = color;
        }
        for win in guard.windows.iter_mut() {
            if win.group_id == group_id {
                win.title = name.clone();
            }
        }
    }
    persist(&app);
    Ok(name)
}

/// Borrar un grupo (v0.6.22), incluidos los de fábrica: sus bots
/// quedan sin grupo (sesión intacta), ninguna ventana lo deja
/// activo y su ventana propia sigue abierta pero ya sin grupo.
/// No reaparece al reabrir: sanitize respeta lo guardado.
#[tauri::command]
async fn delete_bot_group(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    group_id: String,
) -> Result<u32, String> {
    let unassigned = {
        let mut guard = state.lock().map_err(|_| "Estado bloqueado.".to_string())?;
        let before = guard.groups.len();
        guard.groups.retain(|g| g.id != group_id);
        if guard.groups.len() == before {
            return Err("Ese grupo no existe.".into());
        }
        let mut n = 0u32;
        for win in guard.windows.iter_mut() {
            if win.group_id == group_id {
                win.group_id.clear();
            }
            if win.active_group_id == group_id {
                win.active_group_id.clear();
            }
            for tab in win.tabs.iter_mut() {
                if tab.group_id == group_id {
                    tab.group_id.clear();
                    n += 1;
                }
            }
        }
        n
    };
    persist(&app);
    // v0.7.1: borrar el grupo activo limpia el filtro en todas las
    // ventanas; reposicionar para que reaparezcan los contenedores.
    let labels: Vec<String> = {
        let guard = state.lock().map_err(|_| "Estado bloqueado.".to_string())?;
        guard.windows.iter().map(|w| w.label.clone()).collect()
    };
    for label in labels {
        schedule_relayout(&app, &label);
    }
    Ok(unassigned)
}

/// Reordenar grupos (v0.6.22): direction -1 sube, 1 baja. El orden
/// guardado es el orden del dropdown y del panel.
#[tauri::command]
async fn move_bot_group(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    group_id: String,
    direction: i32,
) -> Result<(), String> {
    {
        let mut guard = state.lock().map_err(|_| "Estado bloqueado.".to_string())?;
        let idx = guard
            .groups
            .iter()
            .position(|g| g.id == group_id)
            .ok_or_else(|| "Ese grupo no existe.".to_string())?;
        let target = idx as i32 + direction.signum();
        if target >= 0 && (target as usize) < guard.groups.len() {
            guard.groups.swap(idx, target as usize);
        }
    }
    persist(&app);
    Ok(())
}

/// Abrir/enfocar la ventana propia de un grupo (v0.6.15). Si ya
/// existe, solo la trae al frente. Si no, mueve los bots asignados
/// desde donde estén conservando su perfil original (sesión intacta)
/// a una ventana titulada con el grupo; sin bots asignados abre la
/// ventana vacía del grupo para agregarlos ahí.
#[tauri::command]
async fn open_bot_group(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    group_id: String,
) -> Result<String, String> {
    let (group_name, existing) = {
        let guard = state.lock().map_err(|_| "Estado bloqueado.".to_string())?;
        let group = guard
            .groups
            .iter()
            .find(|g| g.id == group_id)
            .ok_or_else(|| "Ese grupo no existe.".to_string())?;
        (
            group.name.clone(),
            guard
                .windows
                .iter()
                .find(|w| w.group_id == group_id)
                .map(|w| w.label.clone()),
        )
    };
    if let Some(label) = existing {
        if app.get_window(&label).is_some() {
            let label2 = label.clone();
            let _ = on_main(&app, move |app| {
                if let Some(window) = app.get_window(&label2) {
                    let _ = window.show();
                    let _ = window.set_focus();
                }
            });
            return Ok(label);
        }
        // Ventana cerrada pero grupo guardado: recrearla con sus bots
        // y perfiles persistentes, sin mover ni perder sesiones.
        let (jobs, index) = {
            let guard = state.lock().map_err(|_| "Estado bloqueado.".to_string())?;
            let win = guard
                .windows
                .iter()
                .find(|w| w.label == label)
                .ok_or_else(|| "Esa ventana ya no existe.".to_string())?;
            (win.tabs.clone(), win.index)
        };
        let label2 = label.clone();
        let title = format!("Muse Hub — {group_name}");
        on_main(&app, move |app| {
            WebviewWindowBuilder::new(&app, &label2, WebviewUrl::App("index.html".into()))
                .title(title)
                .inner_size(1400.0, 900.0)
                .min_inner_size(800.0, 600.0)
                .build()
                .map(|_| ())
                .map_err(|e| format!("No se pudo recrear la ventana del grupo: {e}"))
        })??;
        watch_resize(&app, &label);
        spawn_tabs_staggered(&app, &label, &jobs, index);
        return Ok(label);
    }
    let index = {
        let guard = state.lock().map_err(|_| "Estado bloqueado.".to_string())?;
        guard.next_group
    };
    let label = format!("grupo-{index}");
    let label2 = label.clone();
    let title = format!("Muse Hub — {group_name}");
    on_main(&app, move |app| {
        WebviewWindowBuilder::new(&app, &label2, WebviewUrl::App("index.html".into()))
            .title(title)
            .inner_size(1400.0, 900.0)
            .min_inner_size(800.0, 600.0)
            .build()
            .map(|_| ())
            .map_err(|e| format!("No se pudo crear la ventana del grupo: {e}"))
    })??;
    let (jobs, moved_labels, source_labels) = {
        let mut guard = state.lock().map_err(|_| "Estado bloqueado.".to_string())?;
        guard.next_group = guard.next_group.max(index + 1);
        let mut moved: Vec<TabInfo> = Vec::new();
        let mut sources: Vec<String> = Vec::new();
        for win in guard.windows.iter_mut() {
            let source_index = win.index;
            let mut keep = Vec::new();
            let mut took = false;
            for tab in win.tabs.drain(..) {
                if tab.group_id == group_id && moved.len() < MAX_TABS {
                    let (p_index, p_slot) = tab.effective_profile(source_index);
                    let mut tab = tab;
                    tab.profile_index = p_index;
                    tab.profile_slot = p_slot;
                    moved.push(tab);
                    took = true;
                } else {
                    keep.push(tab);
                }
            }
            win.tabs = keep;
            if took {
                sources.push(win.label.clone());
                if let Some(f) = &win.focused_label {
                    if !win.tabs.iter().any(|t| &t.label == f) {
                        win.focused_label = None;
                    }
                }
            }
        }
        let moved_labels: Vec<String> = moved.iter().map(|t| t.label.clone()).collect();
        let mut win = WindowState::new(&label, index);
        win.group_id = group_id.clone();
        win.title = group_name.clone();
        win.active_group_id = group_id.clone();
        let mut jobs = Vec::new();
        for (i, mut tab) in moved.into_iter().enumerate() {
            tab.slot = i as u64 + 1;
            tab.position = tab.slot;
            tab.label = tab_label(&label, tab.slot);
            win.tabs.push(tab.clone());
            jobs.push(tab);
        }
        guard.windows.push(win);
        (jobs, moved_labels, sources)
    };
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
    for source in &source_labels {
        schedule_relayout(&app, source);
    }
    persist(&app);
    Ok(label)
}

/// Mueve UN contenedor entre ventanas (v0.7.0) conservando perfil
/// original (sesión), tabs internas, grupo, nombre y zoom. Solo
/// cambian slot/position/label en la ventana destino; el perfil
/// (profile_index/profile_slot) queda fijo para siempre.
/// Devuelve el contenedor ya movido y los labels de webview viejos
/// (principal + internas) para cerrarlos y reabrirlos en destino.
fn transfer_tab(
    state: &mut AppState,
    source_label: &str,
    label: &str,
    target_label: &str,
) -> Result<(TabInfo, Vec<String>), String> {
    if source_label == target_label {
        return Err("El contenedor ya está en esa ventana.".into());
    }
    let source_idx = state
        .windows
        .iter()
        .position(|w| w.label == source_label)
        .ok_or_else(|| "Esa ventana ya no existe.".to_string())?;
    let target_idx = state
        .windows
        .iter()
        .position(|w| w.label == target_label)
        .ok_or_else(|| "La ventana destino ya no existe.".to_string())?;
    if state.windows[target_idx].tabs.len() >= MAX_TABS {
        return Err(format!(
            "La ventana destino ya tiene el máximo de {MAX_TABS} contenedores."
        ));
    }
    let free_slot = state.windows[target_idx]
        .free_slot()
        .ok_or_else(|| "La ventana destino no tiene lugar libre.".to_string())?;
    let source_index = state.windows[source_idx].index;
    let pos = state.windows[source_idx]
        .tabs
        .iter()
        .position(|t| t.label == label)
        .ok_or_else(|| "Ese contenedor ya no existe.".to_string())?;
    let mut tab = state.windows[source_idx].tabs.remove(pos);
    normalize_positions(&mut state.windows[source_idx].tabs);
    if state.windows[source_idx].focused_label.as_deref() == Some(label) {
        state.windows[source_idx].focused_label = None;
    }
    state.windows[source_idx]
        .search_preview_labels
        .retain(|l| l != label);
    let old_labels: Vec<String> = tab.all_inners().into_iter().map(|(_, l, _)| l).collect();
    let (p_index, p_slot) = tab.effective_profile(source_index);
    tab.profile_index = p_index;
    tab.profile_slot = p_slot;
    tab.slot = free_slot;
    tab.position = state.windows[target_idx].tabs.len() as u64 + 1;
    tab.label = tab_label(target_label, free_slot);
    state.windows[target_idx].tabs.push(tab.clone());
    Ok((tab, old_labels))
}

fn close_webviews(app: &AppHandle, labels: &[String]) {
    let labels = labels.to_vec();
    let _ = on_main(app, move |app| {
        for l in &labels {
            invalidate_layout_cache(Some(l));
            if let Some(wv) = app.get_webview(l) {
                let _ = wv.close();
            }
        }
    });
}

/// Sacar un contenedor a su ventana independiente (v0.7.0): ventana
/// "solo-N" con su toolkit pegado, mismo perfil/sesión e internas.
/// Se restaura al reabrir la app; ↩ o cerrar la ventana lo devuelve
/// a su origen (solo_origin).
#[tauri::command]
async fn open_container_window(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    window_label: String,
    label: String,
) -> Result<String, String> {
    if window_label.starts_with("solo-") {
        return Err("Ese contenedor ya está en su ventana independiente.".into());
    }
    let (title, index, collapsed) = {
        let guard = state.lock().map_err(|_| "Estado bloqueado.".to_string())?;
        let win = guard
            .windows
            .iter()
            .find(|w| w.label == window_label)
            .ok_or_else(|| "Esa ventana ya no existe.".to_string())?;
        let tab = win
            .tabs
            .iter()
            .find(|t| t.label == label)
            .ok_or_else(|| "Ese contenedor ya no existe.".to_string())?;
        let raw = if !tab.name.trim().is_empty() {
            tab.name.trim().to_string()
        } else if !tab.account.trim().is_empty() {
            tab.account.trim().to_string()
        } else {
            format!(
                "Contenedor {}",
                if tab.position > 0 {
                    tab.position
                } else {
                    tab.slot
                }
            )
        };
        (
            raw.chars().take(60).collect::<String>(),
            guard.next_group,
            win.toolkit_collapsed,
        )
    };
    let solo_label = format!("solo-{index}");
    let solo2 = solo_label.clone();
    let win_title = format!("Muse Hub — {title}");
    on_main(&app, move |app| {
        WebviewWindowBuilder::new(&app, &solo2, WebviewUrl::App("index.html".into()))
            .title(win_title)
            .inner_size(1150.0, 880.0)
            .min_inner_size(520.0, 440.0)
            .build()
            .map(|_| ())
            .map_err(|e| format!("No se pudo crear la ventana del contenedor: {e}"))
    })??;
    let moved = {
        let mut guard = state.lock().map_err(|_| "Estado bloqueado.".to_string())?;
        if guard.windows.iter().any(|w| w.label == solo_label) {
            Err("Esa ventana ya existe; inténtalo otra vez.".to_string())
        } else {
            guard.next_group = guard.next_group.max(index + 1);
            let mut win = WindowState::new(&solo_label, index);
            win.title = title;
            win.solo_origin = window_label.clone();
            win.toolkit_collapsed = collapsed;
            guard.windows.push(win);
            match transfer_tab(&mut guard, &window_label, &label, &solo_label) {
                Ok(v) => Ok(v),
                Err(e) => {
                    guard.windows.retain(|w| w.label != solo_label);
                    Err(e)
                }
            }
        }
    };
    let (job, old_labels) = match moved {
        Ok(v) => v,
        Err(e) => {
            let solo2 = solo_label.clone();
            let _ = on_main(&app, move |app| {
                if let Some(window) = app.get_window(&solo2) {
                    let _ = window.close();
                }
            });
            return Err(e);
        }
    };
    close_webviews(&app, &old_labels);
    watch_resize(&app, &solo_label);
    spawn_tabs_staggered(&app, &solo_label, &[job], index);
    schedule_relayout(&app, &window_label);
    persist(&app);
    Ok(solo_label)
}

/// Devolver el contenedor de su ventana independiente a su origen
/// (v0.7.0). Si el origen ya no está abierto o está lleno, va a la
/// principal; si tampoco cabe, error y la ventana solo se queda.
/// Mueve TODOS los contenedores de la ventana solo (por si Damian
/// abrió más ahí) y borra su estado; el frontend cierra la ventana.
#[tauri::command]
async fn return_container_window(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    window_label: String,
) -> Result<String, String> {
    if !window_label.starts_with("solo-") {
        return Err("Esa no es una ventana independiente.".into());
    }
    let origin = {
        let guard = state.lock().map_err(|_| "Estado bloqueado.".to_string())?;
        guard
            .windows
            .iter()
            .find(|w| w.label == window_label)
            .map(|w| w.solo_origin.clone())
            .ok_or_else(|| "Esa ventana ya no existe.".to_string())?
    };
    let origin_open =
        !origin.is_empty() && origin != window_label && app.get_window(&origin).is_some();
    let (target, jobs, old_labels, target_index) = {
        let mut guard = state.lock().map_err(|_| "Estado bloqueado.".to_string())?;
        let solo = guard
            .windows
            .iter()
            .find(|w| w.label == window_label)
            .ok_or_else(|| "Esa ventana ya no existe.".to_string())?;
        let count = solo.tabs.len();
        let labels: Vec<String> = solo.tabs.iter().map(|t| t.label.clone()).collect();
        let mut candidates: Vec<String> = Vec::new();
        if origin_open {
            candidates.push(origin.clone());
        }
        if !candidates.iter().any(|c| c == "main") {
            candidates.push("main".to_string());
        }
        let target = candidates
            .into_iter()
            .find(|c| {
                guard
                    .windows
                    .iter()
                    .any(|w| &w.label == c && w.tabs.len() + count <= MAX_TABS)
            })
            .ok_or_else(|| {
                "La ventana de destino está llena; libera un lugar y reintenta.".to_string()
            })?;
        let mut jobs = Vec::new();
        let mut old_labels = Vec::new();
        for label in &labels {
            let (job, old) = transfer_tab(&mut guard, &window_label, label, &target)?;
            jobs.push(job);
            old_labels.extend(old);
        }
        guard.windows.retain(|w| w.label != window_label);
        let target_index = guard
            .windows
            .iter()
            .find(|w| w.label == target)
            .map(|w| w.index)
            .unwrap_or(1);
        (target, jobs, old_labels, target_index)
    };
    close_webviews(&app, &old_labels);
    spawn_tabs_staggered(&app, &target, &jobs, target_index);
    schedule_relayout(&app, &target);
    persist(&app);
    // v0.7.3: Rust cierra la ventana solo (el frontend no tenía
    // permiso core:window:allow-close/destroy y la ventana se
    // quedaba abierta aunque el contenedor ya había regresado).
    let solo = window_label.clone();
    let _ = on_main(&app, move |app| {
        if let Some(window) = app.get_window(&solo) {
            let _ = window.close();
        }
    });
    Ok(target)
}

/// Historial + cerradas para Herramientas (v0.7.7).
#[derive(Serialize)]
struct ClosedTabInfo {
    id: u64,
    closed_at: u64,
    window_label: String,
    window_title: String,
    container_label: String,
    name: String,
    url: String,
    inner_count: usize,
    group_id: String,
}

#[derive(Serialize)]
struct HistoryInfo {
    entries: Vec<HistoryEntry>,
    closed: Vec<ClosedTabInfo>,
}

#[tauri::command]
async fn get_history(state: State<'_, Mutex<AppState>>) -> Result<HistoryInfo, String> {
    let guard = state.lock().map_err(|_| "Estado bloqueado.".to_string())?;
    Ok(HistoryInfo {
        entries: guard.history.clone(),
        closed: guard
            .closed_tabs
            .iter()
            .map(|c| ClosedTabInfo {
                id: c.id,
                closed_at: c.closed_at,
                window_label: c.window_label.clone(),
                window_title: c.window_title.clone(),
                container_label: c.container_label.clone(),
                name: tab_display_name(&c.tab),
                url: c.tab.url.clone(),
                inner_count: c.tab.inner_tabs.len(),
                group_id: c.tab.group_id.clone(),
            })
            .collect(),
    })
}

#[tauri::command]
async fn delete_history_entry(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    id: u64,
) -> Result<(), String> {
    {
        let mut guard = state.lock().map_err(|_| "Estado bloqueado.".to_string())?;
        guard.history.retain(|h| h.id != id);
    }
    persist(&app);
    Ok(())
}

#[tauri::command]
async fn delete_closed_tab(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    id: u64,
) -> Result<(), String> {
    {
        let mut guard = state.lock().map_err(|_| "Estado bloqueado.".to_string())?;
        guard.closed_tabs.retain(|c| c.id != id);
    }
    persist(&app);
    Ok(())
}

/// Vaciar historial ("history"), cerradas ("closed") o todo ("all").
#[tauri::command]
async fn clear_history(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    kind: String,
) -> Result<(), String> {
    {
        let mut guard = state.lock().map_err(|_| "Estado bloqueado.".to_string())?;
        match kind.as_str() {
            "history" => guard.history.clear(),
            "closed" => guard.closed_tabs.clear(),
            _ => {
                guard.history.clear();
                guard.closed_tabs.clear();
            }
        }
    }
    persist(&app);
    Ok(())
}

/// Restaura UNA pestaña cerrada (v0.7.7): contenedor completo con su
/// sesión/perfil original en su ventana (o en la actual/principal si
/// aquella ya no está o está llena), o tab interna en su contenedor
/// si sigue vivo. Solo sale de la lista si restauró bien.
fn restore_one_closed(
    app: &AppHandle,
    state: &State<'_, Mutex<AppState>>,
    id: u64,
    fallback_window: &str,
) -> Result<String, String> {
    let entry = {
        let guard = state.lock().map_err(|_| "Estado bloqueado.".to_string())?;
        guard
            .closed_tabs
            .iter()
            .find(|c| c.id == id)
            .cloned()
            .ok_or_else(|| "Esa pestaña ya no está en cerradas.".to_string())?
    };
    // Tab interna: si su contenedor sigue en alguna ventana, regresa ahí.
    if !entry.container_label.is_empty() {
        let inner_url = entry
            .tab
            .inner_tabs
            .first()
            .map(|t| t.url.clone())
            .unwrap_or_else(|| entry.tab.url.clone());
        let restored = {
            let mut guard = state.lock().map_err(|_| "Estado bloqueado.".to_string())?;
            let mut found = None;
            for win in guard.windows.iter_mut() {
                if let Some(tab) = win
                    .tabs
                    .iter_mut()
                    .find(|t| t.label == entry.container_label)
                {
                    if tab.inner_tabs.len() < 9 {
                        let new_id = tab.inner_next.max(1);
                        tab.inner_next = new_id + 1;
                        tab.inner_tabs.push(InnerTabInfo {
                            id: new_id,
                            url: inner_url.clone(),
                        });
                        tab.inner_active = new_id;
                        found = Some((win.label.clone(), win.index, tab.clone(), new_id));
                    }
                    break;
                }
            }
            if found.is_some() {
                guard.closed_tabs.retain(|c| c.id != id);
            }
            found
        };
        if let Some((win_label, win_index, tab, new_id)) = restored {
            let inner_label = tab.inner_label(new_id);
            let (p_index, p_slot) = tab.effective_profile(win_index);
            let profile = profile_id(p_index, p_slot);
            let zoom = tab.zoom;
            let muted = tab.muted;
            let suspended = tab.suspended;
            let win2 = win_label.clone();
            let _ = on_main(app, move |app| {
                if let Some(window) = app.get_window(&win2) {
                    spawn_one_webview(
                        &app,
                        &window,
                        &win2,
                        &inner_label,
                        &inner_url,
                        profile,
                        zoom,
                        muted,
                        suspended,
                    );
                }
                relayout(&app, &win2);
            });
            persist(app);
            return Ok(format!(
                "Tab interna restaurada en {} (ventana {win_label}).",
                tab_display_name(&tab)
            ));
        }
        // Contenedor ya no existe: cae a restaurar como contenedor.
    }
    // Contenedor completo.
    let (target, job, target_index) = {
        let mut guard = state.lock().map_err(|_| "Estado bloqueado.".to_string())?;
        let mut candidates = vec![entry.window_label.clone()];
        if !fallback_window.is_empty() && fallback_window != entry.window_label {
            candidates.push(fallback_window.to_string());
        }
        if !candidates.iter().any(|c| c == "main") {
            candidates.push("main".to_string());
        }
        let target = candidates
            .into_iter()
            .find(|c| {
                app.get_window(c).is_some()
                    && guard
                        .windows
                        .iter()
                        .any(|w| &w.label == c && w.tabs.len() < MAX_TABS)
            })
            .ok_or_else(|| {
                "No hay ventana con lugar libre para restaurarla; libera un lugar.".to_string()
            })?;
        let win = guard
            .windows
            .iter_mut()
            .find(|w| w.label == target)
            .ok_or_else(|| "Esa ventana ya no existe.".to_string())?;
        let slot = win
            .free_slot()
            .ok_or_else(|| "Esa ventana está llena.".to_string())?;
        let mut tab = entry.tab.clone();
        // Perfil original fijo: la sesión regresa tal cual.
        if tab.profile_index == 0 || tab.profile_slot == 0 {
            tab.profile_index = if entry.window_index > 0 {
                entry.window_index
            } else {
                win.index
            };
            tab.profile_slot = entry.tab.slot;
        }
        tab.slot = slot;
        tab.position = win.tabs.len() as u64 + 1;
        tab.label = tab_label(&target, slot);
        tab.suspended = false;
        if !entry.container_label.is_empty() {
            // Era interna y su contenedor murió: abre como contenedor
            // con esa URL, sin duplicar la interna.
            tab.inner_tabs.clear();
            tab.inner_active = 0;
        }
        win.tabs.push(tab.clone());
        normalize_positions(&mut win.tabs);
        let target_index = win.index;
        guard.closed_tabs.retain(|c| c.id != id);
        (target, tab, target_index)
    };
    let name = tab_display_name(&job);
    spawn_tabs_staggered(app, &target, &[job], target_index);
    schedule_relayout(app, &target);
    persist(app);
    Ok(format!(
        "{name} restaurada en la ventana {target}, con su sesión."
    ))
}

#[tauri::command]
async fn restore_closed_tab(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    id: u64,
    window_label: String,
) -> Result<String, String> {
    restore_one_closed(&app, &state, id, &window_label)
}

/// Restaurar todas las cerradas que quepan (v0.7.7).
#[tauri::command]
async fn restore_all_closed(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    window_label: String,
) -> Result<u32, String> {
    let ids: Vec<u64> = {
        let guard = state.lock().map_err(|_| "Estado bloqueado.".to_string())?;
        guard.closed_tabs.iter().rev().map(|c| c.id).collect()
    };
    let mut restored = 0u32;
    for id in ids {
        if restore_one_closed(&app, &state, id, &window_label).is_ok() {
            restored += 1;
        }
    }
    Ok(restored)
}

/// Cambiar el link por defecto (v0.6.15, Herramientas → Ajustes).
/// Reabrir una ventana guardada/dormida (v0.7.9): Principal o un
/// grupo que no abrió al arrancar. Sesiones/perfiles intactos;
/// pestañas ya abiertas no se duplican.
#[tauri::command]
async fn open_saved_window(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    label: String,
) -> Result<String, String> {
    open_saved_window_inner(&app, &state, &label)
}

fn open_saved_window_inner(
    app: &AppHandle,
    state: &State<'_, Mutex<AppState>>,
    label: &str,
) -> Result<String, String> {
    let label = label.to_string();
    // Carga progresiva completa también al reabrir guardada: si
    // ningún webview existe aún, primeros 6 real + resto a wake
    // (incluidos los guardados suspendidos). Si ya está abierta,
    // no se toca la suspensión manual de la sesión.
    let mut wake_queue: Vec<(String, String, String)> = Vec::new();
    let win = {
        let mut guard = state.lock().map_err(|_| "Estado bloqueado.".to_string())?;
        let already_spawned = guard
            .windows
            .iter()
            .find(|w| w.label == label)
            .map(|w| w.tabs.iter().any(|t| app.get_webview(&t.active_label()).is_some()))
            .unwrap_or(false);
        let win = guard
            .windows
            .iter_mut()
            .find(|w| w.label == label)
            .ok_or_else(|| "Esa ventana ya no existe.".to_string())?;
        if !already_spawned {
            wake_queue = queue_progressive_wake(&label.clone(), &mut win.tabs, usize::MAX); // v0.20 reabrir guardada: todas real escalonadas
        }
        win.clone()
    };
    if app.get_window(&label).is_none() {
        let label2 = label.clone();
        let title = window_title(&win);
        let (w, h, mw, mh) = if label.starts_with("solo-") {
            (1150.0, 880.0, 520.0, 440.0)
        } else {
            (1400.0, 900.0, 800.0, 600.0)
        };
        on_main(app, move |app| {
            WebviewWindowBuilder::new(&app, &label2, WebviewUrl::App("index.html".into()))
                .title(title)
                .inner_size(w, h)
                .min_inner_size(mw, mh)
                .build()
                .map(|_| ())
                .map_err(|e| format!("No se pudo abrir la ventana: {e}"))
        })??;
    } else {
        let label2 = label.clone();
        let _ = on_main(app, move |app| {
            if let Some(window) = app.get_window(&label2) {
                let _ = window.show();
                let _ = window.set_focus();
            }
        });
    }
    watch_resize(app, &label);
    spawn_tabs_staggered(app, &label, &win.tabs, win.index);
    launch_wake_queue(app, wake_queue);
    // Reabrirla la vuelve parte de la sesión (merge al restaurar);
    // las demás ventanas no se tocan.
    {
        let mut guard = state.lock().map_err(|_| "Estado bloqueado.".to_string())?;
        if let Some(w) = guard.windows.iter_mut().find(|w| w.label == label) {
            w.was_open = true;
        }
    }
    persist(app);
    mark_last_window(app, &label);
    Ok(label)
}

/// Ajuste v0.7.9 (Herramientas): al abrir solo la última ventana.
#[tauri::command]
async fn set_restore_last_window_only(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    enabled: bool,
) -> Result<bool, String> {
    {
        let mut guard = state.lock().map_err(|_| "Estado bloqueado.".to_string())?;
        guard.restore_last_window_only = enabled;
    }
    persist(&app);
    Ok(enabled)
}

/// Nota de log por contenedor (v0.7.9): se agrega con fecha/hora
/// del momento y persiste en state.json.
#[tauri::command]
async fn add_tab_note(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    window_label: String,
    label: String,
    text: String,
) -> Result<NoteEntry, String> {
    let text: String = text.trim().chars().take(2000).collect();
    if text.is_empty() {
        return Err("Escribe la nota primero.".into());
    }
    let entry = with_window(&state, &window_label, |win| {
        let tab = win
            .tabs
            .iter_mut()
            .find(|t| t.label == label)
            .ok_or_else(|| "Ese contenedor ya no existe.".to_string())?;
        let entry = NoteEntry {
            id: tab.notes.iter().map(|n| n.id).max().unwrap_or(0) + 1,
            text,
            created_at: now_secs(),
        };
        tab.notes.push(entry.clone());
        if tab.notes.len() > 200 {
            let extra = tab.notes.len() - 200;
            tab.notes.drain(..extra);
        }
        Ok::<NoteEntry, String>(entry)
    })??;
    persist(&app);
    Ok(entry)
}

#[tauri::command]
async fn delete_tab_note(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    window_label: String,
    label: String,
    id: u64,
) -> Result<(), String> {
    with_window(&state, &window_label, |win| {
        if let Some(tab) = win.tabs.iter_mut().find(|t| t.label == label) {
            tab.notes.retain(|n| n.id != id);
        }
    })?;
    persist(&app);
    Ok(())
}

#[tauri::command]
async fn set_default_url(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    url: String,
) -> Result<String, String> {
    let normalized = normalize_url(&url)?.to_string();
    {
        let mut guard = state.lock().map_err(|_| "Estado bloqueado.".to_string())?;
        guard.default_url = normalized.clone();
    }
    persist(&app);
    Ok(normalized)
}

/// Toolkit pegado expandible/colapsable (v0.6.21): guarda el estado
/// por ventana y reposiciona los webviews nativos debajo de la
/// franja expandida (116px) o colapsada (40px). Sin ventana
/// flotante: el flotador de v0.6.20 se trababa.
#[tauri::command]
async fn set_toolkit_collapsed(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    window_label: String,
    collapsed: bool,
) -> Result<bool, String> {
    with_window(&state, &window_label, |win| {
        win.toolkit_collapsed = collapsed;
    })?;
    // El alto de la cuadrícula cambió: ningún rect cacheado sirve.
    invalidate_layout_cache(None);
    schedule_relayout(&app, &window_label);
    persist(&app);
    Ok(collapsed)
}

/// Paneles en ventana aparte (v0.6.15): Herramientas, Grupos y Lista
/// ya no tapan la cuadrícula ni esconden los bots; cada panel es su
/// propia ventana, atada a la ventana de bots de origen. Reabrir el
/// mismo panel solo lo trae al frente.
#[tauri::command]
async fn open_panel_window(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    kind: String,
    source_window_label: String,
    tab_label: Option<String>,
) -> Result<String, String> {
    let (title, width, height) = match kind.as_str() {
        "tools" => ("Herramientas", 880.0, 920.0),
        "groups" => ("Grupos", 780.0, 920.0),
        "list" => ("Lista de bots", 1020.0, 920.0),
        // v0.8.5: menú Tabs en ventana panel NATIVA. El dropdown HTML
        // siempre perdía contra los webviews vecinos (recorte) y al
        // bajar/ocultar el propio el contenedor quedaba en blanco.
        "tabs" => ("Tabs del contenedor", 460.0, 620.0),
        // v0.6.21: sin panel flotante; el toolkit va pegado y
        // expandible/colapsable en cada ventana de contenedores.
        _ => return Err("Panel desconocido.".into()),
    };
    let source_title = {
        let guard = state.lock().map_err(|_| "Estado bloqueado.".to_string())?;
        let win = guard
            .windows
            .iter()
            .find(|w| w.label == source_window_label)
            .ok_or_else(|| "Esa ventana ya no existe.".to_string())?;
        if win.title.is_empty() {
            if win.label == "main" {
                "Principal".to_string()
            } else {
                win.label.clone()
            }
        } else {
            win.title.clone()
        }
    };
    let safe_source: String = source_window_label
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let safe_tab: String = tab_label
        .clone()
        .unwrap_or_default()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let label = if kind == "tabs" {
        format!("panel-tabs-{safe_source}-{safe_tab}")
    } else {
        format!("panel-{kind}-{safe_source}")
    };
    if app.get_window(&label).is_some() {
        let label2 = label.clone();
        let _ = on_main(&app, move |app| {
            if let Some(window) = app.get_window(&label2) {
                let _ = window.show();
                let _ = window.set_focus();
            }
        });
        return Ok(label);
    }
    let label2 = label.clone();
    let url = match &tab_label {
        Some(t) => format!("index.html?panel={kind}&source={source_window_label}&tab={t}"),
        None => format!("index.html?panel={kind}&source={source_window_label}"),
    };
    let full_title = format!("Muse Hub — {title} · {source_title}");
    on_main(&app, move |app| {
        WebviewWindowBuilder::new(&app, &label2, WebviewUrl::App(url.into()))
            .title(full_title)
            .inner_size(width, height)
            .min_inner_size(if width < 560.0 { 360.0 } else { 560.0 }, 420.0)
            .build()
            .map(|_| ())
            .map_err(|e| format!("No se pudo abrir el panel: {e}"))
    })??;
    Ok(label)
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
            if valid_preset(&p) {
                win.preset = p;
            }
        }
        let mut jobs = Vec::new();
        for (i, raw) in urls.iter().take(MAX_TABS).enumerate() {
            let Ok(url) = normalize_url(raw) else {
                continue;
            };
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
        assert!(is_muse_url(
            &tauri::Url::parse("https://muse.ai/chat").unwrap()
        ));
        assert!(is_muse_url(
            &tauri::Url::parse("https://app.muse.ai/").unwrap()
        ));
        assert!(!is_muse_url(
            &tauri::Url::parse("https://muse.ai.evil.com/").unwrap()
        ));
        assert!(!is_muse_url(
            &tauri::Url::parse("https://example.com/").unwrap()
        ));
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
        assert!(!is_oauth_popup(
            &tauri::Url::parse("https://example.com/articulo").unwrap()
        ));
        assert!(!is_oauth_popup(
            &tauri::Url::parse("https://youtube.com/watch?v=x").unwrap()
        ));
    }

    #[test]
    fn shared_profiles_stable_and_separate() {
        // Estable entre reinicios y distinto por servicio.
        assert_eq!(shared_profile_id("github"), shared_profile_id("github"));
        assert_ne!(shared_profile_id("github"), shared_profile_id("google"));
        // Jamás colisiona con perfiles de pestaña (ventana+slot).
        for index in 1..=4u64 {
            for slot in 1..=MAX_TABS as u64 {
                assert_ne!(shared_profile_id("github"), profile_id(index, slot));
                assert_ne!(shared_profile_id("google"), profile_id(index, slot));
            }
        }
        assert_eq!(shared_service_for_host("github.com"), Some("github"));
        assert_eq!(
            shared_service_for_host("accounts.google.com"),
            Some("google")
        );
        assert_eq!(shared_service_for_host("app.tonakayo.com"), Some("ghl"));
        assert_eq!(shared_service_for_host("muse.ai"), None);
        assert_eq!(shared_service_for_host("example.com"), None);
        // GitHub activado por defecto; Google apagado hasta activarlo.
        let defaults = default_shared_profiles();
        assert!(defaults.iter().any(|p| p.id == "github" && p.enabled));
        assert!(defaults.iter().any(|p| p.id == "google" && !p.enabled));
    }

    #[test]
    fn identity_sanitizers() {
        assert_eq!(sanitize_account(" bot@example.com "), "bot@example.com");
        assert_eq!(sanitize_account("no-es-correo"), "");
        assert_eq!(sanitize_account("a b@example.com"), "");
        assert!(sanitize_avatar_url("https://cdn.example.com/pfp.png").starts_with("https://"));
        assert_eq!(sanitize_avatar_url("http://cdn.example.com/pfp.png"), "");
        assert_eq!(sanitize_avatar_url("javascript:alert(1)"), "");
        assert_eq!(
            sanitize_avatar_url("https://user:pass@example.com/p.png"),
            ""
        );
    }

    #[test]
    fn control_api_security_helpers() {
        assert!(loopback_host("127.0.0.1:47615"));
        assert!(loopback_host("localhost:47615"));
        assert!(loopback_host("[::1]:47615"));
        assert!(!loopback_host("evil.example.com"));
        assert!(!loopback_host("127.0.0.1.evil.com"));
        assert!(constant_time_eq("abc123", "abc123"));
        assert!(!constant_time_eq("abc123", "abc124"));
        assert!(!constant_time_eq("abc", "abcd"));
        assert_eq!(
            query_param("window=main&q=reymez%40gmail.com", "q").as_deref(),
            Some("reymez@gmail.com")
        );
        let mut tab = TabInfo::new(7, "tab-7".into(), "https://muse.ai/".into());
        tab.account = "reymez@gmail.com".into();
        assert!(tab_matches_query(&tab, "REYMEZ"));
        assert!(tab_matches_query(&tab, "7"));
        assert!(!tab_matches_query(&tab, "tonakayo"));
    }


    fn checkpoint_fixture(total: usize) -> BroadcastCheckpoint {
        BroadcastCheckpoint {
            version: 1,
            id: "b-test".into(),
            window_label: "main".into(),
            jobs: (0..total)
                .map(|i| BroadcastJobCheckpoint {
                    label: format!("tab-{}", i + 1),
                    slot: (i + 1) as u64,
                    name: format!("Bot {}", i + 1),
                    message: "hola".into(),
                })
                .collect(),
            next_index: 0,
            in_flight: None,
            sent: 0,
            details: Vec::new(),
            started_at: 1,
            updated_at: 1,
            delay_ms: 5000,
            status: "running".into(),
        }
    }

    /// Crash tras confirmar el contenedor 9 de 25: el checkpoint en
    /// disco reanuda en el 10 y jamás repite 1-9.
    #[test]
    fn broadcast_checkpoint_crash_en_9_reanuda_en_10_sin_duplicar() {
        let dir = std::env::temp_dir().join(format!(
            "musehub-ck-test-{}",
            std::process::id()
        ));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("broadcast-checkpoint.json");
        let mut checkpoint = checkpoint_fixture(25);
        // Simula el hilo: confirma 1..=9 guardando tras cada uno.
        for i in 0..9 {
            checkpoint.in_flight = Some(i);
            save_broadcast_checkpoint_to(&path, &checkpoint).unwrap();
            checkpoint.sent += 1;
            checkpoint.details.push(format!("Pestaña {}: ok:enviado", i + 1));
            checkpoint.next_index = i + 1;
            checkpoint.in_flight = None;
            save_broadcast_checkpoint_to(&path, &checkpoint).unwrap();
        }
        // "Crash": se descarta el estado en memoria y se lee de disco.
        drop(checkpoint);
        let loaded = load_broadcast_checkpoint_from(&path).expect("checkpoint en disco");
        assert!(loaded.resumable());
        assert_eq!(loaded.resume_index(), 9, "reanuda en el contenedor 10");
        assert_eq!(loaded.sent, 9);
        assert_eq!(loaded.jobs[loaded.resume_index()].label, "tab-10");
        // Sin archivo temporal huérfano tras guardar atómico.
        assert!(!path.with_extension("json.tmp").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Crash DURANTE el contenedor 9 (in_flight sin confirmar): al
    /// reanudar se salta el 9 para no duplicar si sí se envió.
    #[test]
    fn broadcast_checkpoint_in_flight_se_salta_para_no_duplicar() {
        let mut checkpoint = checkpoint_fixture(25);
        checkpoint.next_index = 8;
        checkpoint.sent = 8;
        checkpoint.in_flight = Some(8);
        assert_eq!(checkpoint.resume_index(), 9);
        let summary = broadcast_checkpoint_summary(&checkpoint, false);
        assert_eq!(summary.resume_at, 10);
        assert_eq!(summary.done, 9);
        assert!(summary.unconfirmed);
    }

    #[test]
    fn broadcast_checkpoint_desde_n_y_terminado() {
        // Selector "empezar desde el 10": next_index=9, reanuda ahí.
        let mut checkpoint = checkpoint_fixture(25);
        checkpoint.next_index = 9;
        assert_eq!(checkpoint.resume_index(), 9);
        assert!(checkpoint.resumable());
        // Terminado o cubierto completo: nada que reanudar.
        checkpoint.next_index = 25;
        assert!(!checkpoint.resumable());
        checkpoint.next_index = 9;
        checkpoint.status = "finished".into();
        assert!(!checkpoint.resumable());
        // Cancelado sí se puede reanudar.
        checkpoint.status = "cancelled".into();
        assert!(checkpoint.resumable());
    }

    fn spawn_checkpoint_fixture(total: usize) -> SpawnCheckpoint {
        SpawnCheckpoint {
            version: 1,
            id: "s-test".into(),
            window_label: "main".into(),
            window_index: 1,
            jobs: (0..total)
                .map(|i| SpawnJobCheckpoint {
                    label: format!("tab-{}", i + 1),
                    slot: (i + 1) as u64,
                    position: (i + 1) as u64,
                })
                .collect(),
            next_index: 0,
            in_flight: None,
            suspect: Vec::new(),
            phase: "opening".into(),
            backfill: Vec::new(),
            backfill_next: 0,
            opened: 0,
            started_at: 1,
            updated_at: 1,
            status: "running".into(),
        }
    }

    /// Crash abriendo el contenedor 14 de 28 (13 confirmados):
    /// reabrir continúa en el 15, el 14 va a cuarentena dormido y
    /// 1-13 se despiertan en backfill en orden. Orden intacto.
    #[test]
    fn spawn_checkpoint_crash_en_14_de_28_reanuda_en_15() {
        let dir = std::env::temp_dir().join(format!(
            "musehub-spawn-ck-test-{}",
            std::process::id()
        ));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("spawn-checkpoint-main.json");
        let mut ck = spawn_checkpoint_fixture(28);
        for i in 0..13 {
            ck.in_flight = Some(i);
            save_spawn_checkpoint_to(&path, &ck).unwrap();
            ck.next_index = i + 1;
            ck.in_flight = None;
            ck.opened += 1;
            save_spawn_checkpoint_to(&path, &ck).unwrap();
        }
        // Abriendo el 14 (índice 13): checkpoint antes, crash.
        ck.in_flight = Some(13);
        save_spawn_checkpoint_to(&path, &ck).unwrap();
        drop(ck);
        let loaded = load_spawn_checkpoint_from(&path).expect("checkpoint spawn en disco");
        assert!(loaded.resumable());
        assert_eq!(loaded.resume_index(), 14, "continúa en el contenedor 15");
        let plan = spawn_plan(Some(&loaded));
        assert_eq!(plan.resume_index, 14);
        assert_eq!(plan.suspect_index, Some(13), "el 14 a cuarentena");
        assert_eq!(plan.suspect_labels, vec!["tab-14".to_string()]);
        assert_eq!(plan.backfill, (0..13).collect::<Vec<_>>(), "backfill 1-13 en orden");
        assert!(!path.with_extension("json.tmp").exists());
        // La tanda debe ser idéntica para reanudar; si cambió, no.
        let tabs: Vec<TabInfo> = (1..=28u64)
            .map(|slot| TabInfo::new(slot, format!("tab-{slot}"), "https://muse.ai/".into()))
            .collect();
        assert!(loaded.matches("main", 1, &tabs));
        let mut changed = tabs.clone();
        changed.swap(0, 1);
        assert!(!loaded.matches("main", 1, &changed), "reordenado = arranque fresco");
        assert!(!loaded.matches("grupo-2", 1, &tabs));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Crash en backfill despertando el 5: todos dormidos, backfill
    /// repite en orden sin sospechosos (14 previo + 5 nuevo).
    #[test]
    fn spawn_checkpoint_crash_en_backfill_acumula_sospechosos() {
        let mut ck = spawn_checkpoint_fixture(28);
        ck.phase = "backfill".into();
        ck.next_index = 28;
        ck.suspect = vec!["tab-14".into()];
        ck.backfill = (0..13).collect();
        ck.in_flight = Some(4);
        let plan = spawn_plan(Some(&ck));
        assert_eq!(plan.resume_index, 28, "opening todo dormido");
        assert_eq!(plan.suspect_index, Some(4));
        assert_eq!(
            plan.suspect_labels,
            vec!["tab-14".to_string(), "tab-5".to_string()]
        );
        assert!(!plan.backfill.contains(&4) && !plan.backfill.contains(&13));
        assert_eq!(plan.backfill.len(), 26);
        assert_eq!(plan.backfill.first(), Some(&0));
        assert_eq!(plan.backfill.last(), Some(&27));
    }

    #[test]
    fn spawn_sin_checkpoint_o_terminado_arranca_fresco() {
        let plan = spawn_plan(None);
        assert_eq!(plan.resume_index, 0);
        assert_eq!(plan.suspect_index, None);
        assert!(plan.backfill.is_empty());
        let mut ck = spawn_checkpoint_fixture(28);
        ck.status = "finished".into();
        ck.next_index = 13;
        ck.in_flight = Some(13);
        assert_eq!(spawn_plan(Some(&ck)).resume_index, 0);
        // in_flight corrupto enorme: clampa, no panica.
        ck.status = "running".into();
        ck.in_flight = Some(usize::MAX);
        assert_eq!(ck.resume_index(), 28);
        assert_eq!(spawn_plan(Some(&ck)).suspect_index, None);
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

/// Puente seguro Muse→Hub SIN Terminal (v0.7.2, ver PUENTE.md).
///
/// Muse (sandbox) no puede curl al 127.0.0.1 de la Mac ni usar su
/// Terminal, pero sí puede escribir/leer archivos de la Mac con las
/// herramientas de dispositivo. Flujo: Muse deja un JSON en
/// ~/Documents/MuseHubQueue/inbox/<id>.json → el Hub lo lista en
/// Herramientas → SOLO se ejecuta si Damian da clic en Aprobar →
/// el resultado queda en results/<id>.json para que Muse lo lea.
///
/// Seguridad: apagado por defecto (toggle en Herramientas), nada se
/// auto-ejecuta, allowlist cerrada de acciones (sin shell, sin eval,
/// sin borrar/cerrar pestañas, sin tocar sesiones), expira a los
/// 15 min, máx. 16 KiB, id = nombre de archivo (idempotente: un id
/// con resultado nunca se re-ejecuta), symlinks rechazados, URLs
/// solo https, broadcast con el mensaje COMPLETO visible al aprobar.
const QUEUE_MAX_BYTES: u64 = 16 * 1024;
const QUEUE_TTL_SECS: u64 = 15 * 60;

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct QueueCommand {
    id: String,
    action: String,
    #[serde(default = "default_queue_window")]
    window: String,
    /// Quién/para qué, se muestra a Damian al aprobar (máx. 200).
    #[serde(default)]
    reason: String,
    #[serde(deserialize_with = "de_queue_created_at")]
    created_at: u64,
    #[serde(default)]
    slot: Option<u64>,
    #[serde(default)]
    slots: Vec<u64>,
    #[serde(default)]
    group_id: String,
    /// Alias tolerados (v0.7.8): Muse ha mandado `target:"all"`,
    /// `group:"tonakayo"` y `delay_seconds` y el comando salía
    /// inválido (solo Rechazar). Se normalizan en parse.
    #[serde(default)]
    target: String,
    #[serde(default)]
    group: String,
    #[serde(default)]
    url: String,
    #[serde(default)]
    message: String,
    #[serde(default)]
    delay_secs: Option<f64>,
    #[serde(default)]
    delay_seconds: Option<f64>,
    #[serde(default)]
    delta: Option<f64>,
    #[serde(default)]
    zoom: Option<f64>,
    #[serde(default)]
    delta_y: Option<f64>,
    #[serde(default)]
    scroll_y: Option<f64>,
    #[serde(default)]
    focused: Option<bool>,
}

fn default_queue_window() -> String {
    "main".into()
}

fn queue_id_valid(id: &str) -> bool {
    (8..=64).contains(&id.len())
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn queue_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// created_at tolerante (v0.7.8): epoch número, epoch como string o
/// ISO-8601 UTC ("2026-12-19T14:59:00Z"). Muse mandó ISO una vez y
/// el comando salió inválido; la expiración se sigue validando igual.
fn de_queue_created_at<'de, D>(deserializer: D) -> Result<u64, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    match &value {
        serde_json::Value::Number(n) => n
            .as_u64()
            .ok_or_else(|| serde::de::Error::custom("created_at debe ser epoch en segundos")),
        serde_json::Value::String(s) => {
            let s = s.trim();
            if let Ok(epoch) = s.parse::<u64>() {
                return Ok(epoch);
            }
            parse_iso_utc(s)
                .ok_or_else(|| serde::de::Error::custom("created_at ISO inválido (usa ...Z)"))
        }
        _ => Err(serde::de::Error::custom(
            "created_at debe ser epoch o ISO-8601 UTC",
        )),
    }
}

/// "YYYY-MM-DDTHH:MM:SSZ" → epoch segundos (sin dependencias).
fn parse_iso_utc(s: &str) -> Option<u64> {
    let s = s.strip_suffix('Z')?;
    let (date, time) = s.split_once('T')?;
    let mut d = date.split('-');
    let (y, m, day): (i64, u32, u32) = (
        d.next()?.parse().ok()?,
        d.next()?.parse().ok()?,
        d.next()?.parse().ok()?,
    );
    if d.next().is_some() || !(1..=12).contains(&m) || !(1..=31).contains(&day) {
        return None;
    }
    let mut t = time.split(':');
    let (hh, mm, ss): (u64, u64, u64) = (
        t.next()?.parse().ok()?,
        t.next()?.parse().ok()?,
        t.next().unwrap_or("0").parse().ok()?,
    );
    if t.next().is_some() || hh > 23 || mm > 59 || ss > 60 {
        return None;
    }
    // Días desde 1970-01-01 (algoritmo civil de H. Hinnant).
    let y_adj = if m <= 2 { y - 1 } else { y };
    let era = if y_adj >= 0 { y_adj } else { y_adj - 399 } / 400;
    let yoe = y_adj - era * 400;
    let mp = ((m + 9) % 12) as i64;
    let doy = (153 * mp + 2) / 5 + day as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    if days < 0 {
        return None;
    }
    Some(days as u64 * 86400 + hh * 3600 + mm * 60 + ss)
}

/// Valida un comando de la cola (puro, testeable). `file_id` es el
/// nombre del archivo sin .json y debe coincidir con el id interno.
fn parse_queue_command(file_id: &str, bytes: &[u8], now: u64) -> Result<QueueCommand, String> {
    if bytes.len() as u64 > QUEUE_MAX_BYTES {
        return Err("Comando demasiado grande (máx. 16 KiB).".into());
    }
    if !queue_id_valid(file_id) {
        return Err("Id de comando inválido.".into());
    }
    let mut cmd: QueueCommand =
        serde_json::from_slice(bytes).map_err(|e| format!("JSON inválido: {e}"))?;
    // Normalizar alias (v0.7.8) ANTES de validar: target/group/
    // delay_seconds equivalen a group_id/delay_secs.
    if cmd.delay_secs.is_none() {
        cmd.delay_secs = cmd.delay_seconds;
    }
    if cmd.group_id.trim().is_empty() && !cmd.group.trim().is_empty() {
        cmd.group_id = cmd.group.trim().to_string();
    }
    let target = cmd.target.trim().to_ascii_lowercase();
    if ["all", "todos", "todas", "todo", "*"].contains(&target.as_str()) {
        cmd.target = "all".into();
        cmd.group_id.clear();
        cmd.slots.clear();
    } else if !target.is_empty() && cmd.group_id.trim().is_empty() && cmd.slots.is_empty() {
        // target:"tonakayo" = broadcast a ese grupo.
        cmd.group_id = target;
        cmd.target.clear();
    }
    cmd.group_id = cmd.group_id.trim().to_ascii_lowercase();
    if cmd.id != file_id {
        return Err("El id no coincide con el nombre del archivo.".into());
    }
    if cmd.created_at > now + 60 {
        return Err("created_at está en el futuro.".into());
    }
    if now.saturating_sub(cmd.created_at) > QUEUE_TTL_SECS {
        return Err("Comando expirado (más de 15 minutos).".into());
    }
    if cmd.reason.chars().count() > 200 {
        return Err("reason demasiado largo (máx. 200).".into());
    }
    if cmd.window.is_empty()
        || cmd.window.len() > 64
        || !cmd
            .window
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err("Ventana inválida.".into());
    }
    let slot_ok = |s: u64| (1..=50).contains(&s);
    match cmd.action.as_str() {
        "status" => {}
        "focus" | "navigate" | "scroll_tab" => {
            if !cmd.slot.map(slot_ok).unwrap_or(false) {
                return Err("Falta slot válido (1–50).".into());
            }
            if cmd.action == "navigate" {
                let url = normalize_url(&cmd.url)?;
                if url.scheme() != "https" {
                    return Err("La cola solo acepta URLs https.".into());
                }
            }
            if cmd.action == "scroll_tab"
                && !cmd
                    .delta_y
                    .map(|d| d.is_finite() && d.abs() <= 10_000.0)
                    .unwrap_or(false)
            {
                return Err("Falta delta_y válido (±10000).".into());
            }
        }
        "scroll_grid" => {
            if !cmd
                .scroll_y
                .map(|y| y.is_finite() && (0.0..=1_000_000.0).contains(&y))
                .unwrap_or(false)
            {
                return Err("Falta scroll_y válido.".into());
            }
        }
        "zoom_all" => {
            let ok = cmd
                .zoom
                .map(|z| z.is_finite() && (MIN_ZOOM..=MAX_ZOOM).contains(&z))
                .unwrap_or(false)
                || cmd
                    .delta
                    .map(|d| d.is_finite() && d != 0.0 && d.abs() <= 0.5)
                    .unwrap_or(false);
            if !ok {
                return Err("zoom_all pide zoom (0.5–2) o delta (±0.5).".into());
            }
        }
        "broadcast" => {
            let msg = cmd.message.trim();
            if msg.is_empty() || msg.chars().count() > 4000 {
                return Err("Mensaje vacío o demasiado largo (máx. 4000).".into());
            }
            if cmd.slots.iter().any(|s| !slot_ok(*s)) || cmd.slots.len() > 50 {
                return Err("slots inválidos.".into());
            }
            if let Some(d) = cmd.delay_secs {
                if !d.is_finite() || !(1.0..=60.0).contains(&d) {
                    return Err("delay_secs debe ir de 1 a 60.".into());
                }
            }
        }
        other => return Err(format!("Acción no permitida en la cola: {other}")),
    }
    Ok(cmd)
}

/// Resumen legible que Damian ve ANTES de aprobar (texto plano).
fn queue_summary(cmd: &QueueCommand) -> String {
    let reason = if cmd.reason.trim().is_empty() {
        String::new()
    } else {
        format!(" · {}", cmd.reason.trim())
    };
    let body = match cmd.action.as_str() {
        "status" => format!("Ver estado de la ventana {}", cmd.window),
        "focus" => format!(
            "{} contenedor slot {} en {}",
            if cmd.focused.unwrap_or(true) {
                "Enfocar"
            } else {
                "Desenfocar"
            },
            cmd.slot.unwrap_or(0),
            cmd.window
        ),
        "navigate" => format!(
            "Navegar slot {} de {} a {}",
            cmd.slot.unwrap_or(0),
            cmd.window,
            cmd.url
        ),
        "scroll_tab" => format!(
            "Scroll slot {} de {} ({:+.0}px)",
            cmd.slot.unwrap_or(0),
            cmd.window,
            cmd.delta_y.unwrap_or(0.0)
        ),
        "scroll_grid" => format!(
            "Scroll cuadrícula {} a {:.0}px",
            cmd.window,
            cmd.scroll_y.unwrap_or(0.0)
        ),
        "zoom_all" => match cmd.zoom {
            Some(z) => format!(
                "Zoom TODOS los contenedores de {} a {:.0}%",
                cmd.window,
                z * 100.0
            ),
            None => format!(
                "Zoom {:+.0}% a TODOS los contenedores de {}",
                cmd.delta.unwrap_or(0.0) * 100.0,
                cmd.window
            ),
        },
        "broadcast" => {
            let target = if !cmd.slots.is_empty() {
                format!("slots {:?} de {}", cmd.slots, cmd.window)
            } else if !cmd.group_id.is_empty() {
                format!("grupo {} (en cualquier ventana)", cmd.group_id)
            } else {
                "TODOS los contenedores de todas las ventanas (sin duplicar cuentas)".into()
            };
            format!(
                "Broadcast a {target} cada {:.0}s: «{}»",
                cmd.delay_secs.unwrap_or(5.0),
                cmd.message.trim()
            )
        }
        other => other.to_string(),
    };
    format!("{body}{reason}")
}

fn queue_dirs(
    app: &AppHandle,
) -> Option<(std::path::PathBuf, std::path::PathBuf, std::path::PathBuf)> {
    let home = app.path().home_dir().ok()?;
    let base = home.join("Documents").join("MuseHubQueue");
    let inbox = base.join("inbox");
    let results = base.join("results");
    let done = base.join("done");
    for dir in [&inbox, &results, &done] {
        let _ = std::fs::create_dir_all(dir);
    }
    Some((inbox, results, done))
}

#[derive(Clone, Serialize)]
struct QueueItemInfo {
    id: String,
    action: String,
    summary: String,
    created_at: u64,
    expires_in_secs: u64,
    /// Error de validación si el archivo no sirve (se puede rechazar).
    error: String,
}

#[derive(Clone, Serialize)]
struct QueueInfo {
    enabled: bool,
    inbox_path: String,
    results_path: String,
    pending: Vec<QueueItemInfo>,
}

fn queue_enabled(app: &AppHandle) -> bool {
    let state = app.state::<Mutex<AppState>>();
    let locked = state.lock();
    match &locked {
        Ok(guard) => guard.command_queue_enabled,
        Err(_) => false,
    }
}

/// Lee inbox/ sin ejecutar nada. Los expirados/inválidos se listan
/// con su error para que Damian los rechace (limpieza explícita).
fn queue_pending(app: &AppHandle) -> Vec<QueueItemInfo> {
    let Some((inbox, results, _done)) = queue_dirs(app) else {
        return Vec::new();
    };
    let now = queue_now();
    let mut items = Vec::new();
    let Ok(entries) = std::fs::read_dir(&inbox) else {
        return items;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let Some(id) = path.file_stem().and_then(|s| s.to_str()).map(String::from) else {
            continue;
        };
        // Idempotencia: si ya hay resultado, no vuelve a pendiente.
        if results.join(format!("{id}.json")).exists() {
            continue;
        }
        let is_symlink = std::fs::symlink_metadata(&path)
            .map(|m| m.file_type().is_symlink())
            .unwrap_or(true);
        let parsed = if is_symlink {
            Err("Symlink rechazado.".to_string())
        } else {
            match std::fs::read(&path) {
                Ok(bytes) => parse_queue_command(&id, &bytes, now),
                Err(e) => Err(format!("No se pudo leer: {e}")),
            }
        };
        match parsed {
            Ok(cmd) => items.push(QueueItemInfo {
                id: cmd.id.clone(),
                action: cmd.action.clone(),
                summary: queue_summary(&cmd),
                created_at: cmd.created_at,
                expires_in_secs: QUEUE_TTL_SECS.saturating_sub(now.saturating_sub(cmd.created_at)),
                error: String::new(),
            }),
            Err(error) => items.push(QueueItemInfo {
                id,
                action: String::new(),
                summary: String::new(),
                created_at: 0,
                expires_in_secs: 0,
                error,
            }),
        }
    }
    items.sort_by(|a, b| a.created_at.cmp(&b.created_at).then(a.id.cmp(&b.id)));
    items.truncate(50);
    items
}

fn queue_info(app: &AppHandle) -> QueueInfo {
    let (inbox_path, results_path) = queue_dirs(app)
        .map(|(i, r, _)| (i.display().to_string(), r.display().to_string()))
        .unwrap_or_default();
    QueueInfo {
        enabled: queue_enabled(app),
        inbox_path,
        results_path,
        pending: queue_pending(app),
    }
}

#[tauri::command]
async fn get_command_queue(app: AppHandle) -> Result<QueueInfo, String> {
    Ok(queue_info(&app))
}

#[tauri::command]
async fn set_command_queue(app: AppHandle, enabled: bool) -> Result<QueueInfo, String> {
    {
        let state = app.state::<Mutex<AppState>>();
        let mut guard = state.lock().map_err(|_| "Estado bloqueado.".to_string())?;
        guard.command_queue_enabled = enabled;
    }
    persist(&app);
    Ok(queue_info(&app))
}

/// Escribe results/<id>.json atómico y mueve inbox→done. Se llama
/// ANTES de ejecutar el cuerpo? No: primero se mueve a done (claim
/// idempotente) y al final se escribe el resultado; si la app muere
/// a mitad, done sin resultado = "desconocido, no reenviar el id".
fn queue_claim(app: &AppHandle, id: &str) -> Result<QueueCommand, String> {
    if !queue_id_valid(id) {
        return Err("Id inválido.".into());
    }
    let (inbox, results, done) = queue_dirs(app).ok_or("Sin carpeta de cola.")?;
    if results.join(format!("{id}.json")).exists() {
        return Err("Ese comando ya tiene resultado; no se re-ejecuta.".into());
    }
    let src = inbox.join(format!("{id}.json"));
    let meta = std::fs::symlink_metadata(&src)
        .map_err(|_| "Ese comando ya no está en la cola.".to_string())?;
    if meta.file_type().is_symlink() || meta.len() > QUEUE_MAX_BYTES {
        return Err("Archivo de cola rechazado (symlink o tamaño).".into());
    }
    let bytes = std::fs::read(&src).map_err(|e| format!("No se pudo leer: {e}"))?;
    let cmd = parse_queue_command(id, &bytes, queue_now())?;
    std::fs::rename(&src, done.join(format!("{id}.json")))
        .map_err(|e| format!("No se pudo reclamar el comando: {e}"))?;
    Ok(cmd)
}

fn queue_write_result(app: &AppHandle, id: &str, status: &str, detail: serde_json::Value) {
    let Some((_inbox, results, _done)) = queue_dirs(app) else {
        return;
    };
    let body = serde_json::json!({
        "id": id,
        "status": status,
        "finished_at": queue_now(),
        "detail": detail,
    });
    let tmp = results.join(format!(".{id}.tmp"));
    if std::fs::write(&tmp, format!("{body}\n")).is_ok() {
        let _ = std::fs::rename(&tmp, results.join(format!("{id}.json")));
    }
}

fn queue_slot_label(app: &AppHandle, window: &str, slot: u64) -> Result<String, String> {
    let windows = api_snapshot(app)?;
    let win = windows
        .iter()
        .find(|w| w.label == window)
        .ok_or_else(|| format!("Ventana {window} no existe."))?;
    win.tabs
        .iter()
        .find(|t| t.slot == slot)
        .map(|t| t.label.clone())
        .ok_or_else(|| format!("Slot {slot} no existe en {window}."))
}

/// Resuelve destino de broadcast del puente (v0.7.8, puro/testeable).
/// Fallas reales que corrige: grupo "tonakayo" con window "main"
/// daba "Ningún contenedor coincide" porque esos contenedores viven
/// en la ventana grupo-3 (en main su group_id va vacío). Ahora:
/// - slots: en la ventana pedida; si ahí no hay ninguno, la primera
///   ventana que sí tenga alguno de esos slots.
/// - grupo: TODAS las ventanas (group_id del contenedor, o ventana
///   cuyo grupo dueño/activo/título coincide → todos sus tabs).
/// - sin slots ni grupo: TODOS los contenedores de todas las
///   ventanas, sin duplicar la misma cuenta/nombre entre ventanas.
/// Devuelve (ventana para el progreso, pestañas destino).
fn resolve_broadcast_targets(
    windows: &[WindowState],
    window: &str,
    slots: &[u64],
    group_id: &str,
) -> Result<(String, Vec<TabInfo>), String> {
    let dedupe = |tabs: Vec<TabInfo>| -> Vec<TabInfo> {
        let mut seen: HashSet<String> = HashSet::new();
        tabs.into_iter()
            .filter(|t| {
                let key = if !t.account.trim().is_empty() {
                    t.account.trim().to_ascii_lowercase()
                } else if !t.name.trim().is_empty() {
                    t.name.trim().to_ascii_lowercase()
                } else {
                    t.label.clone()
                };
                seen.insert(key)
            })
            .collect()
    };
    let progress = |fallback: &str| -> String {
        if windows.iter().any(|w| w.label == window) {
            window.to_string()
        } else {
            fallback.to_string()
        }
    };
    if !slots.is_empty() {
        let pick = |w: &WindowState| -> Vec<TabInfo> {
            w.tabs
                .iter()
                .filter(|t| slots.contains(&t.slot))
                .cloned()
                .collect()
        };
        if let Some(w) = windows.iter().find(|w| w.label == window) {
            let picked = pick(w);
            if !picked.is_empty() {
                return Ok((w.label.clone(), picked));
            }
        }
        for w in windows {
            let picked = pick(w);
            if !picked.is_empty() {
                return Ok((w.label.clone(), picked));
            }
        }
        return Err(format!(
            "Ningún contenedor con slots {slots:?} en ninguna ventana."
        ));
    }
    let group = group_id.trim().to_ascii_lowercase();
    if !group.is_empty() {
        let mut picked: Vec<TabInfo> = Vec::new();
        let mut best_window = String::new();
        let mut best_count = 0usize;
        for w in windows {
            // Ojo: active_group_id NO cuenta (es solo el filtro de la
            // toolbar; main lo tenía en tonakayo con tabs sin grupo y
            // eso inflaría el destino más allá del grupo aprobado).
            let window_is_group = w.group_id.to_ascii_lowercase() == group
                || w.title.trim().to_ascii_lowercase() == group;
            let in_window: Vec<TabInfo> = w
                .tabs
                .iter()
                .filter(|t| window_is_group || t.group_id.to_ascii_lowercase() == group)
                .cloned()
                .collect();
            if in_window.len() > best_count {
                best_count = in_window.len();
                best_window = w.label.clone();
            }
            picked.extend(in_window);
        }
        let picked = dedupe(picked);
        if picked.is_empty() {
            let known: Vec<String> = windows
                .iter()
                .flat_map(|w| {
                    std::iter::once(w.group_id.clone())
                        .chain(std::iter::once(w.active_group_id.clone()))
                        .chain(w.tabs.iter().map(|t| t.group_id.clone()))
                })
                .filter(|g| !g.trim().is_empty())
                .collect::<HashSet<_>>()
                .into_iter()
                .collect();
            return Err(format!(
                "Grupo {group} sin contenedores. Grupos conocidos: {known:?}."
            ));
        }
        return Ok((progress(&best_window), picked));
    }
    // Todos: todas las ventanas, sin duplicar cuentas.
    let all: Vec<TabInfo> = windows.iter().flat_map(|w| w.tabs.clone()).collect();
    let all = dedupe(all);
    if all.is_empty() {
        return Err("No hay contenedores abiertos en ninguna ventana.".into());
    }
    let fallback = windows
        .first()
        .map(|w| w.label.clone())
        .unwrap_or_else(|| "main".into());
    Ok((progress(&fallback), all))
}

#[tauri::command]
async fn approve_queue_command(
    app: AppHandle,
    state: State<'_, Mutex<AppState>>,
    id: String,
) -> Result<String, String> {
    if !queue_enabled(&app) {
        return Err("La cola está apagada; actívala en Herramientas.".into());
    }
    let cmd = queue_claim(&app, &id)?;
    let summary = queue_summary(&cmd);
    let result: Result<serde_json::Value, String> = async {
        match cmd.action.as_str() {
            "status" => {
                let windows = api_snapshot(&app)?;
                Ok(serde_json::json!({
                    "windows": windows.iter().map(|w| serde_json::json!({
                        "label": w.label, "title": w.title,
                        "active_group_id": w.active_group_id,
                        "tabs": w.tabs.iter().map(|t| api_tab_json(
                            &w.label, t,
                            w.focused_label.as_deref() == Some(t.label.as_str()),
                        )).collect::<Vec<_>>(),
                    })).collect::<Vec<_>>()
                }))
            }
            "focus" => {
                let label = if cmd.focused.unwrap_or(true) {
                    Some(queue_slot_label(&app, &cmd.window, cmd.slot.unwrap_or(0))?)
                } else {
                    None
                };
                let focused = set_focus(app.clone(), state, cmd.window.clone(), label).await?;
                Ok(serde_json::json!({ "focused_label": focused }))
            }
            "navigate" => {
                let label = queue_slot_label(&app, &cmd.window, cmd.slot.unwrap_or(0))?;
                let url = navigate_tab(
                    app.clone(),
                    state,
                    cmd.window.clone(),
                    label,
                    cmd.url.clone(),
                )
                .await?;
                Ok(serde_json::json!({ "url": url }))
            }
            "scroll_tab" => {
                let label = queue_slot_label(&app, &cmd.window, cmd.slot.unwrap_or(0))?;
                scroll_tab(app.clone(), label, cmd.delta_y.unwrap_or(0.0)).await?;
                Ok(serde_json::json!({ "ok": true }))
            }
            "scroll_grid" => {
                let applied = set_scroll(
                    app.clone(),
                    state,
                    cmd.window.clone(),
                    cmd.scroll_y.unwrap_or(0.0),
                )
                .await?;
                Ok(serde_json::json!({ "scroll_y": applied }))
            }
            "zoom_all" => {
                let n = set_all_tabs_zoom(
                    app.clone(),
                    state,
                    cmd.window.clone(),
                    cmd.delta.unwrap_or(0.0),
                    cmd.zoom,
                )
                .await?;
                Ok(serde_json::json!({ "containers": n }))
            }
            "broadcast" => {
                // v0.7.8: grupo/todos se resuelven entre TODAS las
                // ventanas (el grupo puede vivir en grupo-N, no main).
                let windows = api_snapshot(&app)?;
                let (progress_window, targets) =
                    resolve_broadcast_targets(&windows, &cmd.window, &cmd.slots, &cmd.group_id)?;
                let names: Vec<String> = targets
                    .iter()
                    .map(|t| {
                        if t.name.trim().is_empty() {
                            t.label.clone()
                        } else {
                            t.name.clone()
                        }
                    })
                    .collect();
                let started = start_broadcast_tabs(
                    &app,
                    progress_window.clone(),
                    cmd.message.clone(),
                    targets,
                    Some(cmd.delay_secs.unwrap_or(5.0)),
                    None,
                )?;
                Ok(serde_json::json!({
                    "started": true, "total": started.total,
                    "progress_window": progress_window,
                    "targets": names,
                    "note": "Broadcast gota a gota iniciado; progreso en la barra del Hub."
                }))
            }
            other => Err(format!("Acción no permitida: {other}")),
        }
    }
    .await;
    match result {
        Ok(detail) => {
            queue_write_result(&app, &id, "approved_executed", detail);
            Ok(format!("Ejecutado: {summary}"))
        }
        Err(e) => {
            queue_write_result(
                &app,
                &id,
                "approved_failed",
                serde_json::json!({ "error": e }),
            );
            Err(format!("Aprobado pero falló: {e}"))
        }
    }
}

#[tauri::command]
async fn reject_queue_command(app: AppHandle, id: String) -> Result<String, String> {
    if !queue_id_valid(&id) {
        return Err("Id inválido.".into());
    }
    let (inbox, results, done) = queue_dirs(&app).ok_or("Sin carpeta de cola.")?;
    if results.join(format!("{id}.json")).exists() {
        return Err("Ese comando ya tiene resultado.".into());
    }
    let src = inbox.join(format!("{id}.json"));
    if !src.exists() {
        return Err("Ese comando ya no está en la cola.".into());
    }
    std::fs::rename(&src, done.join(format!("{id}.json")))
        .map_err(|e| format!("No se pudo rechazar: {e}"))?;
    queue_write_result(
        &app,
        &id,
        "rejected",
        serde_json::json!({ "error": "Rechazado por Damian en Herramientas." }),
    );
    Ok(format!("Rechazado {id}."))
}

/// API local de control (v0.6.14, opcional y APAGADA por defecto).
///
/// Seguridad:
/// - Solo escucha en 127.0.0.1, nunca en la red.
/// - Bearer token aleatorio guardado en app_data (0600 en Unix);
///   nunca se muestra en la UI ni viaja en URLs.
/// - Host debe ser loopback (anti DNS-rebinding), sin CORS.
/// - Lectura con token; escritura solo con segundo toggle explícito.
/// - Cuerpo máximo 16 KiB, una conexión a la vez, respuestas no-store.
/// - No expone cookies, contraseñas ni valores de sesión.
const CONTROL_API_PORT: u16 = 47615;
static CONTROL_API_RUNNING: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
static CONTROL_API_WRITE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[derive(Clone, Serialize)]
struct ControlApiInfo {
    enabled: bool,
    write_enabled: bool,
    running: bool,
    base_url: String,
    token_path: String,
}

fn control_api_token_path(app: &AppHandle) -> Option<std::path::PathBuf> {
    let dir = app.path().app_data_dir().ok()?;
    let _ = std::fs::create_dir_all(&dir);
    Some(dir.join("control-api-token.txt"))
}

fn random_token() -> Result<String, String> {
    use std::io::Read;
    let mut bytes = [0u8; 32];
    std::fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut bytes))
        .map_err(|e| format!("No se pudo generar token seguro: {e}"))?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

fn ensure_control_token(app: &AppHandle) -> Result<String, String> {
    let path = control_api_token_path(app).ok_or("Sin carpeta de datos.".to_string())?;
    if let Ok(existing) = std::fs::read_to_string(&path) {
        let token = existing.trim().to_string();
        if token.len() >= 32 && token.chars().all(|c| c.is_ascii_hexdigit()) {
            return Ok(token);
        }
    }
    let token = random_token()?;
    std::fs::write(&path, format!("{token}\n"))
        .map_err(|e| format!("No se pudo guardar el token: {e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(token)
}

fn control_api_info(app: &AppHandle) -> ControlApiInfo {
    // Fix v0.6.17 (E0597): ligar el resultado de `state.lock()` a una
    // variable; como temporal en el match final del bloque, el guard
    // prestaba de `state` más allá de su vida (patrón del fix v0.6.13).
    let (enabled, write_enabled) = {
        let state = app.state::<Mutex<AppState>>();
        let locked = state.lock();
        match &locked {
            Ok(guard) => (guard.control_api_enabled, guard.control_api_write_enabled),
            Err(_) => (false, false),
        }
    };
    ControlApiInfo {
        enabled,
        write_enabled,
        running: CONTROL_API_RUNNING.load(std::sync::atomic::Ordering::Relaxed),
        base_url: format!("http://127.0.0.1:{CONTROL_API_PORT}"),
        token_path: control_api_token_path(app)
            .map(|p| p.display().to_string())
            .unwrap_or_default(),
    }
}

#[tauri::command]
async fn get_control_api(app: AppHandle) -> Result<ControlApiInfo, String> {
    Ok(control_api_info(&app))
}

#[tauri::command]
async fn set_control_api(
    app: AppHandle,
    enabled: bool,
    write_enabled: bool,
) -> Result<ControlApiInfo, String> {
    {
        let state = app.state::<Mutex<AppState>>();
        let mut guard = state.lock().map_err(|_| "Estado bloqueado.".to_string())?;
        guard.control_api_enabled = enabled;
        guard.control_api_write_enabled = enabled && write_enabled;
    }
    persist(&app);
    sync_control_api(&app)?;
    Ok(control_api_info(&app))
}

#[tauri::command]
async fn rotate_control_api_token(app: AppHandle) -> Result<ControlApiInfo, String> {
    let path = control_api_token_path(&app).ok_or("Sin carpeta de datos.".to_string())?;
    let token = random_token()?;
    std::fs::write(&path, format!("{token}\n"))
        .map_err(|e| format!("No se pudo rotar el token: {e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    }
    // Reiniciar listener para que el token viejo deje de servir ya.
    CONTROL_API_RUNNING.store(false, std::sync::atomic::Ordering::Relaxed);
    std::thread::sleep(std::time::Duration::from_millis(250));
    sync_control_api(&app)?;
    Ok(control_api_info(&app))
}

fn sync_control_api(app: &AppHandle) -> Result<(), String> {
    let info = control_api_info(app);
    CONTROL_API_WRITE.store(
        info.enabled && info.write_enabled,
        std::sync::atomic::Ordering::Relaxed,
    );
    if !info.enabled {
        CONTROL_API_RUNNING.store(false, std::sync::atomic::Ordering::Relaxed);
        return Ok(());
    }
    if CONTROL_API_RUNNING.swap(true, std::sync::atomic::Ordering::Relaxed) {
        return Ok(());
    }
    let token = ensure_control_token(app)?;
    let handle = app.clone();
    std::thread::spawn(move || {
        let listener = match std::net::TcpListener::bind(("127.0.0.1", CONTROL_API_PORT)) {
            Ok(listener) => listener,
            Err(_) => {
                CONTROL_API_RUNNING.store(false, std::sync::atomic::Ordering::Relaxed);
                return;
            }
        };
        let _ = listener.set_nonblocking(true);
        while CONTROL_API_RUNNING.load(std::sync::atomic::Ordering::Relaxed) {
            match listener.accept() {
                Ok((mut stream, _addr)) => {
                    let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(5)));
                    let _ = stream.set_write_timeout(Some(std::time::Duration::from_secs(5)));
                    handle_control_request(&handle, &token, &mut stream);
                }
                Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(std::time::Duration::from_millis(80));
                }
                Err(_) => break,
            }
        }
        CONTROL_API_RUNNING.store(false, std::sync::atomic::Ordering::Relaxed);
    });
    Ok(())
}

fn constant_time_eq(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let mut diff = (a.len() ^ b.len()) as u8;
    for i in 0..a.len().max(b.len()) {
        diff |= a.get(i).copied().unwrap_or(0) ^ b.get(i).copied().unwrap_or(0);
    }
    diff == 0
}

fn loopback_host(host: &str) -> bool {
    let host = host.trim().to_ascii_lowercase();
    let name = host
        .strip_prefix('[')
        .and_then(|h| h.split(']').next())
        .unwrap_or_else(|| host.split(':').next().unwrap_or(""));
    matches!(name, "127.0.0.1" | "localhost" | "::1")
}

fn percent_decode(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(byte) = u8::from_str_radix(hex, 16) {
                    out.push(byte);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(if bytes[i] == b'+' { b' ' } else { bytes[i] });
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn query_param(query: &str, key: &str) -> Option<String> {
    query
        .split('&')
        .filter_map(|pair| {
            let (k, v) = pair.split_once('=')?;
            (percent_decode(k) == key).then(|| percent_decode(v))
        })
        .next()
}

fn tab_matches_query(tab: &TabInfo, query: &str) -> bool {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return true;
    }
    format!(
        "{} {} {} {} {} {} {} {}",
        tab.position, tab.slot, tab.name, tab.account, tab.tag, tab.group_id, tab.url, tab.label
    )
    .to_lowercase()
    .contains(&q)
}

fn api_tab_json(window_label: &str, tab: &TabInfo, focused: bool) -> serde_json::Value {
    serde_json::json!({
        "window": window_label,
        "slot": tab.slot,
        "position": tab.position,
        "label": tab.label,
        "name": tab.name,
        "account": tab.account,
        "avatar_url": tab.avatar_url,
        "tag": tab.tag,
        "group_id": tab.group_id,
        "color": tab.color,
        "url": tab.url,
        "zoom": tab.zoom,
        "muted": tab.muted,
        "suspended": tab.suspended,
        "focused": focused,
    })
}

fn api_snapshot(app: &AppHandle) -> Result<Vec<WindowState>, String> {
    let state = app.state::<Mutex<AppState>>();
    let guard = state.lock().map_err(|_| "Estado bloqueado.".to_string())?;
    Ok(guard.windows.clone())
}

fn api_write_enabled() -> bool {
    CONTROL_API_WRITE.load(std::sync::atomic::Ordering::Relaxed)
}

fn handle_control_request(app: &AppHandle, token: &str, stream: &mut std::net::TcpStream) {
    use std::io::{Read, Write};
    let mut buf = [0u8; 32768];
    let mut used = 0usize;
    let header_end = loop {
        if used >= buf.len() {
            return api_respond(stream, 413, serde_json::json!({"error":"too_large"}));
        }
        match stream.read(&mut buf[used..]) {
            Ok(0) => return,
            Ok(n) => {
                used += n;
                if let Some(pos) = buf[..used].windows(4).position(|w| w == b"\r\n\r\n") {
                    break pos + 4;
                }
            }
            Err(_) => return,
        }
    };
    let head = String::from_utf8_lossy(&buf[..header_end]).into_owned();
    let mut lines = head.lines();
    let Some(request_line) = lines.next() else {
        return;
    };
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let target = parts.next().unwrap_or("/");
    let mut host = String::new();
    let mut auth = String::new();
    let mut content_length = 0usize;
    for line in lines {
        if let Some((name, value)) = line.split_once(':') {
            match name.trim().to_ascii_lowercase().as_str() {
                "host" => host = value.trim().to_string(),
                "authorization" => auth = value.trim().to_string(),
                "content-length" => content_length = value.trim().parse().unwrap_or(0),
                _ => {}
            }
        }
    }
    if !loopback_host(&host) {
        return api_respond(
            stream,
            403,
            serde_json::json!({"error":"host_not_loopback"}),
        );
    }
    if content_length > 16384 {
        return api_respond(stream, 413, serde_json::json!({"error":"body_too_large"}));
    }
    while used - header_end < content_length && used < buf.len() {
        match stream.read(&mut buf[used..]) {
            Ok(0) => break,
            Ok(n) => used += n,
            Err(_) => break,
        }
    }
    let body = &buf[header_end..(header_end + content_length).min(used)];
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    if method == "GET" && path == "/health" {
        return api_respond(
            stream,
            200,
            serde_json::json!({
                "ok": true, "app": "Muse Hub", "version": env!("CARGO_PKG_VERSION"),
                "write_enabled": api_write_enabled()
            }),
        );
    }
    let presented = auth.strip_prefix("Bearer ").unwrap_or("");
    if !constant_time_eq(presented, token) {
        return api_respond(stream, 401, serde_json::json!({"error":"unauthorized"}));
    }
    let json_body: serde_json::Value = if body.is_empty() {
        serde_json::json!({})
    } else {
        match serde_json::from_slice(body) {
            Ok(v) => v,
            Err(_) => return api_respond(stream, 400, serde_json::json!({"error":"invalid_json"})),
        }
    };
    let window_label = json_body
        .get("window")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .or_else(|| query_param(query, "window"))
        .unwrap_or_else(|| "main".to_string());

    if method == "GET" && path == "/v1/windows" {
        return match api_snapshot(app) {
            Ok(windows) => api_respond(
                stream,
                200,
                serde_json::json!({
                    "windows": windows.iter().map(|w| serde_json::json!({
                        "label": w.label, "index": w.index, "preset": w.preset,
                        "group_id": w.group_id, "title": w.title,
                        "active_group_id": w.active_group_id,
                        "tabs": w.tabs.len(), "focused_label": w.focused_label,
                        "scroll_y": w.scroll_y
                    })).collect::<Vec<_>>()
                }),
            ),
            Err(e) => api_respond(stream, 500, serde_json::json!({"error": e})),
        };
    }
    if method == "GET" && path == "/v1/groups" {
        let state = app.state::<Mutex<AppState>>();
        // Fix v0.6.17 (E0597): guard ligado a variable, no temporal.
        let locked = state.lock();
        return match &locked {
            Ok(guard) => api_respond(
                stream,
                200,
                serde_json::json!({
                    "groups": guard.groups.iter().map(|g| serde_json::json!({
                        "id": g.id, "name": g.name, "color": g.color,
                        "total": guard.windows.iter().flat_map(|w| w.tabs.iter())
                            .filter(|t| t.group_id == g.id).count(),
                        "window": guard.windows.iter()
                            .find(|w| w.group_id == g.id)
                            .map(|w| w.label.clone()).unwrap_or_default(),
                        "bots": guard.windows.iter().flat_map(|w| {
                            w.tabs.iter().filter(|t| t.group_id == g.id)
                                .map(|t| api_tab_json(&w.label, t, false))
                                .collect::<Vec<_>>()
                        }).collect::<Vec<_>>()
                    })).collect::<Vec<_>>()
                }),
            ),
            Err(_) => api_respond(stream, 500, serde_json::json!({"error":"locked"})),
        };
    }
    if method == "GET" && path == "/v1/tabs" {
        let q = query_param(query, "q").unwrap_or_default();
        return match api_snapshot(app) {
            Ok(windows) => {
                let Some(win) = windows.iter().find(|w| w.label == window_label) else {
                    return api_respond(
                        stream,
                        404,
                        serde_json::json!({"error":"window_not_found"}),
                    );
                };
                let tabs: Vec<_> = win
                    .tabs
                    .iter()
                    .filter(|t| tab_matches_query(t, &q))
                    .map(|t| {
                        api_tab_json(
                            &win.label,
                            t,
                            win.focused_label.as_deref() == Some(t.label.as_str()),
                        )
                    })
                    .collect();
                api_respond(
                    stream,
                    200,
                    serde_json::json!({
                        "window": win.label, "total": win.tabs.len(),
                        "count": tabs.len(), "tabs": tabs
                    }),
                )
            }
            Err(e) => api_respond(stream, 500, serde_json::json!({"error": e})),
        };
    }
    // /v1/tabs/{slot} y acciones /v1/tabs/{slot}/{action}
    let segments: Vec<&str> = path.trim_matches('/').split('/').collect();
    if segments.len() >= 3 && segments[0] == "v1" && segments[1] == "tabs" {
        let Ok(slot) = segments[2].parse::<u64>() else {
            return api_respond(stream, 400, serde_json::json!({"error":"invalid_slot"}));
        };
        let windows = match api_snapshot(app) {
            Ok(w) => w,
            Err(e) => return api_respond(stream, 500, serde_json::json!({"error": e})),
        };
        let Some(win) = windows.iter().find(|w| w.label == window_label) else {
            return api_respond(stream, 404, serde_json::json!({"error":"window_not_found"}));
        };
        let Some(tab) = win.tabs.iter().find(|t| t.slot == slot) else {
            return api_respond(stream, 404, serde_json::json!({"error":"tab_not_found"}));
        };
        if method == "GET" && segments.len() == 3 {
            return api_respond(
                stream,
                200,
                api_tab_json(
                    &win.label,
                    tab,
                    win.focused_label.as_deref() == Some(tab.label.as_str()),
                ),
            );
        }
        if method != "POST" || segments.len() != 4 {
            return api_respond(
                stream,
                405,
                serde_json::json!({"error":"method_not_allowed"}),
            );
        }
        if !api_write_enabled() {
            return api_respond(stream, 403, serde_json::json!({"error":"write_disabled"}));
        }
        let label = tab.label.clone();
        return match segments[3] {
            "focus" => {
                let focused = json_body
                    .get("focused")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(true);
                let state = app.state::<Mutex<AppState>>();
                let result = with_window(&state, &window_label, |win| {
                    win.focused_label = if focused { Some(label.clone()) } else { None };
                    win.focused_label.clone()
                });
                match result {
                    Ok(f) => {
                        schedule_relayout(app, &window_label);
                        api_respond(
                            stream,
                            200,
                            serde_json::json!({"ok":true,"focused_label":f}),
                        )
                    }
                    Err(e) => api_respond(stream, 500, serde_json::json!({"error":e})),
                }
            }
            "navigate" => {
                let Some(raw) = json_body.get("url").and_then(|v| v.as_str()) else {
                    return api_respond(stream, 400, serde_json::json!({"error":"url_required"}));
                };
                match normalize_url(raw) {
                    Ok(url) => {
                        let url_text = url.to_string();
                        let label2 = label.clone();
                        let moved = on_main(app, move |app| {
                            app.get_webview(&label2)
                                .ok_or_else(|| "tab_not_found".to_string())?
                                .navigate(url)
                                .map_err(|e| e.to_string())
                        });
                        match moved {
                            Ok(Ok(())) => {
                                let state = app.state::<Mutex<AppState>>();
                                let _ = with_window(&state, &window_label, |win| {
                                    if let Some(t) = win.tabs.iter_mut().find(|t| t.label == label)
                                    {
                                        t.url = url_text.clone();
                                    }
                                });
                                persist(app);
                                api_respond(
                                    stream,
                                    200,
                                    serde_json::json!({"ok":true,"url":url_text}),
                                )
                            }
                            Ok(Err(e)) => api_respond(stream, 500, serde_json::json!({"error":e})),
                            Err(e) => api_respond(stream, 500, serde_json::json!({"error":e})),
                        }
                    }
                    Err(e) => api_respond(stream, 400, serde_json::json!({"error":e})),
                }
            }
            "scroll" => {
                let delta = json_body
                    .get("delta_y")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0);
                if !delta.is_finite() || delta.abs() > 20000.0 {
                    return api_respond(
                        stream,
                        400,
                        serde_json::json!({"error":"invalid_delta_y"}),
                    );
                }
                let dy = (delta * 3.0).round();
                let moved = on_main(app, move |app| {
                    app.get_webview(&label)
                        .ok_or_else(|| "tab_not_found".to_string())?
                        .eval(format!("window.scrollBy(0, {dy});"))
                        .map_err(|e| e.to_string())
                });
                match moved {
                    Ok(Ok(())) => api_respond(stream, 200, serde_json::json!({"ok":true})),
                    Ok(Err(e)) => api_respond(stream, 500, serde_json::json!({"error":e})),
                    Err(e) => api_respond(stream, 500, serde_json::json!({"error":e})),
                }
            }
            _ => api_respond(stream, 404, serde_json::json!({"error":"action_not_found"})),
        };
    }
    if method == "POST" && path == "/v1/scroll" {
        if !api_write_enabled() {
            return api_respond(stream, 403, serde_json::json!({"error":"write_disabled"}));
        }
        let scroll_y = json_body
            .get("scroll_y")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0);
        if !scroll_y.is_finite() || scroll_y < 0.0 || scroll_y > 1_000_000.0 {
            return api_respond(stream, 400, serde_json::json!({"error":"invalid_scroll_y"}));
        }
        let state = app.state::<Mutex<AppState>>();
        return match with_window(&state, &window_label, |win| {
            win.scroll_y = scroll_y;
            win.scroll_y
        }) {
            Ok(applied) => {
                schedule_relayout(app, &window_label);
                api_respond(
                    stream,
                    200,
                    serde_json::json!({"ok":true,"scroll_y":applied}),
                )
            }
            Err(e) => api_respond(stream, 404, serde_json::json!({"error":e})),
        };
    }
    if method == "POST" && path == "/v1/broadcast" {
        if !api_write_enabled() {
            return api_respond(stream, 403, serde_json::json!({"error":"write_disabled"}));
        }
        let Some(message) = json_body.get("message").and_then(|v| v.as_str()) else {
            return api_respond(stream, 400, serde_json::json!({"error":"message_required"}));
        };
        let slots: Vec<u64> = json_body
            .get("slots")
            .and_then(|v| v.as_array())
            .map(|a| a.iter().filter_map(|v| v.as_u64()).collect())
            .unwrap_or_default();
        let labels = if slots.is_empty() {
            None
        } else {
            match api_snapshot(app) {
                Ok(windows) => windows.iter().find(|w| w.label == window_label).map(|w| {
                    w.tabs
                        .iter()
                        .filter(|t| slots.contains(&t.slot))
                        .map(|t| t.label.clone())
                        .collect::<Vec<_>>()
                }),
                Err(_) => None,
            }
        };
        let group_id = json_body
            .get("group_id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let labels = if group_id.is_empty() {
            labels
        } else {
            match api_snapshot(app) {
                Ok(windows) => windows.iter().find(|w| w.label == window_label).map(|w| {
                    w.tabs
                        .iter()
                        .filter(|t| t.group_id == group_id)
                        .map(|t| t.label.clone())
                        .collect::<Vec<_>>()
                }),
                Err(_) => None,
            }
        };
        if (!slots.is_empty() || !group_id.is_empty())
            && labels.as_ref().map(|l| l.is_empty()).unwrap_or(true)
        {
            return api_respond(
                stream,
                404,
                serde_json::json!({"error":"targets_not_found"}),
            );
        }
        let delay = json_body.get("delay_secs").and_then(|v| v.as_f64());
        let start_at = json_body
            .get("start_at")
            .and_then(|v| v.as_u64())
            .map(|v| v as usize);
        return match start_broadcast(app, window_label, message.to_string(), labels, delay, start_at) {
            Ok(result) => api_respond(
                stream,
                202,
                serde_json::json!({
                    "ok": true, "total": result.total, "details": result.details
                }),
            ),
            Err(e) => api_respond(stream, 409, serde_json::json!({"error":e})),
        };
    }
    let _ = stream.flush();
    api_respond(stream, 404, serde_json::json!({"error":"not_found"}))
}

fn api_respond(stream: &mut std::net::TcpStream, status: u16, body: serde_json::Value) {
    use std::io::Write;
    let reason = match status {
        200 => "OK",
        202 => "Accepted",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        409 => "Conflict",
        413 => "Payload Too Large",
        _ => "Internal Server Error",
    };
    let text = body.to_string();
    let response = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n{text}",
        text.len()
    );
    let _ = stream.write_all(response.as_bytes());
    let _ = stream.flush();
}

/// v0.8.7: log detallado en app_data_dir/muse-hub.log (timestamp,
/// versión, evento). Sin claves/sesiones/contenido de pestañas.
fn hub_log(app: &AppHandle, event: &str) {
    if let Ok(dir) = app.path().app_data_dir() {
        let _ = std::fs::create_dir_all(&dir);
        // v0.9.1 rotación: log >1MB se reinicia, nunca crece sin fin.
        let path = dir.join("muse-hub.log");
        if std::fs::metadata(&path).map(|m| m.len() > 1_000_000).unwrap_or(false) {
            let _ = std::fs::rename(&path, dir.join("muse-hub.log.1"));
        }
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("muse-hub.log")) {
            let ts = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
            let _ = writeln!(f, "[{ts}] v{} {event}", env!("CARGO_PKG_VERSION")); let _ = f.flush(); let _ = f.sync_data();
        }
    }
}

/// v0.8.3: log local de panics/errores en app_data_dir/muse-hub.log
/// para diagnosticar crashes sin adivinar. Sin claves ni sesiones.
fn install_panic_log(app: &AppHandle) {
    if let Ok(dir) = app.path().app_data_dir() {
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("muse-hub.log");
        std::panic::set_hook(Box::new(move |info| {
            use std::io::Write;
            if let Ok(mut f) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&path)
            {
                let bt = std::backtrace::Backtrace::force_capture();
                let ts = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
                let thread = std::thread::current().name().unwrap_or("?").to_string();
                let _ = writeln!(f, "[{ts}] panic v{} hilo={thread}: {info}\n{bt}", env!("CARGO_PKG_VERSION"));
                let _ = f.flush(); let _ = f.sync_data();
            }
        }));
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        // Segunda apertura (v0.7.9): si ya corre, la nueva instancia
        // no crea ventanas ni perfiles duplicados; enfoca la última
        // ventana de la instancia viva y sale.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            let label = {
                let state = app.state::<Mutex<AppState>>();
                state
                    .lock()
                    .map(|g| g.last_window_label.clone())
                    .unwrap_or_default()
            };
            let window = app
                .get_window(&label)
                .or_else(|| app.get_window("main"))
                .or_else(|| app.windows().into_values().next());
            if let Some(window) = window {
                let _ = window.show();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .manage(Mutex::new(AppState::default()))
        .manage(live::LiveState::default())
        .setup(|app| {
            install_panic_log(app.handle());
            // v0.9.8 modo seguro: marcador de arranque. Si el
            // arranque anterior no sobrevivió 30s (crash al abrir),
            // este arranque restaura máximo 8 pestañas activas y
            // suspende el resto (sesiones intactas, ▶ reanuda).
            let startup_marker = app.path().app_data_dir().ok().map(|d| d.join("startup.pending"));
            let safe_mode = startup_marker.as_ref().map(|m| m.exists()).unwrap_or(false);
            // Salida no limpia (2026-12-23): app.running vive TODA la
            // sesión y solo se borra en salida limpia (RunEvent::Exit).
            // Antes solo existía startup.pending (30 s): un crash a
            // los 5 min no se detectaba y al reabrir se restauraba la
            // última ventana en silencio (incidente "solo 6").
            let running_marker = app.path().app_data_dir().ok().map(|d| d.join("app.running"));
            let unclean_exit = safe_mode
                || running_marker.as_ref().map(|m| m.exists()).unwrap_or(false);
            if let Some(marker) = &running_marker {
                if let Some(parent) = marker.parent() { let _ = std::fs::create_dir_all(parent); }
                let _ = std::fs::write(marker, b"running");
                if let Ok(mut slot) = running_marker_path().lock() {
                    *slot = Some(marker.clone());
                }
            }
            if unclean_exit && !safe_mode {
                hub_log(app.handle(), "salida anterior no limpia: se ofrece selector de ventanas guardadas");
            }
            if let Some(marker) = &startup_marker {
                if let Some(parent) = marker.parent() { let _ = std::fs::create_dir_all(parent); }
                let _ = std::fs::write(marker, b"pending");
                let marker2 = marker.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_secs(30));
                    // Arranque conservador: abrir 28 tarda minutos
                    // a propósito; el marcador de modo seguro vive
                    // hasta que el spawn estabiliza, si no un crash
                    // abriendo a los 60 s no se detectaba como tal.
                    while spawn_active().load(std::sync::atomic::Ordering::SeqCst) > 0 {
                        std::thread::sleep(std::time::Duration::from_secs(5));
                    }
                    let _ = std::fs::remove_file(marker2);
                });
            }
            if safe_mode {
                hub_log(app.handle(), "arranque en modo seguro: crash previo al abrir, máximo 8 pestañas activas");
            }
            // Restaurar estado guardado (bug v0.16): MERGE de todas
            // las ventanas que estaban abiertas, cada grupo con su
            // estado independiente; la enfocada es el grupo
            // correcto (28/29), no la última separada (7). Spawn
            // staggered serializado por la cola global de siempre.
            let mut restored = load_state(app.handle());
            // v0.9.8 lazy startup SIEMPRE: solo las primeras 12
            // pestañas (8 en modo seguro) cargan al abrir; el resto
            // nace suspendido y se despierta solo, 1 cada 5s desde
            // los 20s. Restaurar 50 muse.ai a la vez crasheaba.
            let startup_cap = if safe_mode { 4 } else { usize::MAX }; // v0.20 TODAS cargan real escalonadas (29/29), sin cap 6; solo modo seguro tras crash limita y el resto despierta en cola
            // Solo se suspende en ventanas que SE VAN A ABRIR: antes
            // el cap mutaba también ventanas dormidas y el persist
            // del wake les dejaba pestañas suspendidas guardadas.
            let to_open_early = startup_window_labels(&restored);
            let mut wake_queue: Vec<(String, String, String)> = Vec::new();
            for win in restored.windows.iter_mut() {
                if !to_open_early.contains(&win.label) {
                    continue;
                }
                // Incluye los ya guardados suspendidos: carga
                // progresiva completa sin reanudar a mano.
                wake_queue.extend(queue_progressive_wake(&win.label.clone(), &mut win.tabs, startup_cap));
            }
            // Compuerta recovery ANTES de spawn/wake (2026-12-26):
            // si el selector va a salir, ningún webview carga atrás
            // mientras Damian elige. Spawn + wake quedan retenidos
            // en pending_startup hasta resolve_startup_recovery.
            let to_open = startup_window_labels(&restored);
            let restored_label = to_open.last().cloned().unwrap_or_else(|| "main".into());
            let recovery =
                build_startup_recovery(&restored, &restored_label, unclean_exit, safe_mode);
            let recovery_gate = recovery_gate_needed(&recovery);
            if recovery_gate {
                if let Ok(mut slot) = startup_recovery().lock() {
                    *slot = Some(recovery);
                }
                hub_log(
                    app.handle(),
                    &format!(
                        "recovery gate: selector antes de spawn, retenida {restored_label} sin cargar webviews"
                    ),
                );
            }
            let windows = restored.windows.clone();
            match app.state::<Mutex<AppState>>().lock() {
                Ok(mut g) => *g = restored,
                Err(poisoned) => *poisoned.into_inner() = restored,
            }
            let mut held: Vec<(String, u64)> = Vec::new();
            for win in windows.iter().filter(|w| to_open.contains(&w.label)) {
                if win.label != "main" && app.get_window(&win.label).is_none() {
                    let _ = WebviewWindowBuilder::new(
                        app.handle(),
                        &win.label,
                        WebviewUrl::App("index.html".into()),
                    )
                    .disable_drag_drop_handler()
                    .title(window_title(win))
                    .inner_size(1400.0, 900.0)
                    .min_inner_size(800.0, 600.0)
                    .build();
                }
                watch_resize(app.handle(), &win.label);
                if recovery_gate {
                    held.push((win.label.clone(), win.index));
                } else {
                    spawn_tabs_staggered(app.handle(), &win.label, &win.tabs, win.index);
                }
            }
            if recovery_gate {
                if let Ok(mut slot) = pending_startup().lock() {
                    *slot = Some(PendingStartup {
                        restored_label: restored_label.clone(),
                        held,
                        wake_queue,
                    });
                }
            } else {
                launch_wake_queue(app.handle(), wake_queue);
            }
            // La principal la crea la config sí o sí: si la última
            // fue otra, se oculta dormida (sin cargar sus pestañas)
            // en vez de salir como ventana extra.
            if !to_open.iter().any(|l| l == "main") {
                if let Some(main) = app.get_window("main") {
                    let _ = main.hide();
                }
            }
            if let Some(last) = to_open.last() {
                if let Some(window) = app.get_window(last) {
                    let _ = window.show();
                    let _ = window.set_focus();
                }
            }
            // API local opcional (v0.6.14): solo si Damian la activó.
            let _ = sync_control_api(app.handle());
            // Puente Muse→Hub (v0.7.2): carpetas de la cola listas
            // para que Muse deje comandos; ejecutar sigue pidiendo
            // toggle + aprobación en Herramientas.
            let _ = queue_dirs(app.handle());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            open_tabs,
            move_tab,
            set_search_preview,
            open_group,
            open_group_with_tabs,
            scroll_tab,
            close_tab,
            open_inner_tab,
            select_inner_tab,
            close_inner_tab,
            refresh_tab,
            clear_tab_data,
            set_tab_zoom,
            set_all_tabs_zoom,
            close_all,
            set_focus,
            set_cards_mode,
            set_cards_panel,
            set_preset,
            set_columns,
            set_grid,
            set_scroll,
            relayout_window,
            get_boot_progress,
            get_startup_recovery,
            dismiss_startup_recovery,
            resolve_startup_recovery,
            dismiss_boot_splash,
            set_container_webview_visible,
            set_container_menu_overlay,
            set_html_overlay,
            set_sidebar_width,
            scroll_grid_by,
            open_external,
            navigate_tab,
            tab_history,
            get_tab_url,
            tab_session_info,
            get_shared_profiles,
            set_shared_profile_enabled,
            open_shared_login,
            clear_shared_profile,
            probe_passkeys,
            set_tabs_visible,
            broadcast_message,
            broadcast_list,
            broadcast_checkpoint_status,
            broadcast_discard_checkpoint,
            broadcast_resume,
            broadcast_cancel,
            broadcast_pause,
            broadcast_set_delay,
            check_tabs_status,
            approve_tab,
            focus_approval_container,
            check_tabs_usage,
            reload_all,
            restart_all_tabs,
            open_url_all,
            close_duplicates,
            duplicate_tab,
            set_tab_meta,
            set_tab_avatar,
            set_control_bar_height,
            suspend_tab,
            suspend_inactive,
            set_tab_muted,
            open_tabs_with_urls,
            open_group_urls,
            set_active_group,
            assign_tab_group,
            create_bot_group,
            update_bot_group,
            delete_bot_group,
            move_bot_group,
            open_bot_group,
            open_panel_window,
            open_container_window,
            return_container_window,
            set_toolkit_collapsed,
            open_saved_window,
            set_restore_last_window_only,
            add_tab_note,
            delete_tab_note,
            set_default_url,
            get_control_api,
            set_control_api,
            rotate_control_api_token,
            get_command_queue,
            set_command_queue,
            get_history,
            delete_history_entry,
            delete_closed_tab,
            clear_history,
            restore_closed_tab,
            restore_all_closed,
            approve_queue_command,
            reject_queue_command,
            live::live_get_profiles,
            live::live_create_profile,
            live::live_save_profile,
            live::live_delete_profile,
            live::live_ffmpeg_ok,
            live::live_install_ffmpeg,
            live::live_start,
            live::live_stop,
            live::live_status,
            live::live_list_devices,
            live::live_test_source,
            live::live_open_privacy,
            get_layout
        ])
        .build(tauri::generate_context!())
        .expect("error al iniciar Muse Hub")
        .run(|_app, event| {
            // Salida limpia: borrar app.running para que el próximo
            // arranque no se marque como crash.
            if let tauri::RunEvent::Exit = event {
                if let Ok(slot) = running_marker_path().lock() {
                    if let Some(marker) = slot.as_ref() {
                        let _ = std::fs::remove_file(marker);
                    }
                }
            }
        });
}

fn running_marker_path() -> &'static Mutex<Option<std::path::PathBuf>> {
    use std::sync::OnceLock;
    static PATH: OnceLock<Mutex<Option<std::path::PathBuf>>> = OnceLock::new();
    PATH.get_or_init(|| Mutex::new(None))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn global_zoom_steps_reset_and_clamps() {
        // v0.7.2 zoom general: paso conserva diferencias, reset iguala.
        assert_eq!(zoomed(1.0, -0.1, None), 0.9);
        assert_eq!(zoomed(0.8, 0.1, None), 0.9);
        assert_eq!(zoomed(1.7, 0.0, Some(1.0)), 1.0);
        assert_eq!(zoomed(0.5, -0.1, None), MIN_ZOOM);
        assert_eq!(zoomed(2.0, 0.1, None), MAX_ZOOM);
        assert_eq!(zoomed(0.30000000004, 0.1, None), 0.5);
    }

    #[test]
    fn queue_command_validation() {
        // v0.7.2 puente Muse→Hub: allowlist + expiración + id.
        let now = 1_000_000u64;
        let ok = parse_queue_command(
            "cmd-20261219-001",
            br#"{"id":"cmd-20261219-001","action":"zoom_all","delta":-0.1,"created_at":999900,"reason":"probar"}"#,
            now,
        )
        .unwrap();
        assert!(queue_summary(&ok).contains("TODOS"));
        // Acción fuera de allowlist (shell/borrar) nunca pasa.
        assert!(parse_queue_command(
            "cmd-20261219-002",
            br#"{"id":"cmd-20261219-002","action":"shell","created_at":999900}"#,
            now,
        )
        .is_err());
        // Expirado, id que no coincide, campo extra, http no-https.
        assert!(parse_queue_command(
            "cmd-20261219-003",
            br#"{"id":"cmd-20261219-003","action":"status","created_at":900000}"#,
            now,
        )
        .is_err());
        assert!(parse_queue_command(
            "cmd-20261219-004",
            br#"{"id":"otro-id-12345","action":"status","created_at":999900}"#,
            now,
        )
        .is_err());
        assert!(parse_queue_command(
            "cmd-20261219-005",
            br#"{"id":"cmd-20261219-005","action":"status","created_at":999900,"eval":"x"}"#,
            now,
        )
        .is_err());
        assert!(parse_queue_command(
            "cmd-20261219-006",
            br#"{"id":"cmd-20261219-006","action":"navigate","slot":3,"url":"http://example.com","created_at":999900}"#,
            now,
        )
        .is_err());
        let b = parse_queue_command(
            "cmd-20261219-007",
            br#"{"id":"cmd-20261219-007","action":"broadcast","message":"hola","group_id":"tonakayo","created_at":999900}"#,
            now,
        )
        .unwrap();
        assert!(queue_summary(&b).contains("«hola»"));
        // v0.7.8 alias que Muse mandó y salían inválidos:
        // target:"all" + delay_seconds, group:, target:<grupo>,
        // created_at ISO y epoch como string.
        let all = parse_queue_command(
            "cmd-20261219-008",
            br#"{"id":"cmd-20261219-008","action":"broadcast","message":"hola","target":"all","delay_seconds":5,"created_at":999900}"#,
            now,
        )
        .unwrap();
        assert_eq!(all.target, "all");
        assert_eq!(all.delay_secs, Some(5.0));
        assert!(queue_summary(&all).contains("TODOS los contenedores"));
        let g = parse_queue_command(
            "cmd-20261219-009",
            br#"{"id":"cmd-20261219-009","action":"broadcast","message":"hola","group":"Tonakayo","created_at":"999900"}"#,
            now,
        )
        .unwrap();
        assert_eq!(g.group_id, "tonakayo");
        let t = parse_queue_command(
            "cmd-20261219-010",
            br#"{"id":"cmd-20261219-010","action":"broadcast","message":"hola","target":"radios","created_at":999900}"#,
            now,
        )
        .unwrap();
        assert_eq!(t.group_id, "radios");
        // ISO-8601 UTC: 1970-01-12T13:46:40Z = 1_000_000 epoch.
        let iso = parse_queue_command(
            "cmd-20261219-011",
            br#"{"id":"cmd-20261219-011","action":"status","created_at":"1970-01-12T13:46:40Z"}"#,
            now,
        )
        .unwrap();
        assert_eq!(iso.created_at, 1_000_000);
    }

    #[test]
    fn broadcast_targets_group_and_all_across_windows() {
        // Estado real de Damian (2026-12-19): main con group_id vacío
        // y el grupo tonakayo viviendo en grupo-3. Antes: aprobado
        // pero "Ningún contenedor coincide". Ahora resuelve.
        let mut main = WindowState::new("main", 1);
        main.active_group_id = "tonakayo".into();
        let mut a = TabInfo::new(1, "tab-1".into(), "https://muse.ai/".into());
        a.name = "esmy.site@gmail.com".into();
        let mut b = TabInfo::new(2, "tab-2".into(), "https://muse.ai/".into());
        b.name = "remeda96@gmail.com".into();
        main.tabs = vec![a, b];
        let mut grupo = WindowState::new("grupo-3", 3);
        grupo.group_id = "tonakayo".into();
        grupo.title = "Tonakayo".into();
        let mut c = TabInfo::new(1, "tab-grupo-3-1".into(), "https://muse.ai/".into());
        c.group_id = "tonakayo".into();
        c.name = "ghl@ghl.tonakayo.com".into();
        let mut dup = TabInfo::new(2, "tab-grupo-3-2".into(), "https://muse.ai/".into());
        dup.group_id = "tonakayo".into();
        dup.name = "remeda96@gmail.com".into(); // misma cuenta que main
        grupo.tabs = vec![c, dup];
        let windows = vec![main, grupo];
        // Grupo pedido desde main: encuentra grupo-3, sin duplicar.
        let (progress, targets) =
            resolve_broadcast_targets(&windows, "main", &[], "tonakayo").unwrap();
        assert_eq!(progress, "main");
        assert_eq!(targets.len(), 2);
        // Todos: todas las ventanas, cuenta duplicada una sola vez.
        let (_, all) = resolve_broadcast_targets(&windows, "main", &[], "").unwrap();
        assert_eq!(all.len(), 3);
        // Slots en main; slot inexistente en main cae a otra ventana.
        let (_, s) = resolve_broadcast_targets(&windows, "main", &[2], "").unwrap();
        assert_eq!(s[0].label, "tab-2");
        // Grupo desconocido: error con grupos conocidos, no vacío mudo.
        let err = match resolve_broadcast_targets(&windows, "main", &[], "nope") {
            Ok(_) => panic!("grupo desconocido debe fallar"),
            Err(e) => e,
        };
        assert!(err.contains("tonakayo"));
    }

    #[test]
    fn move_tab_renumbers_without_touching_profile() {
        let mut tabs: Vec<TabInfo> = (1..=4u64)
            .map(|slot| TabInfo::new(slot, format!("tab-{slot}"), "https://muse.ai/".into()))
            .collect();
        assert_eq!(move_tab_in_vec(&mut tabs, "tab-4", 1), Some(1));
        assert_eq!(
            tabs.iter()
                .map(|t| (t.label.as_str(), t.slot, t.position))
                .collect::<Vec<_>>(),
            vec![
                ("tab-4", 4, 1),
                ("tab-1", 1, 2),
                ("tab-2", 2, 3),
                ("tab-3", 3, 4)
            ]
        );
        // Número fuera de rango se recorta al final.
        assert_eq!(move_tab_in_vec(&mut tabs, "tab-4", 99), Some(4));
        assert_eq!(tabs[3].label, "tab-4");
        assert_eq!(move_tab_in_vec(&mut tabs, "nope", 1), None);
    }

    #[test]
    fn transfer_tab_to_solo_window_preserves_session() {
        // v0.7.0 ventana independiente: perfil/internas/grupo viajan,
        // la origen se renumera sin tocar slots de los demás.
        let mut state = AppState::default();
        let mut tab = TabInfo::new(3, "tab-3".into(), "https://muse.ai/".into());
        tab.position = 2;
        tab.name = "Bot Tres".into();
        tab.group_id = "tonakayo".into();
        tab.inner_tabs = vec![InnerTabInfo {
            id: 1,
            url: "https://example.com/".into(),
        }];
        tab.inner_active = 1;
        tab.inner_next = 2;
        state.windows[0].tabs = vec![
            TabInfo::new(1, "tab-1".into(), "https://muse.ai/".into()),
            tab,
        ];
        state.windows[0].tabs[0].position = 1;
        let mut solo = WindowState::new("solo-2", 2);
        solo.solo_origin = "main".into();
        state.windows.push(solo);
        let (moved, old) = transfer_tab(&mut state, "main", "tab-3", "solo-2").unwrap();
        assert_eq!(old, vec!["tab-3".to_string(), "tab-3-i1".to_string()]);
        assert_eq!(moved.label, "tab-solo-2-1");
        assert_eq!((moved.profile_index, moved.profile_slot), (1, 3));
        assert_eq!(moved.inner_active, 1);
        assert_eq!(moved.group_id, "tonakayo");
        assert_eq!(state.windows[0].tabs.len(), 1);
        assert_eq!(state.windows[0].tabs[0].position, 1);
        // Y de regreso a main: mismo perfil, slot libre nuevo.
        let (back, _) = transfer_tab(&mut state, "solo-2", "tab-solo-2-1", "main").unwrap();
        assert_eq!((back.profile_index, back.profile_slot), (1, 3));
        assert_eq!(back.position, 2);
        // Estado viejo sin solo_origin abre vacío.
        let win: WindowState =
            serde_json::from_str(r#"{"label":"main","index":1,"preset":"libre","tabs":[]}"#)
                .unwrap();
        assert!(win.solo_origin.is_empty());
    }

    #[test]
    fn grid_fills_area_without_dead_space() {
        // v0.7.1: 21 en 1900x900 libre = 5 cols; TODOS iguales sin
        // excepción (la última fila de 1 NO se estira: mismo ancho
        // que las demás y centrada), sin hueco abajo.
        let rects = cell_rects(21, None, 1900.0, 900.0, "libre", 0);
        // v0.15 legible: 5 cols x 5 filas, visibles 4 enteras de
        // 225 (nunca <220), contenido 1125 con scroll por fila.
        let bottom = rects.iter().map(|r| r.1 + r.3).fold(0.0, f64::max);
        assert!((rects[0].3 - 225.0).abs() < 0.01);
        assert!((bottom - 1125.0).abs() < 0.01);
        assert!(rects.iter().all(|r| (r.2 - rects[0].2).abs() < 0.01));
        assert!(rects.iter().all(|r| (r.3 - rects[0].3).abs() < 0.01));
        assert!((rects[20].0 - (1900.0 - rects[20].2) / 2.0).abs() < 0.01);
        // Ancho mínimo: 50 en 1900 no baja de MIN_CELL_WIDTH por
        // celda (menos columnas, más filas con scroll).
        let many = cell_rects(50, None, 1900.0, 900.0, "libre", 0);
        assert!(many[0].2 >= MIN_CELL_WIDTH);
        assert!(many.iter().all(|r| (r.2 - many[0].2).abs() < 0.01));
        // Preset 1920x1080: cada contenedor ocupa 2x2 celdas base.
        // 21 -> base 5x5, super 3 cols de 600px en 1800 de ancho.
        let wide = cell_rects(21, None, 1800.0, 900.0, "16:9", 0);
        assert!((wide[0].2 - 600.0).abs() < 0.01);
        // v0.8.5: filas visibles se estiran a llenar el alto (450=900/2).
        assert!((wide[0].3 - 450.0).abs() < 0.01);
        assert!((wide[1].0 - 600.0).abs() < 0.01);
        // Custom 640x360 en 1800: 3 cols, aspecto exacto 16:9.
        let custom = cell_rects(21, None, 1800.0, 900.0, "custom:640x360", 0);
        assert!((custom[0].2 - 600.0).abs() < 0.01);
        assert!((custom[0].3 - 450.0).abs() < 0.01);
        assert!(valid_preset("custom:640x360"));
        assert!(!valid_preset("custom:10x10"));
        // Sin sobreposición: rects disjuntos (salvo bordes).
        for (i, a) in rects.iter().enumerate() {
            for b in rects.iter().skip(i + 1) {
                let overlap = a.0 < b.0 + b.2 - 0.01
                    && b.0 < a.0 + a.2 - 0.01
                    && a.1 < b.1 + b.3 - 0.01
                    && b.1 < a.1 + a.3 - 0.01;
                assert!(!overlap);
            }
        }
    }

    #[test]
    fn geometry_every_webview_exactly_under_its_header() {
        // v0.8.1 (bug Damian 2026-12-19): TODOS los contenedores
        // idénticos al bueno, en cualquier fila. Simula N
        // contenedores x columnas 2-6 x presets x toolkit
        // expandido/colapsado x scroll por filas y afirma que cada
        // webview queda EXACTAMENTE bajo su header de 2 filas:
        // mismo x/ancho (inset GAP/2), borde superior = fondo del
        // header, sin tapar header ni scrollbar ni salirse abajo.
        for n in [1usize, 4, 12, 17, 25, 50] {
            for columns in [0u8, 2, 3, 4, 5, 6] {
                for preset in ["libre", "16:9", "9:16", "1:1", "custom:640x360"] {
                    for collapsed in [false, true] {
                        for (width, height) in [
                            (1512.0, 982.0),
                            (1400.0, 900.0),
                            (1024.0, 768.0),
                            (1920.0, 1080.0),
                        ] {
                            let mut win = WindowState::new("main", 1);
                            win.preset = preset.to_string();
                            win.columns = columns;
                            win.toolkit_collapsed = collapsed;
                            win.tabs = (1..=n as u64)
                                .map(|slot| {
                                    TabInfo::new(
                                        slot,
                                        format!("tab-{slot}"),
                                        "https://muse.ai/".into(),
                                    )
                                })
                                .collect();
                            // Scroll: arriba, 1 fila, 3 filas, fondo.
                            let base = compute_geometry(&win, width, height).unwrap();
                            let row_h = base.cells.first().map(|c| c.h).unwrap_or(0.0);
                            for scroll in [0.0, row_h, row_h * 3.0, row_h * 99.0] {
                                win.scroll_y = scroll;
                                let geom = compute_geometry(&win, width, height).unwrap();
                                assert_eq!(geom.cells.len(), n);
                                // Scroll siempre múltiplo de fila.
                                if row_h > 0.0 {
                                    let k = geom.scroll_y / row_h;
                                    assert!((k - k.round()).abs() < 0.001, "scroll no encajado");
                                }
                                for cell in &geom.cells {
                                    let Some((x, y, w, h)) = webview_rect(cell, &geom, height)
                                    else {
                                        continue;
                                    };
                                    let cell_top = cell.y - geom.scroll_y;
                                    // Mismo x/ancho que el header HTML.
                                    assert!((x - (geom.grid_x + cell.x + GAP / 2.0)).abs() < 0.01);
                                    assert!(x + w <= geom.grid_x + geom.grid_width + 0.01, "tapa scrollbar");
                                    // Orden Damian: pagina ARRIBA de la
                                    // celda, franja muerta de toolbar
                                    // ABAJO (header+footer), siguiente
                                    // fila despues. Sin encime.
                                    if cell_top >= 0.0 && !cell.focused_side {
                                        let want_y = geom.bar_h + cell_top + GAP / 2.0 + HEADER_HEIGHT;
                                        assert!(
                                            (y - want_y).abs() < 0.01,
                                            "n={n} cols={columns} preset={preset} \
                                             collapsed={collapsed} scroll={scroll}: \
                                             webview y={y} want_y={want_y}"
                                        );
                                        let strip = HEADER_HEIGHT
                                            + if cell.h >= CELL_FOOTER_MIN_CELL_H {
                                                CELL_FOOTER_HEIGHT
                                            } else {
                                                0.0
                                            };
                                        let cell_bottom =
                                            geom.bar_h + cell_top + cell.h - GAP / 2.0;
                                        assert!(y + h <= cell_bottom + 0.01);
                                    }
                                    assert!(y + h <= height + 0.01, "se sale por abajo");
                                    assert!(w >= 8.0 && h >= 8.0);
                                }
                                // Webviews visibles disjuntos entre sí.
                                let rects: Vec<_> = geom
                                    .cells
                                    .iter()
                                    .filter_map(|c| webview_rect(c, &geom, height))
                                    .collect();
                                for (i, a) in rects.iter().enumerate() {
                                    for b in rects.iter().skip(i + 1) {
                                        let overlap = a.0 < b.0 + b.2 - 0.01
                                            && b.0 < a.0 + a.2 - 0.01
                                            && a.1 < b.1 + b.3 - 0.01
                                            && b.1 < a.1 + a.3 - 0.01;
                                        assert!(!overlap, "webviews solapados");
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn geometry_focused_solo_zooms_resize_never_cover_header() {
        // v0.8.2 (captura container 7 gruposradiofbl, zoom 90%):
        // enfocado (grande + pila lateral), solo (1 contenedor),
        // toolkit expandido/colapsado, tamaños de ventana tipo
        // resize/fullscreen y zooms de página 50/75/90/100/125%.
        // El zoom es de página y NO debe mover el webview: la
        // geometría es idéntica con cualquier zoom y el borde
        // superior siempre queda bajo el header completo.
        for n in [1usize, 2, 7, 17, 25] {
            for focused in [false, true] {
                if focused && n == 1 {
                    continue;
                }
                for collapsed in [false, true] {
                    for (width, height) in [
                        (1512.0, 982.0),
                        (963.0, 926.0),
                        (800.0, 600.0),
                        (1920.0, 1080.0),
                        (2560.0, 1440.0),
                    ] {
                        let mut rects_by_zoom: Vec<Vec<Option<(i64, i64, i64, i64)>>> = Vec::new();
                        for zoom in [0.5, 0.75, 0.9, 1.0, 1.25] {
                            let mut win = WindowState::new("main", 1);
                            win.columns = 4;
                            win.toolkit_collapsed = collapsed;
                            win.tabs = (1..=n as u64)
                                .map(|slot| {
                                    let mut t = TabInfo::new(
                                        slot,
                                        format!("tab-{slot}"),
                                        "https://muse.ai/".into(),
                                    );
                                    t.zoom = zoom;
                                    t
                                })
                                .collect();
                            if focused {
                                win.focused_label = Some("tab-1".into());
                            }
                            let geom = compute_geometry(&win, width, height).unwrap();
                            let mut mine = Vec::new();
                            for cell in &geom.cells {
                                let r = webview_rect(cell, &geom, height);
                                if let Some((x, y, w, h)) = r {
                                    if !cell.focused_side {
                                        // Pagina arriba; toolbar en la
                                        // franja muerta de abajo.
                                        let want_y = geom.bar_h
                                            + (cell.y - geom.scroll_y).max(0.0)
                                            + GAP / 2.0 + HEADER_HEIGHT;
                                        assert!(
                                            (y - want_y).abs() < 0.01,
                                            "n={n} focused={focused} collapsed={collapsed} {width}x{height} zoom={zoom}: webview y={y} want_y={want_y}"
                                        );
                                        let strip = HEADER_HEIGHT
                                            + if cell.h >= CELL_FOOTER_MIN_CELL_H {
                                                CELL_FOOTER_HEIGHT
                                            } else {
                                                0.0
                                            };
                                        let cell_bottom = geom.bar_h
                                            + (cell.y - geom.scroll_y)
                                            + cell.h
                                            - GAP / 2.0;
                                        assert!(y + h <= cell_bottom + 0.01);
                                    }
                                    assert!(y + h <= height + 0.01);
                                    assert!(x + w <= geom.grid_width + 0.01);
                                }
                                mine.push(r.map(|(x, y, w, h)| {
                                    (
                                        (x * 100.0) as i64,
                                        (y * 100.0) as i64,
                                        (w * 100.0) as i64,
                                        (h * 100.0) as i64,
                                    )
                                }));
                            }
                            rects_by_zoom.push(mine);
                        }
                        // Mismo rect con cualquier zoom de página.
                        for other in &rects_by_zoom[1..] {
                            assert_eq!(&rects_by_zoom[0], other);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn toolbar_strip_reserve_above_page() {
        // Orden Damian 2026-12-26: pagina arriba, franja muerta
        // de toolbar 94+44 abajo, siguiente contenedor despues.
        assert_eq!(HEADER_HEIGHT, 40.0);
        assert_eq!(CELL_FOOTER_HEIGHT, 0.0);
        let mut win = WindowState::new("main", 1);
        win.tabs = vec![TabInfo::new(1, "tab-1".into(), "https://muse.ai/".into())];
        for zoom in [0.5, 0.9, 1.0] {
            win.tabs[0].zoom = zoom;
            let geom = compute_geometry(&win, 800.0, 900.0).unwrap();
            let (_, y, _, h) = webview_rect(&geom.cells[0], &geom, 900.0).unwrap();
            assert!((y - (geom.bar_h + GAP / 2.0 + HEADER_HEIGHT)).abs() < 0.01, "zoom {zoom} y={y}");
            let cell_bottom = geom.bar_h + geom.cells[0].h - GAP / 2.0;
            assert!(y + h <= cell_bottom + 0.01);
        }
    }

    #[test]
    fn v085_row_fills_height_and_stress_geometry() {
        // Capturas 2026-12-20: 16/50, 4 columnas (4 a lo ancho),
        // preset vertical: la fila visible llena el alto, el
        // webview llega hasta abajo sin hueco, en zooms 50/100.
        for zoom in [0.5, 1.0] {
            let mut win = WindowState::new("main", 1);
            win.columns = 4;
            win.preset = "custom:1080x1920".into();
            win.tabs = (1..=16u64)
                .map(|slot| {
                    let mut t =
                        TabInfo::new(slot, format!("tab-{slot}"), "https://muse.ai/".into());
                    t.zoom = zoom;
                    t
                })
                .collect();
            let geom = compute_geometry(&win, 1512.0, 982.0).unwrap();
            for cell in geom.cells.iter().take(4) {
                assert!(
                    (cell.h - geom.area_height).abs() < 0.01,
                    "cell_h={} area={}",
                    cell.h,
                    geom.area_height
                );
                let (_, y, _, h) = webview_rect(cell, &geom, 982.0).unwrap();
                // Franja muerta de toolbar (94+44) abajo: el
                // webview termina encima, sin taparla ni hueco.
                assert!(
                    (y + h - (982.0 - GAP / 2.0 - HEADER_HEIGHT - CELL_FOOTER_HEIGHT)).abs() < 0.01,
                    "bottom={}",
                    y + h
                );
            }
        }
        // Stress simulado: 50 contenedores x columnas/presets sin
        // rects inválidos ni solapes en la fila visible.
        for cols in [2u8, 4, 6] {
            let rects = cell_rects(50, None, 1502.0, 866.0, "custom:1080x1920", cols);
            assert_eq!(rects.len(), 50);
            assert!(rects
                .iter()
                .all(|r| r.2 > 0.0 && r.3 > 0.0 && r.3 <= 866.01));
        }
    }

    #[test]
    fn tabs_menu_v084_constrained_and_webview_shrinks_from_bottom() {
        // Captura 2026-12-19 container 3: 5 columnas, zoom 50%,
        // preset 1080x1920. El menú no debe salir de su header
        // (vecino a la derecha) en ninguna posición, incl. borde
        // derecho, y el webview baja sin desaparecer.
        for (hl, hr) in [
            (110.0, 500.0),   // container 3 de la captura
            (4.0, 300.0),     // borde izquierdo angosto
            (1200.0, 1502.0), // borde derecho
            (0.0, 220.0),     // muy angosto
        ] {
            let (left, width) = tabs_menu_placement(hl, hr, 1512.0);
            assert!(width <= 320.0);
            assert!(left >= 4.0, "left={left}");
            assert!(
                left + width <= hr - 3.99 || hr - hl < 168.0,
                "menú se sale del contenedor: left={left} width={width} header={hl}..{hr}"
            );
            assert!(left + width <= 1512.0 - 3.99);
        }
        // Extra reserva desde abajo (nunca empuja la pagina a la
        // franja de toolbar) y sigue visible; extra=0 regresa.
        let mut win = WindowState::new("main", 1);
        win.columns = 5;
        win.preset = "custom:1080x1920".into();
        win.tabs = (1..=16u64)
            .map(|slot| {
                let mut t = TabInfo::new(slot, format!("tab-{slot}"), "https://muse.ai/".into());
                t.zoom = 0.5;
                t
            })
            .collect();
        let geom = compute_geometry(&win, 1512.0, 982.0).unwrap();
        let cell = &geom.cells[2]; // container 3
        let normal = webview_rect(cell, &geom, 982.0).unwrap();
        let lowered = webview_rect_overlay(cell, &geom, 982.0, 340.0).unwrap();
        assert!((lowered.1 - normal.1).abs() < 0.01);
        assert!((normal.3 - lowered.3 - 340.0).abs() < 0.01);
        assert!(lowered.3 > 8.0, "webview desaparece: h={}", lowered.3);
        assert_eq!(normal.0, lowered.0);
        assert_eq!(normal.2, lowered.2);
        // Vecinos intactos: su rect no cambia con el overlay.
        let neighbor = &geom.cells[3];
        assert_eq!(
            webview_rect(neighbor, &geom, 982.0),
            webview_rect_overlay(neighbor, &geom, 982.0, 0.0)
        );
    }

    #[test]
    fn carga_progresiva_29_suspendidos_guardados() {
        // Captura Damian: 29 guardados suspendidos quedaban en
        // spinner. Ahora 6 cargan real y 23 entran a wake en orden.
        let mut tabs: Vec<TabInfo> = (1..=29)
            .map(|i| {
                let mut t = TabInfo::new(i, format!("tab-{i}"), "https://muse.ai".into());
                t.suspended = true;
                t
            })
            .collect();
        let queue = queue_progressive_wake("main", &mut tabs, 6);
        assert_eq!(tabs.iter().filter(|t| !t.suspended).count(), 6);
        assert_eq!(queue.len(), 23);
        assert_eq!(queue.first().unwrap().1, "tab-7");
        assert_eq!(queue.last().unwrap().1, "tab-29");
    }

    #[test]
    fn perf_stress_v093() {
        // Pausa adaptativa: rápido con pocas, estable con 25-50.
        assert_eq!(spawn_pause_ms(5), 250);
        assert_eq!(spawn_pause_ms(25), 900);
        assert_eq!(spawn_pause_ms(28), 900);
        assert_eq!(spawn_pause_ms(50), 1_200);
        assert_eq!(bulk_pause_ms(5), 250);
        assert_eq!(bulk_pause_ms(25), 450);
        assert_eq!(bulk_pause_ms(50), 650);
        assert_eq!(clamp_delay_ms(0.0), 500);
        assert_eq!(coalesce_key("bulk", &["a".into()]), coalesce_key("bulk", &["a".into()]));
        assert_ne!(coalesce_key("bulk", &["a".into()]), coalesce_key("bulk", &["b".into()]));
        // Stress geometría 50 bots: 1000 relayouts simulados.
        for _ in 0..1000 {
            let r = cell_rects_grid(50, None, 1800.0, 800.0, "libre", 6, 2, true);
            assert_eq!(r.len(), 50);
        }
    }
    #[test]
    fn scroll_25_bots_6x2_libre_v092() {
        // Captura Damian: 25/50, 6 columnas, 2 filas, Libre.
        let rects = cell_rects_grid(25, None, 1800.0, 800.0, "libre", 6, 2, true);
        let row_h = rects[0].3;
        assert_eq!(row_h, 400.0);
        let content = content_height_grid(25, None, 1800.0, 800.0, "libre", 6, 2);
        assert_eq!(content, 2000.0); // 5 filas
        let raw_max = content - 800.0;
        assert_eq!(snap_scroll_offset(row_h, row_h, raw_max, 800.0), 400.0);
        assert_eq!(snap_scroll_offset(99999.0, row_h, raw_max, 800.0), 1200.0);
        assert_eq!(snap_scroll_offset(0.0, row_h, raw_max, 800.0), 0.0);
        // v0.15 sin filas: visibles 3 enteras de 800/3 (celda
        // nunca <220), contenido 5 filas = 4000/3 con scroll.
        assert!((content_height(25, None, 1800.0, 800.0, "libre", 6) - 4000.0 / 3.0).abs() < 0.01);
    }
    #[test]
    fn avatar_manual_data_v092() {
        assert!(sanitize_avatar_url("data:image/png;base64,iVBORw0KGgo=").starts_with("data:image/png"));
        assert_eq!(sanitize_avatar_url("data:image/svg+xml;base64,PHN2Zz4="), "");
        assert_eq!(sanitize_avatar_url("data:text/html;base64,PGI+"), "");
    }
    #[test]
    fn toolkit_bar_height_expand_collapse() {
        // v0.6.21: pegado expandido 116 (2 filas; angosta 3 con snap) / colapsado 40, sin flotante.
        assert_eq!(control_bar_height(false), 92.0);
        assert_eq!(control_bar_height(true), 52.0);
        // Estado viejo sin toolkit_collapsed abre expandido.
        let win: WindowState =
            serde_json::from_str(r#"{"label":"main","index":1,"preset":"libre","tabs":[]}"#)
                .unwrap();
        assert!(!win.toolkit_collapsed);
    }

    #[test]
    #[test]
    fn v019_empty_overwrite_and_approval_safety() {
        assert!(empty_overwrite_blocked(0, 29, false));
        assert!(!empty_overwrite_blocked(0, 29, true));
        assert!(!empty_overwrite_blocked(29, 29, false));
        assert!(!empty_overwrite_blocked(0, 3, false));
        assert!(approval_click_safe("Approve once", "Permission request: this Muse wants to use a tool"));
        assert!(approval_click_safe("Permitir una vez", "Solicitud de permiso: quiere acceso a una herramienta"));
        assert!(!approval_click_safe("Approve always", "Permission request wants to use a tool"));
        assert!(!approval_click_safe("Approve", "Payment approval: pay with your card now please"));
        assert!(!approval_click_safe("Allow", "Sign in to continue, enter your password here"));
        assert!(!approval_click_safe("Approve", "Delete this account permanently right now"));
        assert!(!approval_click_safe("Approve", "ok"));
        assert!(!approval_click_safe("Pay now", "Permission request wants to use a tool"));
        // v0.20 tarjetas reales del screenshot de Damian.
        assert!(approval_click_safe("Use browser", "Needs review Use your signed-in browser for @ict.21m? esmy.site@gmail.com wants to start a task"));
        assert!(approval_click_safe("Review", "A task needs review Review"));
        assert!(!approval_click_safe("Use browser", "Needs review wants to start a task: pay checkout with credit card"));
        assert!(!approval_click_safe("Use browser", "Needs review signed-in browser: enter your password and 2fa verification code"));
        assert!(!approval_click_safe("Don't use", "Needs review Use your signed-in browser wants to start a task"));
    }

    #[test]
    fn preview_order_puts_matches_first_and_restores() {
        let tabs: Vec<TabInfo> = (1..=4u64)
            .map(|slot| TabInfo::new(slot, format!("tab-{slot}"), "https://muse.ai/".into()))
            .collect();
        let preview = vec!["tab-3".to_string()];
        let order: Vec<&str> = preview_order(&tabs, &preview)
            .iter()
            .map(|t| t.label.as_str())
            .collect();
        assert_eq!(order, vec!["tab-3", "tab-1", "tab-2", "tab-4"]);
        // Sin preview (búsqueda terminada) = orden original intacto.
        let order: Vec<&str> = preview_order(&tabs, &[])
            .iter()
            .map(|t| t.label.as_str())
            .collect();
        assert_eq!(order, vec!["tab-1", "tab-2", "tab-3", "tab-4"]);
        assert!(tabs.iter().all(|t| t.position == t.slot));
    }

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
    fn group_inference_and_sanitize() {
        let mut tab = TabInfo::new(1, "tab-1".into(), "https://muse.ai/".into());
        tab.account = "radiosfbl@gmail.com".into();
        assert_eq!(infer_group_id(&tab), "radios");
        tab.account = "musica.mellowd@gmail.com".into();
        assert_eq!(infer_group_id(&tab), "mellowd");
        tab.account = "prod.tonakayo@gmail.com".into();
        assert_eq!(infer_group_id(&tab), "tonakayo");
        tab.account = "remeda96@gmail.com".into();
        assert_eq!(infer_group_id(&tab), "");
        // Grupo manual desconocido se limpia y re-infiere; válido se queda.
        let mut state = AppState::default();
        tab.group_id = "no-existe".into();
        state.windows[0].tabs.push(tab);
        let clean = sanitize_state(state);
        assert_eq!(clean.windows[0].tabs[0].group_id, "");
        assert_eq!(clean.groups.len(), 4);
        // v0.6.22: renombrar/borrar grupos de fábrica se respeta;
        // sanitize no los vuelve a imponer ni re-infiere el borrado.
        let mut state = AppState::default();
        state.groups[0].name = "Mi Agencia".into();
        state.groups.retain(|g| g.id != "mellowd" && g.id != "rona");
        let mut tab = TabInfo::new(2, "tab-2".into(), "https://muse.ai/".into());
        tab.account = "musica.mellowd@gmail.com".into();
        state.windows[0].tabs.push(tab);
        let clean = sanitize_state(state);
        let names: Vec<&str> = clean.groups.iter().map(|g| g.name.as_str()).collect();
        assert_eq!(names, vec!["Mi Agencia", "Radios FBL"]);
        assert_eq!(clean.windows[0].tabs[0].group_id, "");
        // Borrar todos también persiste (lista vacía, sin resiembra).
        let mut state = AppState::default();
        state.groups.clear();
        assert!(sanitize_state(state).groups.is_empty());
    }

    #[test]
    fn startup_merge_todas_las_ventanas_abiertas_v016() {
        // Bug v0.16: A(28) + B(7 separada, última enfocada) + C(3)
        // abiertas -> reabren TODAS (merge) y la enfocada es A,
        // no la última separada B que mostraba 7.
        fn win_with(label: &str, index: u64, tabs: u64, named: bool) -> WindowState {
            let mut win = WindowState::new(label, index);
            for slot in 1..=tabs {
                let mut tab = TabInfo::new(slot, tab_label(label, slot), "https://muse.ai/".into());
                if named {
                    tab.name = format!("bot{slot}@gmail.com");
                }
                win.tabs.push(tab);
            }
            win
        }
        let mut state = AppState::default();
        state.windows.clear();
        state.windows.push(win_with("grupo-28", 28, 28, true));
        state.windows.push(win_with("grupo-7", 7, 7, true));
        state.windows.push(win_with("grupo-3", 3, 3, false));
        state.last_window_label = "grupo-7".into(); // última separada
        let labels = startup_window_labels(&state);
        assert_eq!(labels.len(), 1, "v0.18 una sola ventana al arrancar");
        assert_eq!(labels.last().map(String::as_str), Some("grupo-28"));
        assert_eq!(suggested_window_label(&state).as_deref(), Some("grupo-28"));
        // El ajuste legado ya no filtra el restore.
        state.restore_last_window_only = false;
        assert_eq!(startup_window_labels(&state).len(), 1);
        // 29 también le gana a la separada de 7.
        state.windows[0].tabs.push(TabInfo::new(29, tab_label("grupo-28", 29), "https://muse.ai/".into()));
        assert_eq!(suggested_window_label(&state).as_deref(), Some("grupo-28"));
        assert_eq!(startup_window_labels(&state).last().map(String::as_str), Some("grupo-28"));
        // Sin contenedores en ninguna: principal.
        let empty = AppState::default();
        assert_eq!(startup_window_labels(&empty), vec!["main"]);
        // Estado viejo sin was_open: default true = merge (la de
        // 28 no queda tapada por la última guardada).
        let old: AppState = serde_json::from_str(
            r#"{"windows":[{"label":"grupo-28","index":28,"preset":"libre","tabs":[]}],"next_group":29}"#,
        )
        .unwrap();
        assert!(old.windows[0].was_open);
    }

    #[test]
    fn cerrar_fuera_de_orden_no_pisa_otras_ventanas_v016() {
        fn win_with(label: &str, index: u64, tabs: u64) -> WindowState {
            let mut win = WindowState::new(label, index);
            for slot in 1..=tabs {
                let mut tab = TabInfo::new(slot, tab_label(label, slot), "https://muse.ai/".into());
                tab.name = format!("bot{slot}@gmail.com");
                win.tabs.push(tab);
            }
            win
        }
        // Todas las permutaciones de cierre B/C/A en distinto orden:
        // ninguna ventana pierde tabs; la sesión que reabre es la
        // última que quedaba (salida de la app) y recovery siempre
        // sugiere el grupo de 28 con conteo real total 38.
        let orders: [[&str; 3]; 6] = [
            ["grupo-7", "grupo-3", "grupo-28"],
            ["grupo-7", "grupo-28", "grupo-3"],
            ["grupo-3", "grupo-7", "grupo-28"],
            ["grupo-3", "grupo-28", "grupo-7"],
            ["grupo-28", "grupo-7", "grupo-3"],
            ["grupo-28", "grupo-3", "grupo-7"],
        ];
        for order in orders {
            let mut state = AppState::default();
            state.windows.clear();
            state.windows.push(win_with("grupo-28", 28, 28));
            state.windows.push(win_with("grupo-7", 7, 7));
            state.windows.push(win_with("grupo-3", 3, 3));
            state.last_window_label = "grupo-7".into();
            let mut open: Vec<String> =
                vec!["grupo-28".into(), "grupo-7".into(), "grupo-3".into()];
            for label in order {
                let others: Vec<String> = open.iter().filter(|l| l.as_str() != label).cloned().collect();
                close_window_in_state(&mut state, label, &others);
                open.retain(|l| l.as_str() != label);
                // Cerrar una jamás borra/sobrescribe las otras.
                let counts: Vec<usize> = state.windows.iter().map(|w| w.tabs.len()).collect();
                assert_eq!(counts, vec![28, 7, 3], "orden {order:?} cerrando {label}");
            }
            // Reabrir: merge de la sesión preservada (la última que
            // quedaba) con sus tabs intactos.
            let labels = startup_window_labels(&state);
            // v0.18: reabre UNA ventana, el grupo correcto 28,
            // sin importar el orden de cierre.
            assert_eq!(labels, vec!["grupo-28".to_string()], "orden {order:?}");
            let reopened = state.windows.iter().find(|w| w.label == labels[0]).unwrap();
            assert_eq!(reopened.tabs.len(), 28);
            // Recovery: grupo correcto 28 (no la última separada),
            // conteo real total y las 3 ventanas listadas intactas.
            let recovery = build_startup_recovery(&state, &labels[0], true, false);
            assert_eq!(recovery.suggested_label.as_deref(), Some("grupo-28"), "orden {order:?}");
            assert_eq!(recovery.total_tabs, 38);
            assert_eq!(recovery.windows.len(), 3);
            assert_eq!(
                recovery.windows.iter().find(|w| w.label == "grupo-28").unwrap().tabs,
                28
            );
        }
        // Caso reportado: cerrar B(7), C(3), A(28) -> reabre A con
        // sus 28 intactos, no muestra 7.
        let mut state = AppState::default();
        state.windows.clear();
        state.windows.push(win_with("grupo-28", 28, 28));
        state.windows.push(win_with("grupo-7", 7, 7));
        state.windows.push(win_with("grupo-3", 3, 3));
        assert!(close_window_in_state(&mut state, "grupo-7", &["grupo-28".into(), "grupo-3".into()]));
        assert!(close_window_in_state(&mut state, "grupo-3", &["grupo-28".into()]));
        assert!(!close_window_in_state(&mut state, "grupo-28", &[]));
        assert_eq!(startup_window_labels(&state), vec!["grupo-28"]);
        assert_eq!(state.windows[0].tabs.len(), 28);
    }

    #[test]
    fn backups_rotativos_y_recuperacion_tras_crash() {
        // Rotación: conserva los 10 más nuevos, poda los viejos.
        let names: Vec<String> = (0..13).map(|i| dated_backup_name(1_700_000_000 + i * 600)).collect();
        let prune = backups_to_prune(&names, DATED_BACKUP_KEEP);
        assert_eq!(prune.len(), 3);
        assert_eq!(prune[0], dated_backup_name(1_700_000_000));
        assert!(backups_to_prune(&names[..5], DATED_BACKUP_KEEP).is_empty());
        // Throttle: primer backup sí, antes de 10 min no, después sí.
        assert!(should_dated_backup(0, 1_700_000_000));
        assert!(!should_dated_backup(1_700_000_000, 1_700_000_300));
        assert!(should_dated_backup(1_700_000_000, 1_700_000_600));
        // Incidente 2026-12-23: última ventana = Soporte (26 sin
        // nombre), bots nombrados en otra (25) -> aviso + sugerida.
        let mut state = AppState::default();
        let mut soporte = WindowState::new("grupo-13", 13);
        soporte.title = "Soporte Tona".into();
        for slot in 1..=26u64 {
            soporte.tabs.push(TabInfo::new(
                slot,
                tab_label("grupo-13", slot),
                "https://muse.ai/".into(),
            ));
        }
        let mut bots = WindowState::new("grupo-10", 10);
        bots.title = "My muse".into();
        for slot in 1..=25u64 {
            let mut tab = TabInfo::new(slot, tab_label("grupo-10", slot), "https://muse.ai/".into());
            tab.name = format!("bot{slot}@gmail.com");
            bots.tabs.push(tab);
        }
        state.windows.push(soporte);
        state.windows.push(bots);
        let recovery = build_startup_recovery(&state, "grupo-13", true, false);
        assert!(recovery.unclean_exit);
        assert!(recovery.warning.is_some());
        assert_eq!(recovery.suggested_label.as_deref(), Some("grupo-10"));
        let soporte_info = recovery.windows.iter().find(|w| w.label == "grupo-13").unwrap();
        assert_eq!((soporte_info.tabs, soporte_info.named), (26, 0));
        // Restaurando la ventana de bots: sin aviso y la sugerida
        // es ella misma (grupo correcto, bug v0.16).
        let ok = build_startup_recovery(&state, "grupo-10", true, false);
        assert!(ok.warning.is_none());
        assert_eq!(ok.suggested_label.as_deref(), Some("grupo-10"));
        assert_eq!(ok.total_tabs, 51);
    }

    #[test]
    fn recovery_gate_antes_de_spawn_29() {
        // Crash con ventana de 29: compuerta cerrada, nada spawnea
        // hasta elegir. Arranque limpio sin aviso: sin compuerta.
        let mut state = AppState::default();
        let mut win = WindowState::new("grupo-29", 29);
        for slot in 1..=29u64 {
            win.tabs.push(TabInfo::new(
                slot,
                tab_label("grupo-29", slot),
                "https://muse.ai/".into(),
            ));
        }
        state.windows.push(win);
        let crash = build_startup_recovery(&state, "grupo-29", true, false);
        assert_eq!(crash.windows[0].tabs, 29);
        assert!(recovery_gate_needed(&crash));
        let limpio = build_startup_recovery(&state, "grupo-29", false, false);
        assert!(!recovery_gate_needed(&limpio));
        // Quedarse/elegir la misma restaura retenida; otra no la carga.
        assert!(recovery_choice_spawns_held(None, "grupo-29"));
        assert!(recovery_choice_spawns_held(Some("grupo-29"), "grupo-29"));
        assert!(!recovery_choice_spawns_held(Some("grupo-10"), "grupo-29"));
    }

    #[test]
    fn notas_sanitize() {
        // Notas: sanitize acota y deduplica; viajan en el contenedor.
        let mut tab = TabInfo::new(1, "tab-1".into(), "https://muse.ai/".into());
        tab.notes = vec![
            NoteEntry {
                id: 1,
                text: " primera ".into(),
                created_at: 100,
            },
            NoteEntry {
                id: 1,
                text: "dup".into(),
                created_at: 101,
            },
            NoteEntry {
                id: 2,
                text: "  ".into(),
                created_at: 102,
            },
        ];
        let mut state = AppState::default();
        state.windows[0].tabs.push(tab);
        let clean = sanitize_state(state);
        assert_eq!(clean.windows[0].tabs[0].notes.len(), 1);
        assert_eq!(clean.windows[0].tabs[0].notes[0].text, "primera");
        assert_eq!(clean.windows[0].tabs[0].notes[0].created_at, 100);
    }

    #[test]
    fn normalize_url_accepts_and_rejects() {
        assert_eq!(
            normalize_url("ejemplo.com").unwrap().as_str(),
            "https://ejemplo.com/"
        );
        assert!(normalize_url("  ").is_err());
        assert!(normalize_url("javascript:alert(1)").is_err());
    }

    #[test]
    fn grid_and_presets() {
        assert_eq!(grid_dims(50), (8, 7));
        assert!(content_height(20, None, 1000.0, 800.0, "9:16", 0) > 800.0);
        let rects = cell_rects(4, Some(1), 1000.0, 800.0, "libre", 0);
        assert_eq!(rects[1], (0.0, 0.0, 680.0, 800.0)); // v0.23 1000-320 panel
        assert_eq!(rects[0].2, 0.0); // sin columna de en medio
        // Columnas 2-6 (v0.7.9): ancho exacto área/columnas y
        // exactamente ese número a lo ancho (el 5.º baja de fila
        // con 4 columnas); alto según preset 1080x1920.
        for columns in 2..=6u8 {
            let r = cell_rects(48, None, 1064.0, 1800.0, "9:16", columns);
            assert!((r[0].2 - 1064.0 / columns as f64).abs() < 0.001);
            // v0.8.5 alto estirado: divide el área exacta sin hueco.
            assert!((1800.0 / r[0].3 - (1800.0 / r[0].3).round()).abs() < 0.001);
            let c = columns as usize;
            assert_eq!(r[c - 1].1, 0.0);
            assert!(r[c].1 > 0.0);
        }
        // Migración: el visible_rows guardado (v0.7.5) entra como
        // columnas, sin perder la elección de Damian.
        let win: WindowState =
            serde_json::from_str(r#"{"label":"main","index":1,"preset":"9:16","visible_rows":4}"#)
                .unwrap();
        assert_eq!(win.columns, 4);
    }

    #[test]
    fn inner_tabs_labels_active_and_sanitize() {
        let mut tab = TabInfo::new(1, "tab-1".into(), "https://muse.ai/".into());
        tab.inner_tabs = vec![
            InnerTabInfo {
                id: 2,
                url: "https://example.com/".into(),
            },
            InnerTabInfo {
                id: 2,
                url: "https://dup.example/".into(),
            },
            InnerTabInfo {
                id: 3,
                url: "javascript:alert(1)".into(),
            },
        ];
        tab.inner_active = 2;
        tab.inner_next = 1;
        assert_eq!(tab.active_label(), "tab-1-i2");
        assert_eq!(tab.all_inners().len(), 4);
        let mut state = AppState::default();
        state.windows[0].tabs.push(tab);
        let clean = sanitize_state(state);
        let tab = &clean.windows[0].tabs[0];
        assert_eq!(tab.inner_tabs.len(), 1);
        assert_eq!(tab.inner_active, 2);
        assert_eq!(tab.inner_next, 3);
        assert_eq!(tab.active_label(), "tab-1-i2");
    }

    #[test]
    fn history_dedupes_and_closed_tabs_restore_snapshot() {
        // v0.7.7: misma URL no duplica, sube al frente y suma visita;
        // credenciales en URL nunca quedan en el historial.
        let mut state = AppState::default();
        state.record_history("https://muse.ai/", "esmy", "Navegación", "main");
        state.record_history("https://example.com/a", "", "Link abierto", "main");
        state.record_history("https://user:pass@muse.ai/", "remeda", "Navegación", "main");
        assert_eq!(state.history.len(), 2);
        assert_eq!(state.history[0].url, "https://muse.ai/");
        assert_eq!(state.history[0].visits, 2);
        assert_eq!(state.history[0].title, "remeda");
        state.record_history("javascript:alert(1)", "", "", "main");
        assert_eq!(state.history.len(), 2);
        // Cerrada: snapshot completo con internas, id único.
        let mut tab = TabInfo::new(3, "tab-3".into(), "https://muse.ai/".into());
        tab.name = "remeda96@gmail.com".into();
        tab.inner_tabs.push(InnerTabInfo {
            id: 1,
            url: "https://example.com/".into(),
        });
        state.record_closed("main", 1, "", "", tab);
        assert_eq!(state.closed_tabs.len(), 1);
        assert_eq!(state.closed_tabs[0].tab.inner_tabs.len(), 1);
        assert!(state.closed_tabs[0].id > state.history[0].id);
        // Roundtrip + estado viejo sin campos nuevos carga igual.
        let json = serde_json::to_string(&state).unwrap();
        let back: AppState = serde_json::from_str(&json).unwrap();
        assert_eq!(back.history.len(), 2);
        assert_eq!(back.closed_tabs.len(), 1);
        let old: AppState = serde_json::from_str(r#"{"windows":[],"next_group":2}"#).unwrap();
        assert!(old.history.is_empty() && old.closed_tabs.is_empty());
        let clean = sanitize_state(old);
        assert_eq!(clean.windows.len(), 1);
    }

    #[test]
    fn state_roundtrip() {
        let mut state = AppState::default();
        state.windows[0]
            .tabs
            .push(TabInfo::new(1, "tab-1".into(), "https://muse.ai/".into()));
        let json = serde_json::to_string(&state).unwrap();
        let back: AppState = serde_json::from_str(&json).unwrap();
        assert_eq!(back.windows[0].tabs.len(), 1);
        assert_eq!(back.next_group, 2);
        let ids: Vec<&str> = back.groups.iter().map(|g| g.id.as_str()).collect();
        assert_eq!(ids, vec!["tonakayo", "rona", "radios", "mellowd"]);
    }

    #[test]
    #[test]
    #[test]
    fn relayout_atomic_signature_v088() {
        assert!(relayout_atomic_needed("test-088", "6|2|libre"));
        assert!(!relayout_atomic_needed("test-088", "6|2|libre"));
        assert!(relayout_atomic_needed("test-088", "4|2|libre"));
        assert!(!relayout_atomic_needed("test-088", "4|2|libre"));
    }
    #[test]
    fn scroll_snap_stress_v087() {
        // Ráfaga simulada rueda/trackpad: offsets crecientes,
        // negativos, NaN e infinito nunca salen de [0, max] ni
        // quedan a media fila.
        for row_h in [100.0, 433.0, 866.0] {
            let mut prev = 0.0;
            for i in -50..500 {
                let v = snap_scroll_offset(i as f64 * 37.0, row_h, row_h * 9.3, 900.0);
                assert!(v >= 0.0 && v <= row_h * 10.0);
                assert!(((v / row_h) - (v / row_h).round()).abs() < 0.001);
                if i >= 0 { assert!(v >= prev); prev = v; }
            }
        }
        assert_eq!(snap_scroll_offset(f64::NAN, 100.0, 900.0, 900.0), 0.0);
        assert_eq!(snap_scroll_offset(f64::INFINITY, 100.0, 900.0, 900.0), 0.0);
        assert_eq!(snap_scroll_offset(-500.0, 100.0, 900.0, 900.0), 0.0);
    }

    #[test]
    fn splash_solo_tandas_grandes_v0910() {
        assert!(!boot_splash_wanted("main", 1));
        assert!(!boot_splash_wanted("main", 5));
        assert!(boot_splash_wanted("main", 6));
        assert!(boot_splash_wanted("grupo-2", 25));
        assert!(!boot_splash_wanted("solo-3", 25));
        assert!(!boot_splash_wanted("panel-tools", 25));
        // Pausas conservadoras 2026-12-26 (crash solo abriendo 28):
        // pausa real larga tras carga, failsafe del splash acorde.
        assert_eq!(spawn_pause_ms(28), 3_000);
        assert_eq!(spawn_pause_ms(6), 2_000);
        assert!(boot_failsafe_secs(28) > 28 * 13);
        assert!(boot_failsafe_secs(6) >= 180);
    }

    #[test]
    fn grid_libre_columnas_filas_y_preset() {
        // 16 bots, 6x2 libre: celda = ancho/6, alto área/2 exacto.
        let r = cell_rects_grid(16, None, 1800.0, 900.0, "libre", 6, 2, true);
        assert_eq!(r.len(), 16);
        assert!((r[0].2 - 300.0).abs() < 0.01 && (r[0].3 - 450.0).abs() < 0.01);
        assert!((r[6].1 - 450.0).abs() < 0.01);
        // Número libre fuera de preset: 7 columnas, 3 filas.
        let r = cell_rects_grid(21, None, 1400.0, 900.0, "libre", 7, 3, true);
        assert!((r[0].2 - 200.0).abs() < 0.01 && (r[0].3 - 300.0).abs() < 0.01);
        // Grid explícito 3x2 con 6 bots en tableta M4 (Damian
        // 2026-12-26): 3 columnas x 2 filas EXACTAS aunque el
        // ancho útil sea ≤1180 (tope tableta) o ≤1366 con celda
        // <320; 6 visibles, sin scroll ni corte. Anchos útiles =
        // ventana - scrollbar 24; altos de área = ventana - 92.
        for (w, h) in [
            (1156.0, 742.0),  // ventana 1180x834 (M4 11" recortada)
            (1186.0, 742.0),  // ventana 1210x834 (M4 11" completa)
            (1352.0, 940.0),  // ventana 1376x1032 (M4 13")
            (810.0, 1118.0),  // ventana 834x1210 (M4 11" vertical)
            (1000.0, 700.0),  // ventana partida / Stage Manager
        ] {
            let r = cell_rects_grid(6, None, w, h, "libre", 3, 2, true);
            assert_eq!(r.len(), 6);
            assert!((r[0].2 - w / 3.0).abs() < 0.01, "ancho celda {w}x{h}: {r:?}");
            assert!((r[0].3 - h / 2.0).abs() < 0.01, "alto celda {w}x{h}: {r:?}");
            // Posiciones 3x2 exactas: fila 1 y 0, fila 2 y h/2.
            for (i, rect) in r.iter().enumerate() {
                assert!((rect.0 - (i % 3) as f64 * w / 3.0).abs() < 0.01);
                assert!((rect.1 - (i / 3) as f64 * h / 2.0).abs() < 0.01);
                assert!(rect.0 + rect.2 <= w + 0.01 && rect.1 + rect.3 <= h + 0.01);
            }
            // Contenido = área exacta: scroll máximo 0.
            let bottom = r.iter().map(|x| x.1 + x.3).fold(0.0, f64::max);
            assert!((bottom - h).abs() < 0.01);
        }
        // Sin filas (Columnas guardadas de escritorio) el tope
        // tableta sigue protegiendo: 1180 útil = 2 columnas.
        let r = cell_rects_grid(6, None, 1180.0, 742.0, "libre", 5, 0, true);
        assert!(r[0].2 > 500.0, "tope tableta sin filas: {r:?}");
        // Sanitize: columnas+filas fuerzan Libre; >20 vuelve Auto.
        let mut st = AppState::default();
        st.windows[0].preset = "9:16".into();
        st.windows[0].columns = 6;
        st.windows[0].rows = 2;
        let clean = sanitize_state(st);
        assert_eq!(clean.windows[0].preset, "libre");
        let mut st = AppState::default();
        st.windows[0].columns = 99;
        st.windows[0].rows = 99;
        let clean = sanitize_state(st);
        assert_eq!((clean.windows[0].columns, clean.windows[0].rows), (0, 0));
    }

    #[test]
    fn footer_por_contenedor_y_tableta() {
        // Sin dock global: el área usa todo el alto bajo la toolbar.
        let mut win = WindowState::new("main", 1);
        win.tabs = (1..=6u64)
            .map(|slot| TabInfo::new(slot, format!("tab-{slot}"), "https://muse.ai/".into()))
            .collect();
        let geom = compute_geometry(&win, 1180.0, 820.0).unwrap();
        assert!((geom.area_height - (820.0 - geom.bar_h)).abs() < 0.01);
        // Tableta horizontal 1180: 2 columnas aunque Columnas=5.
        win.columns = 5;
        let geom = compute_geometry(&win, 1180.0, 820.0).unwrap();
        assert!(geom.cells.iter().all(|c| c.w > 500.0), "celdas tableta angostas");
        // Tableta vertical 834x1194: 1 columna aunque Columnas=5.
        let geom = compute_geometry(&win, 834.0, 1194.0).unwrap();
        assert!(geom.cells.iter().all(|c| c.w > 700.0));
        // 768 vertical: 1 columna; 1024 horizontal: 2.
        let g768 = compute_geometry(&win, 768.0, 1024.0).unwrap();
        assert!(g768.cells.iter().all(|c| c.w > 700.0));
        let g1024 = compute_geometry(&win, 1024.0, 768.0).unwrap();
        assert!(g1024.cells.iter().all(|c| c.w > 450.0 && c.w < 550.0));
        // Footer: webview no invade la franja inferior de su celda.
        win.columns = 0;
        let geom = compute_geometry(&win, 1512.0, 982.0).unwrap();
        for cell in &geom.cells {
            if let Some((_, y, _, h)) = webview_rect(cell, &geom, 982.0) {
                let cell_bottom = geom.bar_h + cell.y - geom.scroll_y + cell.h;
                if cell.h >= CELL_FOOTER_MIN_CELL_H {
                    assert!(y + h <= cell_bottom + 0.01);
                }
            }
        }
    }

    #[test]
    #[test]
    fn clip_to_cell_encierra_webview_en_su_celda() {
        let geom = GridGeometry { grid_x: 264.0, sidebar_w: 264.0, grid_width: 1200.0, area_height: 900.0, bar_h: 48.0, scroll_y: 0.0, max_scroll: 0.0, cells: vec![] };
        let cell = CellGeometry { label: "t".into(), x: 400.0, y: 0.0, w: 400.0, h: 450.0, header_h: HEADER_HEIGHT, focused_side: false };
        // Rect que se sale por todos lados queda dentro de la celda.
        let c = clip_to_cell((0.0, 0.0, 5000.0, 5000.0), &cell, &geom, 1512.0, 982.0).unwrap();
        assert!(c.0 >= 264.0 + 400.0 + 3.0 && c.1 >= 48.0 + 3.0);
        assert!(c.0 + c.2 <= 264.0 + 800.0 - 3.0 + 0.001);
        assert!(c.1 + c.3 <= 48.0 + 450.0 - 3.0 - HEADER_HEIGHT + 0.001);
        // Rect totalmente fuera (sobre la sidebar) se oculta.
        assert_eq!(clip_to_cell((0.0, 100.0, 200.0, 200.0), &cell, &geom, 1512.0, 982.0), None);
    }
    #[test]
    fn html_overlay_no_queda_tapado_por_webview() {
        // Help card/tooltip sobre un contenedor: el webview se
        // recorta al segmento libre más grande, nunca lo tapa.
        let rect = (100.0, 200.0, 400.0, 500.0);
        // Sin overlay o sin intersección: intacto.
        assert_eq!(avoid_overlay(rect, None), Some(rect));
        assert_eq!(avoid_overlay(rect, Some((600.0, 200.0, 200.0, 80.0))), Some(rect));
        // Tooltip arriba del contenedor: webview baja debajo de él.
        let clipped = avoid_overlay(rect, Some((150.0, 190.0, 300.0, 90.0))).unwrap();
        assert!(clipped.1 >= 280.0 - 0.01, "clipped={clipped:?}");
        // Tooltip al centro: queda un segmento que no intersecta.
        let clipped = avoid_overlay(rect, Some((200.0, 400.0, 200.0, 80.0))).unwrap();
        let (x, y, w, h) = clipped;
        assert!(x + w <= 200.01 || x >= 399.99 || y + h <= 400.01 || y >= 479.99);
        // Overlay que cubre todo: se oculta mientras está abierto.
        assert_eq!(avoid_overlay(rect, Some((0.0, 0.0, 1000.0, 1000.0))), None);
    }
}
