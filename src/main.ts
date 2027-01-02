import { invoke } from '@tauri-apps/api/core';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { listen } from '@tauri-apps/api/event';
import { getVersion } from '@tauri-apps/api/app';
import { SPLASH_LOGO } from './splash-logo';
import { SPLASH_VIDEO } from './splash-video';

const OWN_LABEL = getCurrentWindow().label;
/** Paneles en ventana aparte (v0.6.15): ?panel=tools|groups|list&
 * source=<ventana de bots>. El panel opera sobre la ventana origen
 * sin tapar su cuadrícula ni esconder bots. */
const PANEL_PARAMS = new URLSearchParams(window.location.search);
const PANEL_KIND = PANEL_PARAMS.get('panel') ?? '';
const IS_PANEL = ['tools', 'groups', 'list', 'tabs'].includes(PANEL_KIND);
const PANEL_TAB = PANEL_PARAMS.get('tab') ?? '';
const WINDOW_LABEL = IS_PANEL
  ? (PANEL_PARAMS.get('source') || 'main')
  : OWN_LABEL;
if (IS_PANEL) document.body.classList.add('panel-window', `panel-${PANEL_KIND}`);

/** Idioma EN/ES + tooltips notorios + colores Tonakayo. */
type HubLang = 'es' | 'en';
let hubLang: HubLang = (() => { try { return localStorage.getItem('musehub-lang') === 'en' ? 'en' : 'es'; } catch { return 'es'; } })();
const t = (es: string, en: string): string => hubLang === 'en' ? en : es;
const I18N: [string, string, string, ('text'|'title'|'placeholder'|'aria')?][] = [
  ['.subtitle','Cada pestaña, sus propias cookies.','Every tab, its own cookies.'],
  ['#toggle-toolkit','▲ Colapsar','▲ Collapse'],
  ['.tool-row-1 .cat-label','Ventana','Window'],['.tool-row-2 .cat-label:first-child','Mensaje','Message'],
  ['#open-n','＋ Abrir 1','＋ Open 1'],['.preset-word','Tamaño','Size'],
  ['#preset option[value="libre"]','Libre','Free'],['#preset option[value="1:1"]','Cuadrado','Square'],['#preset option[value="custom"]','Custom…','Custom…'],
  ['.columns-label .preset-word','Columnas','Columns'],['[data-tool="rows"] .preset-word','Filas','Rows'],
  ['#custom-apply','Aplicar','Apply'],['#zoom-all-out','− Zoom','− Zoom'],['#zoom-all-in','＋ Zoom','＋ Zoom'],
  ['#scroll-up','▲ Subir','▲ Up'],['#scroll-down','▼ Bajar','▼ Down'],['#open-group','Nuevo grupo','New group'],
  ['#return-solo','↩ Regresar a origen','↩ Return to source'],['#quick-restart','↻ Reiniciar','↻ Restart all'],
  ['#quick-reload','Recargar','Reload'],['#quick-cards','⊞ Tarjetas','⊞ Cards'],['#quick-list','Lista','List'],
  ['#quick-tools','Herramientas','Tools'],['#quick-live','🔴 Live','🔴 Live'],['#quick-groups','👥 Grupos','👥 Groups'],
  ['#quick-all-tabs','↩ Todas','↩ All'],['.status-word','Pestañas: ','Tabs: '],['#close-all','Cerrar','Close'],
  ['#broadcast-text','Mensaje para todas las Muse…','Message for all Muses…','placeholder'],
  ['#broadcast-all','Enviar','Send'],['#broadcast-pause','⏸ Pausar','⏸ Pause'],
  ['#broadcast-cancel','Cancelar envío','Cancel send'],['#back-all-tabs','↩ Todas','↩ All'],
  ['#restore-grid','⊞ Restaurar cuadrícula','⊞ Restore grid'],
  ['#search-tab','Buscar bot, cuenta…','Search bot, account…','placeholder'],
  ['#open-groups','Grupos','Groups'],['#toggle-cards','⊞ Tarjetas','⊞ Cards'],['#back-normal','↩ Normal','↩ Normal'],
  ['#toggle-list','Lista','List'],['#open-tools','Herramientas','Tools'],['#refresh-usage','% Uso','% Usage'],
  ['#open-more','⋯ Más','⋯ More'],['#cards-title','Tarjetas','Cards'],['#cards-usage','% Uso','% Usage'],['#cards-groups','👥 Grupos','👥 Groups'],
  ['#list-search','Nombre, cuenta, grupo, URL…','Name, account, group, URL…','placeholder'],
  ['#list-refresh-identities','Actualizar nombres/pfp','Refresh names/avatars'],['#list-top','↑ Inicio','↑ Top'],
  ['#list-bottom','↓ Final','↓ Bottom'],['#list-close','Cerrar lista','Close list'],
  ['#list-empty','Sin bots que coincidan con la búsqueda/filtro.','No bots match the search/filter.'],
  ['.boot-title','Abriendo contenedores…','Opening containers…'],
  ['.boot-hint','Abriendo en oleadas de 4 en paralelo para cargar rápido sin crashear.','Opening in parallel waves of 4 to load fast without crashing.'],
  ['#groups-dialog h2','Grupos de bots','Bot groups'],['#new-group-create','Crear grupo','Create group'],['#groups-close','Cerrar','Close'],
  ['#tools-dialog h2','Herramientas','Tools'],['#tools-close','Cerrar','Close'],
  ['#toggle-cards','Ver Tarjetas en esta misma ventana, opciones arriba','View Cards in this same window, options on top','title'],
  ['#toggle-list','Ver Lista en esta misma ventana, opciones arriba (Cmd/Ctrl+L)','View List in this same window, options on top (Cmd/Ctrl+L)','title'],
  ['#open-groups','Grupos y colores rápidos Tonakayo','Groups and Tonakayo quick colors','title'],
  ['#refresh-usage','Actualizar % de uso semanal de todos los bots','Refresh weekly usage % for every bot','title'],
  ['#language-toggle','Cambiar a English','Switch to Spanish','title'],
  ['#sidebar-title','Cuentas','Accounts'],['#sidebar-refresh','↻ Estado','↻ Status'],
  ['#sidebar-rooms-title','Rooms','Rooms'],['#sidebar-accounts-title','Cuentas','Accounts'],
  ['#sidebar-open-settings','⚙ Ajustes','⚙ Settings'],['#sidebar-open-tools','Herramientas','Tools'],
  ['#approval-accept-all','Aceptar todas seguras','Accept all safe'],['#approval-refresh','↻ Revisar','↻ Review'],
  ['#approval-loop-label','Auto en bucle (solo tarjetas seguras)','Auto loop (safe cards only)'],
  ['#approval-note','Pago, contraseña, 2FA, compra, borrado o login sensible: nunca automático, queda manual en su chat.','Payment, password, 2FA, purchase, deletion or sensitive login: never automatic, stays manual in its chat.'],
  ['#settings-title','Ajustes','Settings'],['#settings-subtitle','Cuentas, apariencia y envío','Accounts, appearance and sending'],
  ['#settings-nav-accounts','Cuentas','Accounts'],['#settings-nav-appearance','Apariencia','Appearance'],
  ['#settings-nav-broadcast','Envío a todas','Send to all'],['#settings-nav-about','Acerca','About'],
  ['#settings-accounts-title','Cuentas','Accounts'],['#settings-appearance-title','Apariencia','Appearance'],
  ['#settings-broadcast-title','Envío a todas','Send to all'],['#settings-about-title','Acerca','About'],
  ['#settings-open-sidebar','☰ Ver cuentas y rooms','☰ View accounts and rooms'],
  ['#settings-open-list','Lista completa','Full list'],['#settings-open-groups','👥 Grupos','👥 Groups'],
  ['#settings-accounts-note','Cada contenedor guarda su propia sesión. Aprobar en un chat se hace en ese contenedor: aquí solo se marca qué cuenta espera aprobación, sin allow-all y nunca en pagos o logins.','Each container keeps its own session. Approving in a chat happens in that container: here we only mark which account waits for approval, no allow-all and never for payments or logins.'],
  ['#theme-light','☀ Claro sand','☀ Light sand'],['#theme-dark','● Oscuro','● Dark'],
  ['#settings-appearance-note','Claro sand con morado #A259FF es el look por defecto para topbar, sidebar, toolbar y ajustes; los chats conservan su propio tema. Se guarda en esta Mac.','Light sand with purple #A259FF is the default look for topbar, sidebar, toolbar and settings; chats keep their own theme. Saved on this Mac.'],
  ['#settings-language','Idioma ES / EN','Language ES / EN'],
  ['#settings-broadcast-focus','Escribir mensaje a todas','Write message to all'],
  ['#settings-broadcast-pause','⏸ Pausar / reanudar','⏸ Pause / resume'],
  ['#settings-broadcast-cancel','Cancelar envío','Cancel send'],
  ['#settings-broadcast-note','El envío gota a gota, la lista por contenedor y el checkpoint reanudable siguen en la barra y en Herramientas, sin cambios.','Drip sending, the per-container list and the resumable checkpoint stay in the bar and Tools, unchanged.'],
];
function applyLanguage(rerender = false): void {
  document.documentElement.lang = hubLang;
  for (const [sel, es, en, attr] of I18N) {
    document.querySelectorAll<HTMLElement>(sel).forEach((el) => {
      const value = hubLang === 'en' ? en : es;
      if (attr === 'title') { el.dataset.tip = value; el.removeAttribute('title'); el.setAttribute('aria-label', value); }
      else if (attr === 'placeholder') (el as HTMLInputElement).placeholder = value;
      else if (attr === 'aria') el.setAttribute('aria-label', value);
      else el.textContent = value;
    });
  }
  document.querySelectorAll<HTMLElement>('[data-view-switch]').forEach((el) => {
    const kind = el.dataset.viewSwitch;
    el.textContent = kind === 'cards' ? t('⊞ Tarjetas','⊞ Cards') : kind === 'list' ? t('Lista','List') : t('↩ Normal','↩ Normal');
    el.dataset.tip = kind === 'cards' ? t('Tarjetas en esta misma ventana','Cards in this same window')
      : kind === 'list' ? t('Lista en esta misma ventana','List in this same window')
      : t('Volver a contenedores normales','Back to normal containers');
  });
  const apTitle = document.getElementById('approval-title');
  if (apTitle?.firstChild) apTitle.firstChild.textContent = t('✋ Aprobaciones ', '✋ Approvals ');
  const langBtn = document.getElementById('language-toggle');
  if (langBtn) langBtn.textContent = hubLang === 'en' ? 'ES' : 'EN';
  document.querySelectorAll<HTMLElement>('.cell-footer-lang').forEach((b) => {
    b.textContent = hubLang === 'en' ? 'ES' : 'EN';
  });
  try { localStorage.setItem('musehub-lang', hubLang); } catch { /* ok */ }
  if (rerender) {
    renderCards();
    if (listMode) renderListPanel();
    renderGroupsPanel();
    positionHeaders();
  }
}
function toggleLanguage(): void { hubLang = hubLang === 'en' ? 'es' : 'en'; applyLanguage(true); }

/** Tooltip propio estable (hover toolbar, 2026-12-26).
 *  Causa del parpadeo: pointerover/pointerout sin filtrar hijos
 *  escondían el tooltip en CADA cruce de elemento y mandaban
 *  set_html_overlay(null); 110ms después volvía a mostrar y Rust
 *  recortaba el webview nativo otra vez. Cruzar la toolbar del
 *  contenedor = clip/restaura en ráfaga, el chat salta y el
 *  tooltip grande caía encimado sobre el primer mensaje (header)
 *  o sobre el input (footer).
 *  Fix: máquina de estados con delay de intención (450ms: pasar
 *  el mouse no dispara nada), gracia al salir (180ms), mismo
 *  objetivo e hijos ignorados, y tooltip DENTRO de la franja
 *  reservada abajo (toolbar 94px + footer 44px / control-bar): nunca
 *  sobre el webview, así no hace falta recortarlo y no tapa
 *  mensaje ni input. Solo fuera de franja (paneles/diálogos,
 *  webviews ya ocultos) va debajo/encima como antes, con clip
 *  una sola vez por muestra. Igual en todos los contenedores. */
const TIP_SHOW_DELAY_MS = 450;
const TIP_HIDE_GRACE_MS = 180;
function initTooltips(): void {
  const tip = document.createElement('div'); tip.id = 'hub-tooltip'; tip.setAttribute('role','tooltip'); tip.hidden = true;
  document.body.appendChild(tip);
  let showTimer = 0;
  let hideTimer = 0;
  let current: HTMLElement | null = null; // objetivo visible o en espera
  let overlaySent = false;
  const sendOverlay = (rect: [number, number, number, number] | null) => {
    if (IS_PANEL) return;
    if (!rect && !overlaySent) return;
    overlaySent = !!rect;
    void invoke('set_html_overlay', { windowLabel: WINDOW_LABEL, rect }).catch(() => undefined);
  };
  const hideNow = () => {
    window.clearTimeout(showTimer); window.clearTimeout(hideTimer);
    current = null; tip.hidden = true; sendOverlay(null); syncDrawerOverlay();
  };
  const scheduleHide = () => {
    window.clearTimeout(showTimer);
    window.clearTimeout(hideTimer);
    hideTimer = window.setTimeout(hideNow, TIP_HIDE_GRACE_MS);
  };
  const show = (el: HTMLElement) => {
    if (current !== el) return; // el mouse ya se fue a otro lado
    const text = el.dataset.tip || el.getAttribute('title') || '';
    if (!text) { hideNow(); return; }
    if (el.hasAttribute('title')) { el.dataset.tip = text; el.removeAttribute('title'); }
    // Franja reservada del contenedor: el tooltip vive ahí dentro.
    const band = el.closest<HTMLElement>('.tab-header,.control-bar,.hub-sidebar,.hub-drawer,.link-dialog,.list-panel,.tabs-menu,.cards-overlay'); // v0.18 tooltip dentro de su panel/celda, nunca flotando sobre el chat
    tip.classList.toggle('in-band', !!band);
    tip.style.maxHeight = band ? `${Math.max(24, band.getBoundingClientRect().height - 4)}px` : '';
    tip.style.maxWidth = band ? `${Math.max(80, band.getBoundingClientRect().width - 4)}px` : '';
    tip.textContent = text; tip.hidden = false;
    const r = el.getBoundingClientRect(); const tr = tip.getBoundingClientRect();
    // En franja, tambien horizontal DENTRO de la franja de SU
    // contenedor: nunca sobre el chat vecino (overlay prohibido).
    const bandRect = band?.getBoundingClientRect();
    const minLeft = bandRect ? bandRect.left + 2 : 8;
    const maxLeft = bandRect ? bandRect.right - tr.width - 2 : window.innerWidth - tr.width - 8;
    const left = Math.max(minLeft, Math.min(Math.max(minLeft, maxLeft), r.left + r.width / 2 - tr.width / 2));
    let top: number;
    if (band) {
      const b = band.getBoundingClientRect();
      top = Math.max(b.top + 2, Math.min(b.bottom - tr.height - 2, b.top + (b.height - tr.height) / 2));
    } else {
      top = r.bottom + tr.height + 14 < window.innerHeight ? r.bottom + 9 : Math.max(8, r.top - tr.height - 9);
    }
    tip.style.left = `${left}px`;
    tip.style.top = `${top}px`;
    // En franja no intersecta ningún webview: sin clip, sin flicker.
    sendOverlay(band ? null : [left, top, tr.width, tr.height]);
    if (band) syncDrawerOverlay(); // el drawer abierto conserva su recorte
  };
  const arm = (el: HTMLElement, delay: number) => {
    // Title nativo fuera YA: el tooltip del sistema no debe salir
    // encima del chat mientras corre el delay de intencion.
    if (el.hasAttribute('title')) { el.dataset.tip = el.getAttribute('title') || ''; el.removeAttribute('title'); }
    if (current === el) { window.clearTimeout(hideTimer); return; }
    current = el;
    window.clearTimeout(showTimer); window.clearTimeout(hideTimer);
    if (!tip.hidden) tip.hidden = true; // cambio de objetivo: uno solo, sin overlay intermedio
    showTimer = window.setTimeout(() => show(el), delay);
  };
  document.addEventListener('pointerover', (e) => {
    const el = (e.target as HTMLElement).closest<HTMLElement>('[title],[data-tip]');
    if (!el) return; // cruzar hijos/zonas sin tip no esconde nada
    arm(el, TIP_SHOW_DELAY_MS);
  });
  document.addEventListener('pointerout', (e) => {
    const el = (e.target as HTMLElement).closest<HTMLElement>('[title],[data-tip]');
    if (!el || el !== current) return;
    const to = e.relatedTarget as Node | null;
    if (to && el.contains(to)) return; // sigue dentro del mismo botón
    scheduleHide();
  });
  document.addEventListener('focusin', (e) => {
    const el = (e.target as HTMLElement).closest<HTMLElement>('[title],[data-tip]');
    if (el) arm(el, 150);
  });
  document.addEventListener('focusout', (e) => {
    const el = (e.target as HTMLElement).closest<HTMLElement>('[title],[data-tip]');
    if (!el || el !== current) return;
    const to = e.relatedTarget as Node | null;
    if (to && el.contains(to)) return;
    scheduleHide();
  });
  document.addEventListener('click', hideNow, true);
  window.addEventListener('resize', hideNow);
}

/** Preset colors Tonakayo: acceso rápido en selector de grupos. */
const TONAKAYO_COLORS: [string, string, string][] = [
  ['#A259FF','Morado Tonakayo','Tonakayo purple'],['#191830','Noche Tonakayo','Tonakayo night'],
  ['#FFD166','Amarillo','Yellow'],['#2EC4B6','Verde','Green'],['#EF476F','Rosa','Pink'],
  ['#4CC9F0','Azul','Blue'],['#F78C6B','Naranja','Orange'],['#FFFFFF','Blanco','White'],
];
function makeColorPresets(current: string, onPick: (color: string) => void): HTMLElement {
  const wrap = document.createElement('span'); wrap.className = 'color-presets';
  wrap.setAttribute('aria-label', t('Colores rápidos Tonakayo','Tonakayo quick colors'));
  for (const [value, es, en] of TONAKAYO_COLORS) {
    const b = document.createElement('button'); b.type = 'button'; b.className = 'color-swatch';
    b.style.background = value; b.dataset.color = value;
    b.classList.toggle('selected', current.toLowerCase() === value.toLowerCase());
    b.dataset.tip = `${t(es,en)} ${value}`; b.setAttribute('aria-label', b.dataset.tip);
    b.addEventListener('click', () => {
      wrap.querySelectorAll('.color-swatch').forEach((x) => x.classList.toggle('selected', x === b));
      onPick(value);
    });
    wrap.appendChild(b);
  }
  return wrap;
}

/** Splash de arranque (v0.9.10): Rust abre una compuerta por ventana
 * en tandas grandes (>=6 contenedores): los webviews nacen ocultos
 * detrás de este overlay y se revelan con un solo relayout al
 * terminar. Progreso real por evento "boot-progress" + sondeo de
 * respaldo (por si el evento llegó antes de registrar el listener).
 * Sin "entrar ahora" ni failsafe corto (2026-12-26, crash solo
 * abriendo 28): nada se muestra ni se activa hasta que la apertura
 * estabilizó; el failsafe de Rust escala con el total. */
interface BootProgress { window_label: string; done: number; total: number; active: boolean }
let bootVisible = false;
let bootPollTimer: number | undefined;
let bootPollDeadline = 0;
let recoveryOpen = false;
function renderBoot(progress: BootProgress): void {
  const splash = document.getElementById('boot-splash');
  if (!splash || IS_PANEL || WINDOW_LABEL.startsWith('solo-')) return;
  // Selector recovery abierto: fondo splash oculto, sin encime.
  if (recoveryOpen) { splash.hidden = true; bootVisible = false; return; }
  if (progress.active) {
    if (!bootVisible) { bootVisible = true; }
    splash.hidden = false;
    splash.classList.remove('boot-fading');
    const total = Math.max(progress.total, 1);
    const pct = Math.min(100, Math.round((progress.done / total) * 100));
    const fill = document.getElementById('boot-bar-fill');
    if (fill) fill.style.width = `${pct}%`;
    const text = document.getElementById('boot-progress-text');
    if (text) text.textContent = `${progress.done} de ${progress.total} contenedores (${pct}%)`;
    return;
  }
  if (bootVisible) {
    bootVisible = false;
    splash.classList.add('boot-fading');
    window.setTimeout(() => { splash.hidden = true; splash.classList.remove('boot-fading');
      const v = document.getElementById('boot-video') as HTMLVideoElement | null;
      if (v) { v.pause(); v.removeAttribute('src'); v.load(); } }, 120);
    void refreshLayout(true);
    void invoke('relayout_window', { windowLabel: WINDOW_LABEL }).catch(() => undefined);
  }
}
let bootPollInFlight = false;
async function pollBoot(): Promise<void> {
  if (bootPollInFlight) return;
  bootPollInFlight = true;
  try {
    const progress = await invoke<BootProgress>('get_boot_progress', { windowLabel: WINDOW_LABEL });
    renderBoot(progress);
    if (progress.active) {
      bootPollDeadline = Date.now() + 3000;
      // Sin failsafe corto: abrir 28 uno por uno esperando carga
      // tarda minutos a propósito. Revelar a mitad era el crash.
      // Rust trae su propio failsafe proporcional al total.
    } else if (!bootVisible && Date.now() > bootPollDeadline && bootPollTimer !== undefined) {
      window.clearInterval(bootPollTimer);
      bootPollTimer = undefined;
    }
  } catch { /* ventana aún naciendo; el siguiente sondeo lo resuelve */ }
  finally { bootPollInFlight = false; }
}
function startBootPoll(graceMs = 4000): void {
  bootPollDeadline = Math.max(bootPollDeadline, Date.now() + graceMs);
  if (bootPollTimer === undefined) {
    bootPollTimer = window.setInterval(() => { void pollBoot(); }, 250);
  }
  void pollBoot();
}
if (!IS_PANEL && !WINDOW_LABEL.startsWith('solo-')) {
  const bootVideo = document.getElementById('boot-video') as HTMLVideoElement | null;
  if (bootVideo && !bootVideo.src) { bootVideo.src = SPLASH_VIDEO; void bootVideo.play().catch(() => undefined); }
  const bootImg = document.getElementById('boot-logo-img') as HTMLImageElement | null;
  if (bootImg) bootImg.src = SPLASH_LOGO;
  void getVersion().then((v) => {
    const el = document.getElementById('boot-version');
    if (el && v) el.textContent = `v${v}`;
  }).catch(() => undefined);
  void listen<BootProgress>('boot-progress', (event) => {
    if (event.payload.window_label !== WINDOW_LABEL) return;
    renderBoot(event.payload);
    if (event.payload.active) startBootPoll();
  });
  // Sin botón de entrar antes: los contenedores se revelan de una
  // vez cuando la apertura estabilizó (2026-12-26).
  startBootPoll();
}

/** Recuperación tras crash (2026-12-23): si la sesión anterior no
 * cerró limpio, Rust deja la info de ventanas guardadas; aquí se
 * muestra el selector con conteo de contenedores (y aviso si la
 * restaurada es casi toda sin nombre habiendo otra con bots
 * nombrados) en vez de abrir la última ventana en silencio. */
interface SavedWindowInfo { label: string; title: string; tabs: number; named: number; unnamed: number; was_open: boolean }
interface StartupRecovery {
  unclean_exit: boolean; safe_mode: boolean; restored_label: string;
  warning: string | null; suggested_label: string | null; windows: SavedWindowInfo[];
  total_tabs: number;
}
async function maybeShowRecovery(): Promise<void> {
  if (IS_PANEL || WINDOW_LABEL.startsWith('solo-') || WINDOW_LABEL.startsWith('panel-')) return;
  let recovery: StartupRecovery | null = null;
  try {
    recovery = await invoke<StartupRecovery | null>('get_startup_recovery');
  } catch { return; }
  if (!recovery || recovery.restored_label !== WINDOW_LABEL) return;
  if (!recovery.unclean_exit && !recovery.warning) return;
  // Selector ANTES de spawn (2026-12-26): Rust retiene los webviews
  // de arranque hasta que Damian elija; aquí NO se espera al boot
  // (antes esperaba y los 29 ya habían cargado atrás del modal).
  const dialog = document.getElementById('recovery-dialog');
  const list = document.getElementById('recovery-list');
  const warning = document.getElementById('recovery-warning');
  const title = document.getElementById('recovery-title');
  if (!dialog || !list) return;
  if (title && !recovery.unclean_exit) title.textContent = 'Ojo: esta ventana casi no tiene bots con nombre';
  if (warning && recovery.warning) {
    warning.textContent = recovery.warning;
    warning.hidden = false;
  }
  list.replaceChildren();
  let resolving = false;
  const close = async (choiceLabel: string | null): Promise<void> => {
    if (resolving) return;
    resolving = true;
    dialog.querySelectorAll('button').forEach((b) => { b.disabled = true; });
    try {
      // Recién al elegir Rust crea webviews: quedarse restaura la
      // retenida staggered one by one con checkpoint; otra ventana
      // abre esa y la retenida no carga.
      await invoke('resolve_startup_recovery', { choiceLabel });
    } catch (e) {
      resolving = false;
      dialog.querySelectorAll('button').forEach((b) => { b.disabled = false; });
      showMessage(`No se pudo restaurar: ${String(e)}`, true);
      return;
    }
    recoveryOpen = false;
    document.body.classList.remove('recovery-open');
    dialog.hidden = true;
    startBootPoll(15000);
    void refreshLayout(true);
  };
  for (const win of recovery.windows) {
    const row = document.createElement('button');
    row.type = 'button';
    row.className = 'recovery-row' + (win.label === recovery.suggested_label ? ' suggested' : '');
    const name = document.createElement('span');
    name.textContent = win.title + (win.label === WINDOW_LABEL ? ' (esta ventana)' : '')
      + (win.label === recovery.suggested_label ? ' ★ tus bots están aquí' : '');
    const count = document.createElement('span');
    count.className = 'recovery-count';
    count.textContent = `${win.tabs} contenedores · ${win.named} con nombre`
      + (win.was_open ? ' · estaba abierta' : '');
    row.append(name, count);
    row.addEventListener('click', () => { void close(win.label); });
    list.appendChild(row);
  }
  const stay = document.getElementById('recovery-stay');
  if (stay) {
    // Bug v0.16: quedarse restaura el MERGE de todas las ventanas
    // que estaban abiertas (conteo real), no solo la última
    // separada; elegir una fila abre solo esa y las demás quedan
    // guardadas intactas.
    const openCount = recovery.windows.filter((w) => w.was_open).length;
    stay.textContent = openCount > 1
      ? `Restaurar las ${openCount} ventanas que estaban abiertas (${recovery.total_tabs} contenedores en total)`
      : 'Quedarme en esta ventana';
    stay.addEventListener('click', () => { void close(null); }, { once: true });
  }
  recoveryOpen = true;
  document.body.classList.add('recovery-open');
  const splash = document.getElementById('boot-splash');
  if (splash) splash.hidden = true;
  bootVisible = false;
  dialog.hidden = false;
  (list.querySelector<HTMLElement>('.recovery-row.suggested')
    ?? document.getElementById('recovery-stay'))?.focus();
}
void maybeShowRecovery();


/**
 * Barra de control + encabezados por pestaña de Muse Hub.
 *
 * Las pestañas son webviews hijos nativos que Rust posiciona debajo de
 * la barra y debajo de una franja de encabezado por celda. Este
 * frontend dibuja esos encabezados ("Pestaña N", refrescar, zoom,
 * limpiar, cerrar) en la capa de control, en el espacio que Rust deja
 * libre, usando la misma matemática de cuadrícula que `relayout` en
 * lib.rs. El estado (slots y zoom) viene del comando `get_layout`,
 * que se sondea tras cada acción, al redimensionar y periódicamente.
 */

const HEADER_HEIGHT = 40; // v0.17 UNA fila: toolbar llena su franja exacta, sin vacío; = lib.rs/CSS
const GAP = 6; // debe coincidir con GAP en lib.rs
const SIDEBAR_OPEN_W = 320; // v0.17 columna real pegada; = lib.rs/CSS
const SIDEBAR_RAIL_W = 56; // v0.17 rail exacto; = lib.rs/CSS
const CELL_FOOTER_HEIGHT = 0; // v0.15 sin footer por contenedor: una sola fila; = lib.rs
const CELL_FOOTER_MIN_CELL_H = 300; // = lib.rs: celdas bajas no llevan footer
// v0.7.1: scrollbar PRINCIPAL de toda la app, pegada a la derecha.
// Los webviews nativos viven ENCIMA del HTML: sin reservar esta
// franja en la matemática (TS y Rust), el contenedor de la derecha
// la tapa y la barra "desaparece" (bug v0.7.0). Coincide con
// SCROLLBAR_WIDTH en lib.rs y con #scrollbar en styles.css.
const SCROLLBAR_WIDTH = 24; // v0.8.7 ancha/agarrrable; = lib.rs y styles.css (antes 10 vs 16 CSS)
// v0.7.1: ancho mínimo de contenedor para que el header de 2 filas
// quepa ordenado sin amontonarse ni recortarse a la derecha. Si no
// caben las columnas base, se usan menos columnas y se hace scroll
// por filas. Coincide con MIN_CELL_WIDTH en lib.rs.
const MIN_CELL_WIDTH = 320;
/** Ancho útil de la cuadrícula: todo menos la scrollbar principal. */
function gridWidth(): number {
  const w = headersEl.clientWidth || gridAreaEl.clientWidth;
  return Math.max(0, w - SCROLLBAR_WIDTH);
}

interface TabInfo {
  slot: number;
  position?: number;
  label: string;
  zoom: number;
  url: string;
  name?: string;
  account?: string;
  avatar_url?: string;
  avatar_manual?: boolean;
  tag?: string;
  group_id?: string;
  color?: string;
  muted?: boolean;
  suspended?: boolean;
  profile_index?: number;
  profile_slot?: number;
  inner_tabs?: { id: number; url: string }[];
  inner_active?: number;
  notes?: { id: number; text: string; created_at: number }[];
}

/** Tabs internas (v0.6.19): misma sesión del contenedor. */
function innerList(tab: TabInfo): { id: number; url: string }[] {
  return [{ id: 0, url: tab.url }, ...(tab.inner_tabs ?? [])];
}
function activeInnerId(tab: TabInfo): number {
  const id = tab.inner_active ?? 0;
  return innerList(tab).some((t) => t.id === id) ? id : 0;
}
function activeLabel(tab: TabInfo): string {
  const id = activeInnerId(tab);
  return id === 0 ? tab.label : `${tab.label}-i${id}`;
}
function activeUrl(tab: TabInfo): string {
  return innerList(tab).find((t) => t.id === activeInnerId(tab))?.url ?? tab.url;
}

interface TabSessionInfo {
  slot: number;
  profile_window: number;
  profile_slot: number;
  url: string;
  host: string;
  name: string;
  suspended: boolean;
}

interface BroadcastResult {
  total: number;
  done?: number;
  sent: number;
  skipped: number;
  details: string[];
}

interface TabStatus {
  slot: number;
  label: string;
  name: string;
  url: string;
  host: string;
  is_muse: boolean;
  composer: boolean;
  busy: boolean;
  approval?: boolean;
  approval_safe?: boolean;
  approval_detail?: string;
  window_label?: string;
  window_title?: string;
  approval_count?: number;
  approval_safe_count?: number;
  approval_kind?: string;
  expired: boolean;
  email: string;
  account: string;
  avatar_url: string;
  suspended: boolean;
  muted: boolean;
  detail: string;
}

/** % de uso semanal muse.ai por contenedor (check_tabs_usage en
 * Rust: server action fetchSubscriptionAction dentro de cada
 * webview con su sesión). Se guarda el último valor conocido para
 * pintar el chip al arrancar sin esperar la primera ronda. */
interface TabUsage {
  label: string;
  percent_used: number | null;
  resets_at: number;
  detail: string;
}
interface UsageEntry { percent: number; resetsAt: number; at: number }
const usageByLabel = new Map<string, UsageEntry>();
try {
  const saved = JSON.parse(localStorage.getItem('musehub-usage-v1') ?? '{}') as Record<string, UsageEntry>;
  for (const [label, entry] of Object.entries(saved)) {
    if (entry && typeof entry.percent === 'number') usageByLabel.set(label, entry);
  }
} catch { /* sin guardado: chips en —% hasta la primera ronda */ }
function cycleDay(entry?: UsageEntry): number {
  // Día del ciclo semanal 1..7 (Damian 2026-12-23: chip simple
  // "32% · 3/7", nada de "ritmo 16% ✓ va bien").
  const now = Date.now() / 1000;
  if (entry && entry.resetsAt > now) {
    const start = entry.resetsAt - 7 * 24 * 3600;
    const day = Math.floor((now - start) / (24 * 3600)) + 1;
    return Math.min(7, Math.max(1, day));
  }
  return ((new Date().getDay() + 6) % 7) + 1; // lunes=1 … domingo=7
}
function expectedPacePercent(entry: UsageEntry): number {
  // Lo esperado a este día del ciclo: día/7 del total semanal.
  return (cycleDay(entry) / 7) * 100;
}
function paceState(entry: UsageEntry): 'ok' | 'over' {
  // Rojo solo si el % consumido va POR ENCIMA de lo esperado
  // para el día de la semana del ciclo (día/7).
  return entry.percent > expectedPacePercent(entry) ? 'over' : 'ok';
}
function usageChipText(label: string): string {
  const entry = usageByLabel.get(label);
  if (!entry) return `—% · ${cycleDay()}/7`;
  return `${Math.round(entry.percent)}% · ${cycleDay(entry)}/7`;
}
function usageChipTitle(label: string): string {
  const entry = usageByLabel.get(label);
  if (!entry) return t('Uso semanal muse.ai: sin dato todavía. Clic para actualizar todos.','Weekly muse.ai usage: no data yet. Click to refresh all.');
  const reset = entry.resetsAt > 0
    ? ` · reinicia ${new Date(entry.resetsAt * 1000).toLocaleString('es-MX', { weekday: 'short', day: 'numeric', month: 'short', hour: 'numeric', minute: '2-digit' })}`
    : '';
  const at = new Date(entry.at).toLocaleTimeString('es-MX', { hour: 'numeric', minute: '2-digit' });
  const day = cycleDay(entry); const exp = Math.round(expectedPacePercent(entry));
  const pace = paceState(entry) === 'ok' ? t('va bien','on pace') : t('va arriba, por eso en rojo','above pace, hence red');
  return t(`Uso semanal: ${Math.round(entry.percent)}% en el día ${day}/7 del ciclo (esperado a hoy: ${exp}%) — ${pace}${reset} · leído ${at}. Clic para actualizar todos.`,`Weekly usage: ${Math.round(entry.percent)}% on day ${day}/7 of the cycle (expected by today: ${exp}%) — ${pace}${reset} · read ${at}. Click to refresh all.`);
}
function paintUsageChips(): void {
  document.querySelectorAll<HTMLElement>('[data-usage-label]').forEach((chip) => {
    const label = chip.dataset.usageLabel ?? '';
    const entry = usageByLabel.get(label);
    chip.textContent = usageChipText(label);
    chip.title = usageChipTitle(label);
    chip.classList.toggle('unknown', !entry);
    chip.classList.toggle('pace-ok', !!entry && paceState(entry) === 'ok');
    chip.classList.toggle('pace-over', !!entry && paceState(entry) === 'over');
    chip.setAttribute('aria-label', chip.title);
  });
}
let usageInFlight = false;
async function refreshUsage(): Promise<void> {
  if (usageInFlight || IS_PANEL) return;
  usageInFlight = true;
  try {
    const rows = await invoke<TabUsage[]>('check_tabs_usage', { windowLabel: WINDOW_LABEL });
    if (rows.length === 0) {
      // Otra ventana está en su ronda (guard global en Rust):
      // reintentar en 90 s en vez de esperar el ciclo de 15 min.
      window.setTimeout(() => { if (!document.hidden) void refreshUsage(); }, 90000);
    }
    let changed = false;
    for (const row of rows) {
      if (typeof row.percent_used === 'number') {
        usageByLabel.set(row.label, {
          percent: row.percent_used,
          resetsAt: row.resets_at || usageByLabel.get(row.label)?.resetsAt || 0,
          at: Date.now(),
        });
        changed = true;
      }
    }
    if (changed) {
      try {
        localStorage.setItem('musehub-usage-v1', JSON.stringify(Object.fromEntries(usageByLabel)));
      } catch { /* localStorage lleno: el chip igual se pinta */ }
      paintUsageChips();
    }
  } catch { /* ronda fallida: quedan los últimos valores conocidos */ }
  usageInFlight = false;
}

interface BotGroupInfo {
  id: string;
  name: string;
  color: string;
  total: number;
  here: number;
  window_label: string;
}

interface CellGeometry {
  label: string; x: number; y: number; w: number; h: number;
  header_h: number; focused_side: boolean;
}
interface GridGeometry {
  grid_x?: number; sidebar_w?: number;
  grid_width: number; area_height: number; bar_h: number;
  scroll_y: number; max_scroll?: number; cells: CellGeometry[];
}
interface LayoutInfo {
  tabs: TabInfo[];
  focused_label: string | null;
  cards_mode?: boolean;
  cards_panel_open?: boolean;
  preset: string;
  columns?: number;
  rows?: number;
  scroll_y: number;
  control_bar_height: number;
  header_height: number;
  gap: number;
  max_tabs: number;
  window_label: string;
  groups?: BotGroupInfo[];
  window_group_id?: string;
  window_title?: string;
  active_group_id?: string;
  default_url?: string;
  search_preview_labels?: string[];
  toolkit_collapsed?: boolean;
  restore_last_window_only?: boolean;
  geometry?: GridGeometry | null;
}

const urlInput = document.getElementById('url') as HTMLInputElement;
const countEl = document.getElementById('count') as HTMLElement;
const messageEl = document.getElementById('message') as HTMLElement;
const headersEl = document.getElementById('headers') as HTMLElement;
const emptyEl = document.getElementById('empty') as HTMLElement;
const presetEl = document.getElementById('preset') as HTMLSelectElement;
const scrollbarEl = document.getElementById('scrollbar') as HTMLElement;
const thumbEl = document.getElementById('scroll-thumb') as HTMLElement;
const gridAreaEl = document.querySelector('.grid-area') as HTMLElement;

// Scroll de la cuadrícula (v0.5.0). El frontend manda el desplazamiento
// a Rust (set_scroll) y dibuja encabezados/bordes con el mismo offset.
let scrollY = 0;
let maxScroll = 0;
let scrollQueued = false;
// v0.7.5: el scroll es DISCRETO por fila completa (nunca offsets a
// medias): el continuo desfasaba headers HTML vs webviews nativos y
// la fila 2 del header quedaba tapada en la mayoría. Además, un
// refreshLayout con el scroll_y viejo de Rust ya no pisa el scroll
// local recién aplicado (carrera que dejaba el desfase permanente).
let scrollSeq = 0;
let lastLocalScrollAt = 0;
/** Alto de fila actual: el scroll encaja por fila (v0.6.18) para que
 * la toolbar de cada contenedor nunca quede cortada arriba; antes la
 * fila parcial de arriba se veía tapada y solo la de abajo se veía bien. */
function rowHeight(): number {
  // v0.8.1: alto de fila de la geometría autoritativa de Rust.
  const gh = layout?.geometry?.cells[0]?.h;
  if (gh) return gh;
  const tabs = visibleTabs();
  const width = gridWidth();
  const height = headersEl.clientHeight || gridAreaEl.clientHeight;
  if (!tabs.length || !width || !height) return 0;
  const rects = cellRects(tabs.length, -1, width, height, layout?.preset ?? 'libre');
  return rects[0]?.h ?? 0;
}
/** Encaja un offset a fila completa; el fondo también es múltiplo
 * de fila (maxScroll ya viene encajado) para que la última fila se
 * vea entera, nunca a medias. */
function snapToRow(value: number): number {
  const rh = rowHeight();
  const clamped = Math.min(Math.max(0, value), maxScroll);
  if (!rh || maxScroll <= 0) return clamped;
  return Math.min(maxScroll, Math.round(clamped / rh) * rh);
}
function snapScroll(): void {
  const snapped = snapToRow(scrollY);
  if (Math.abs(snapped - scrollY) > 1) applyScroll(snapped);
}
function applyScroll(next: number): void {
  // v0.7.5: siempre fila completa, aplicado de una vez a headers y
  // (vía Rust) a webviews con el MISMO offset encajado. Rust
  // devuelve el offset aplicado y se adopta si no hubo otro scroll
  // local más nuevo: una sola fuente de verdad, sin desfase.
  const target = snapToRow(next);
  if (Math.abs(target - scrollY) < 1 && scrollSeq > 0) return;
  scrollY = target;
  // v0.8.4: el menú Tabs es fixed; si la cuadrícula se mueve, se
  // cierra (y el webview regresa) en vez de quedar desanclado.
  if (tabsMenuEl) void closeTabsMenu();
  lastLocalScrollAt = Date.now();
  ++scrollSeq;
  positionHeaders();
  syncScrollArrows();
  queueSetScroll(target);
}

// v0.8.7: coalescer set_scroll. Ráfagas de rueda/trackpad ya no
// lanzan un invoke+relayout por evento: uno en vuelo y solo el
// último destino pendiente. Menos churn AppKit = menos freeze/crash.
let setScrollInFlight = false;
let setScrollPending: number | null = null;
function queueSetScroll(target: number): void {
  if (setScrollInFlight) { setScrollPending = target; return; }
  setScrollInFlight = true;
  const seq = scrollSeq;
  void invoke<number>('set_scroll', { windowLabel: WINDOW_LABEL, scrollY: target })
    .then((applied) => {
      if (seq === scrollSeq && setScrollPending === null && Math.abs(applied - scrollY) > 1) {
        scrollY = applied;
        positionHeaders();
      }
    })
    .catch(() => undefined)
    .finally(() => {
      setScrollInFlight = false;
      if (setScrollPending !== null) {
        const next = setScrollPending;
        setScrollPending = null;
        queueSetScroll(next);
      }
    });
}
// v0.8.7 teclado: la rueda sobre un webview nativo hijo NO llega al
// HTML (por eso costaba hacer scroll); PgUp/PgDn/flechas/Home/End
// mueven la cuadrícula sin pelear con los contenedores.
document.addEventListener('keydown', (event) => {
  if (IS_PANEL || maxScroll <= 0) return;
  const el = event.target as HTMLElement;
  if (el.closest('input, textarea, select, [contenteditable]')) return;
  const rh = rowHeight();
  if (!rh) return;
  const map: Record<string, number> = {
    PageDown: scrollY + rh, PageUp: scrollY - rh,
    ArrowDown: scrollY + rh, ArrowUp: scrollY - rh,
    End: maxScroll, Home: 0,
  };
  if (event.key in map) { event.preventDefault(); applyScroll(map[event.key]); }
});

// v0.9.1 flechas ▲▼ de vuelta, que sí sirven: una fila por clic,
// mismo applyScroll encajado que rueda/teclado, con estado disabled.
function syncScrollArrows(): void {
  const up = document.getElementById('scroll-up') as HTMLButtonElement | null;
  const down = document.getElementById('scroll-down') as HTMLButtonElement | null;
  if (up) up.disabled = scrollY <= 0;
  if (down) down.disabled = scrollY >= maxScroll;
}
function arrowScroll(dir: number): void {
  const rh = rowHeight();
  if (!rh || maxScroll <= 0) { showMessage(layout?.focused_label ? 'En enfoque no hay scroll de cuadrícula; ↩ Todas las tabs para regresar.' : 'Todo cabe en pantalla, no hay más filas.', false); return; }
  applyScroll(scrollY + dir * rh);
  syncScrollArrows();
}
document.getElementById('scroll-up')?.addEventListener('click', () => arrowScroll(-1));
document.getElementById('scroll-down')?.addEventListener('click', () => arrowScroll(1));
window.addEventListener('error', (e) => showMessage(`Error recuperado: ${e.message}`, true));
window.addEventListener('unhandledrejection', () => showMessage('Error recuperado en una operación; la app sigue viva.', true));

let layout: LayoutInfo | null = null;
// v0.19 anti 29->0: último layout bueno y cierre explícito.
let lastGoodLayout: LayoutInfo | null = null;
let explicitCloseAt = 0;
let emptyLayoutStrikes = 0;
let searchQuery = '';
const restoreGridEl = document.getElementById('restore-grid') as HTMLButtonElement;

function showMessage(text: string, isError: boolean): void {
  // v0.6.21: el aviso vive en el toolkit pegado (visible expandido
  // y también colapsado, en la franja mínima).
  messageEl.textContent = text;
  messageEl.title = text;
  messageEl.classList.toggle('error', isError);
  document.querySelectorAll<HTMLElement>('.panel-message').forEach((el) => {
    el.textContent = text;
    el.classList.toggle('error', isError);
  });
  // v0.8.9: feedback SIEMPRE visible en paneles (antes el aviso
  // quedaba arriba, fuera de vista al hacer scroll: parecía que
  // los botones no servían).
  if (IS_PANEL && text) {
    let toast = document.getElementById('panel-toast');
    if (!toast) { toast = document.createElement('div'); toast.id = 'panel-toast'; toast.setAttribute('role','status'); document.body.appendChild(toast); }
    toast.textContent = text;
    toast.className = isError ? 'error show' : 'show';
    window.clearTimeout((toast as HTMLElement & {_t?: number})._t);
    (toast as HTMLElement & {_t?: number})._t = window.setTimeout(() => toast?.classList.remove('show'), 6000);
  }
}

/** Lugar visible 1..n (v0.6.16); slot es identidad/perfil. */
function posOf(tab: TabInfo): number { return tab.position || tab.slot; }
function displayName(tab: TabInfo): string {
  return tab.name?.trim() || tab.account?.trim() || `Pestaña ${posOf(tab)}`;
}
function accountOf(tab: TabInfo): string {
  return tab.account?.trim() || (tab.name?.includes('@') ? tab.name.trim() : '');
}
function tabSearchText(tab: TabInfo): string {
  return `${posOf(tab)} ${tab.slot} ${tab.label} ${tab.name ?? ''} ${tab.account ?? ''} ${tab.tag ?? ''} ${tab.group_id ?? ''} ${groupById(tab.group_id)?.name ?? ''} ${tab.url} ${(tab.notes ?? []).map((n) => n.text).join(' ')}`.toLowerCase();
}
function tabMatches(tab: TabInfo): boolean {
  return !searchQuery || tabSearchText(tab).includes(searchQuery);
}
function groups(): BotGroupInfo[] { return layout?.groups ?? []; }
function groupById(id?: string): BotGroupInfo | undefined {
  return groups().find((g) => g.id === id);
}
function activeGroup(): BotGroupInfo | undefined {
  return groupById(layout?.active_group_id);
}
/** Toolbar del grupo activo: lista/búsqueda/broadcast solo ese grupo. */
function tabInActiveGroup(tab: TabInfo): boolean {
  const active = layout?.active_group_id ?? '';
  return !active || tab.group_id === active;
}
/** v0.7.1: el grupo elegido FILTRA la cuadrícula: solo se dibujan
 * los contenedores de ese grupo (Todos = todos). Rust hace lo
 * mismo con los webviews nativos (oculta los demás, sesión
 * intacta). El botón/dropdown ↗ Ventana de grupo se queda. */
function visibleTabs(): TabInfo[] {
  return (layout?.tabs ?? []).filter(tabInActiveGroup);
}
/** Búsqueda temporal (v0.6.16): coincidencias primero (la primera
 * al primer recuadro), resto en su orden. Sin búsqueda = original,
 * así al terminar cada pestaña vuelve a su lugar. */
function previewLabels(): string[] {
  // v0.6.21: la búsqueda vive en el toolkit pegado de esta misma
  // ventana; el preview es local y se espeja a Rust para alinear
  // headers y webviews nativos.
  if (!searchQuery) return [];
  return (layout?.tabs ?? [])
    .filter((t) => tabMatches(t) && tabInActiveGroup(t))
    .map((t) => t.label);
}
let previewTimer: number | undefined;
function syncSearchPreview(): void {
  window.clearTimeout(previewTimer);
  previewTimer = window.setTimeout(() => {
    void invoke('set_search_preview', { windowLabel: WINDOW_LABEL, labels: previewLabels() })
      .catch(() => undefined);
  }, 120);
}
function clearSearch(): void {
  searchQuery = '';
  searchTabEl.value = '';
  syncSearchPreview();
  positionHeaders();
  updateSearchCount();
}
/** Reorganizar (v0.6.16): drag o número editable -> move_tab. */
async function moveTabTo(tab: TabInfo, toPosition: number): Promise<void> {
  if (!Number.isFinite(toPosition) || toPosition === posOf(tab)) return;
  if (searchQuery) clearSearch();
  try {
    const pos = await invoke<number>('move_tab', {
      windowLabel: WINDOW_LABEL, label: tab.label, toPosition,
    });
    showMessage(`${displayName(tab)} ahora es la pestaña ${pos}.`, false);
  } catch (error) {
    showMessage(String(error), true);
  }
  await refreshLayout(true);
}
let dragTabLabel = '';
function makeDropTarget(el: HTMLElement, tab: TabInfo): void {
  el.addEventListener('dragover', (event) => {
    if (!dragTabLabel || dragTabLabel === tab.label) return;
    event.preventDefault();
    el.classList.add('drop-target');
  });
  el.addEventListener('dragleave', () => el.classList.remove('drop-target'));
  el.addEventListener('drop', (event) => {
    event.preventDefault();
    el.classList.remove('drop-target');
    const dragged = (layout?.tabs ?? []).find((t) => t.label === dragTabLabel);
    dragTabLabel = '';
    if (dragged) void moveTabTo(dragged, posOf(tab));
  });
}
function initials(tab: TabInfo): string {
  if (!tab.name?.trim() && !tab.account?.trim()) return String(posOf(tab));
  const base = displayName(tab).replace(/@.*$/, '').replace(/[^a-zA-Z0-9 ]/g, ' ').trim();
  const parts = base.split(/\s+/).filter(Boolean);
  return ((parts[0]?.[0] ?? 'M') + (parts[1]?.[0] ?? '')).toUpperCase();
}
// v0.18 caché de avatares: la foto real de cada Muse se guarda
// por cuenta/label y se reusa al reabrir, sin esperar detección
// ni caer a iniciales (nunca "XX" genérico).
const AVATAR_CACHE_KEY = 'musehub-avatar-cache-v018';
const statusByLabelEarly = new Map<string, TabStatus>();
function avatarCache(): Record<string, string> {
  try { return JSON.parse(localStorage.getItem(AVATAR_CACHE_KEY) ?? '{}') as Record<string, string>; }
  catch { return {}; }
}
function cachedAvatar(tab: TabInfo): string {
  const cache = avatarCache();
  const key = accountOf(tab) || tab.label;
  if (tab.avatar_url) {
    if (cache[key] !== tab.avatar_url) {
      cache[key] = tab.avatar_url;
      try { localStorage.setItem(AVATAR_CACHE_KEY, JSON.stringify(cache)); } catch { /* ok */ }
    }
    return tab.avatar_url;
  }
  const fromStatus = statusByLabelEarly.get(tab.label)?.avatar_url ?? '';
  if (fromStatus) {
    cache[key] = fromStatus;
    try { localStorage.setItem(AVATAR_CACHE_KEY, JSON.stringify(cache)); } catch { /* ok */ }
    return fromStatus;
  }
  return cache[key] ?? '';
}
function avatarEl(tab: TabInfo, className = 'bot-avatar'): HTMLElement {
  const wrap = document.createElement('span');
  wrap.className = className;
  wrap.setAttribute('aria-hidden', 'true');
  if (tab.color) wrap.style.borderColor = tab.color;
  const fallback = document.createElement('span');
  fallback.textContent = initials(tab);
  wrap.appendChild(fallback);
  const avatarSrc = cachedAvatar(tab);
  if (avatarSrc.startsWith('https://') || avatarSrc.startsWith('data:image/')) {
    const img = document.createElement('img');
    img.src = avatarSrc;
    img.alt = '';
    img.loading = 'lazy';
    img.referrerPolicy = 'no-referrer';
    img.addEventListener('error', () => img.remove());
    wrap.appendChild(img);
  }
  return wrap;
}
function updateSearchCount(): void {
  const el = document.getElementById('search-count');
  if (!el) return;
  const tabs = layout?.tabs ?? [];
  const active = activeGroup();
  el.textContent = searchQuery
    ? `${tabs.filter((t) => tabMatches(t) && tabInActiveGroup(t)).length}/${tabs.length}`
    : active
      ? `${tabs.filter(tabInActiveGroup).length} en ${active.name}`
      : `${tabs.length} bots`;
}

function gridDims(n: number): [number, number] {
  if (n === 0) return [0, 0];
  const cols = Math.ceil(Math.sqrt(n));
  return [cols, Math.ceil(n / cols)];
}

interface CellRect { x: number; y: number; w: number; h: number }

/** Misma matemática que `cell_rects` en lib.rs: cuadrícula normal, o con
 * enfoque la pestaña enfocada al 72% izquierdo y las demás apiladas a la
 * derecha. Si cambias una, cambia la otra. */
/** Preset custom "custom:ANCHOxALTO" (v0.7.0), editable en la barra. */
function parseCustomPreset(preset: string): { w: number; h: number } | null {
  const m = /^custom:(\d+)x(\d+)$/.exec(preset);
  if (!m) return null;
  const w = Number(m[1]);
  const h = Number(m[2]);
  return w >= 160 && w <= 3840 && h >= 120 && h <= 2160 ? { w, h } : null;
}

function cellRects(n: number, focused: number, width: number, height: number, preset: string, columns = layout?.columns ?? 0, rowsWanted = layout?.rows ?? 0): CellRect[] {
  if (n === 0) return [];
  if (focused >= 0 && focused < n && n > 1) {
    // v0.23 sin columna de en medio: enfocado = todo menos panel
    // Tarjetas 320 colapsable (= Rust/CSS); demas rect 0 ocultos.
    const panelW = layout?.cards_panel_open === false ? 0 : Math.min(320, width * 0.42);
    const bigW = Math.max(0, width - panelW);
    return Array.from({ length: n }, (_, i) =>
      i === focused ? { x: 0, y: 0, w: bigW, h: height } : { x: bigW, y: 0, w: 0, h: 0 },
    );
  }
  // v0.7.0 preset 1920×1080 (16:9): cada contenedor ocupa 4 celdas
  // (2×2 de la cuadrícula base) para que sea usable, no miniatura.
  // Custom ancho×alto: columnas según el ancho pedido y aspecto
  // exacto ancho/alto; la cuadrícula se reajusta al aplicar.
  const custom = parseCustomPreset(preset);
  const [baseCols] = gridDims(n);
  const wantedCols = custom
    ? Math.min(n, Math.max(1, Math.round(width / custom.w)))
    : preset === '16:9'
      ? Math.max(1, Math.ceil(baseCols / 2))
      : baseCols;
  // v0.7.1: nunca celdas más angostas que MIN_CELL_WIDTH (salvo
  // Custom explícito): header ordenado, nada amontonado/recortado.
  // v0.7.9: Columnas 2-6 elegidas mandan: 4 = 4 a lo ancho.
  const colsWanted = columns >= 1 && columns <= 20
    ? Math.min(columns, n)
    : custom
      ? wantedCols
      : Math.min(wantedCols, Math.max(1, Math.floor(width / MIN_CELL_WIDTH)));
  // Grid EXPLÍCITO columnas+filas (selector 3x2): manda EXACTO
  // en cualquier ancho, también tableta M4; el tope ≤1180 solo
  // protege Columnas guardadas SIN filas y Auto. El zoom 50%
  // no entra en la geometría ni fuerza columnas. Igual lib.rs.
  const explicitGrid = columns >= 1 && columns <= 20 && rowsWanted >= 1 && rowsWanted <= 20;
  const cols = explicitGrid
    ? colsWanted
    : width <= 1180
      ? Math.max(1, Math.min(colsWanted, width < height ? 1 : 2))
      : width <= 1366
        ? Math.max(1, Math.min(colsWanted, Math.floor(width / MIN_CELL_WIDTH)))
        : colsWanted;
  const rows = Math.ceil(n / cols);
  const cellW = width / cols;
  // v0.7.0 sin espacio muerto ni sobreposición: el alto nunca deja
  // hueco abajo (preset bajo se estira hasta llenar el área) y la
  // última fila incompleta se reparte todo el ancho. Alto mínimo
  // 160px (scroll por filas si no cabe); igual que lib.rs.
  const presetH = custom ? (cellW * custom.h) / custom.w
    : preset === '16:9' ? (cellW * 9) / 16
    : preset === '9:16' ? (cellW * 16) / 9
    : preset === '1:1' ? cellW
    : height / rows;
  // v0.7.9: con Columnas el alto lo da el preset (1080×1920 =
  // vertical) o llena el área en Libre; scroll por fila completa.
  // v0.15 grid legible sin fila cortada (igual lib.rs): Auto
  // nunca celdas <220px; filas visibles ENTERAS llenan el área
  // exacta y el resto hace scroll por fila completa. Explícito
  // 4x2/3x2 manda como antes.
  const MIN_CELL_H = 220;
  const visibleRows = rowsWanted >= 1 && rowsWanted <= 20
    ? Math.min(rowsWanted, rows)
    : Math.max(1, Math.min(rows, Math.floor(height / Math.max(presetH, MIN_CELL_H))));
  const cellH = height / visibleRows;
  // v0.7.1 TODOS iguales sin excepción: la última fila incompleta
  // NO se estira (antes esos contenedores salían más anchos que los
  // demás); queda del mismo tamaño y CENTRADA en el área.
  return Array.from({ length: n }, (_, i) => {
    const row = Math.floor(i / cols);
    const col = i % cols;
    const offsetX = 0; // v0.17 grid pegada izquierda: última fila sin huecos laterales
    return { x: offsetX + col * cellW, y: row * cellH, w: cellW, h: cellH };
  });
}

/** v0.6.20: TODOS los contenedores llevan el mismo diseño completo
 * (2 filas, v0.7.0). El header compacto queda SOLO para la pila lateral del
 * modo enfocado (~35px por celda); misma fórmula en lib.rs. */
function headerHeightFor(cellH: number, focusedSide = false): number {
  return focusedSide ? Math.max(30, cellH - GAP) : HEADER_HEIGHT;
}

interface CachedCell { frame: HTMLElement; header: HTMLElement; footer: HTMLElement }
const cellCache = new Map<string, CachedCell>();

function headerButton(
  text: string,
  title: string,
  onClick: () => void,
): HTMLButtonElement {
  const button = document.createElement('button');
  button.type = 'button';
  button.className = 'tab-btn';
  button.textContent = text;
  button.title = title;
  button.setAttribute('aria-label', title);
  button.addEventListener('click', onClick);
  return button;
}

async function tabAction(
  command: string,
  args: Record<string, unknown>,
  okMessage: string,
): Promise<void> {
  try {
    await invoke(command, { windowLabel: WINDOW_LABEL, ...args });
    showMessage(okMessage, false);
  } catch (error) {
    showMessage(String(error), true);
  }
  await refreshLayout();
}

/** Ventana independiente por contenedor (v0.7.0): 🪟 saca el
 * contenedor a su propia ventana (misma sesión/perfil e internas);
 * en esa ventana ↩ lo devuelve a su ventana de origen. Cerrar la
 * ventana independiente también lo devuelve (onCloseRequested). */
let returningSolo = false;
async function toggleContainerWindow(tab: TabInfo): Promise<void> {
  if (WINDOW_LABEL.startsWith('solo-')) {
    returningSolo = true;
    try {
      const origin = await invoke<string>('return_container_window', { windowLabel: WINDOW_LABEL });
      showMessage(`Contenedor devuelto a ${origin === 'main' ? 'la ventana principal' : origin}; sesión intacta.`, false);
      // Rust ya cierra esta ventana; destroy es solo respaldo.
      await getCurrentWindow().destroy().catch(() => undefined);
    } catch (error) {
      returningSolo = false;
      showMessage(String(error), true);
    }
    return;
  }
  try {
    const label = await invoke<string>('open_container_window', {
      windowLabel: WINDOW_LABEL, label: tab.label,
    });
    showMessage(`${displayName(tab)} en ventana independiente (${label}); misma sesión, muévela a otra pantalla.`, false);
  } catch (error) {
    showMessage(String(error), true);
  }
  await refreshLayout(true);
}

/** v0.8.1 punto de estado: contenedores con live corriendo
 * (perfil Live cuyo container_label coincide). Se refresca en el
 * sondeo de layout; verde activo, gris suspendido, rojo en vivo. */
const liveRunningLabels = new Set<string>();
async function refreshLiveRunning(): Promise<void> {
  try {
    const [profiles, status] = await Promise.all([
      invoke<{ profiles: { id: string; container_label: string }[] }>('live_get_profiles'),
      invoke<{ profiles: { profile_id: string; running: boolean }[] }>('live_status'),
    ]);
    const runningIds = new Set(status.profiles.filter((x) => x.running).map((x) => x.profile_id));
    const next = new Set(
      profiles.profiles.filter((x) => runningIds.has(x.id) && x.container_label)
        .map((x) => x.container_label),
    );
    const changed = next.size !== liveRunningLabels.size
      || [...next].some((l) => !liveRunningLabels.has(l));
    if (changed) {
      liveRunningLabels.clear();
      next.forEach((l) => liveRunningLabels.add(l));
      renderHeaders();
    }
  } catch { /* Live es opcional; el punto queda verde/gris */ }
}

/** Grupo independiente desde un contenedor (v0.7.3, ahora desde
 * el menú del contenedor v0.8.1). */
async function createGroupFromTab(tab: TabInfo): Promise<void> {
  try {
    const label = await invoke<string>('open_group_with_tabs', {
      sourceWindowLabel: WINDOW_LABEL, labels: [tab.label],
      url: layout?.default_url ?? 'https://muse.ai/', count: 0,
    });
    showMessage(`Grupo independiente abierto (${label}) con ${displayName(tab)}; misma sesión.`, false);
  } catch (error) { showMessage(String(error), true); }
  await refreshLayout(true);
}

/** v0.8.4 dropdown de tabs internas: un solo menú a la vez,
 * CONSTREÑIDO a su contenedor (antes 280px desde el botón se
 * salía sobre el vecino y su webview nativo recortaba el menú:
 * captura container 3, 5 columnas, zoom 50%). El webview propio
 * ya no se oculta (quedaba en blanco oscuro): Rust lo BAJA debajo
 * del menú y al cerrar lo devuelve exacto bajo su header. */
let tabsMenuEl: HTMLElement | null = null;
let tabsMenuLabel = '';
async function closeTabsMenu(): Promise<void> {
  if (!tabsMenuEl) return;
  tabsMenuEl.remove();
  tabsMenuEl = null;
  const label = tabsMenuLabel;
  tabsMenuLabel = '';
  if (label) {
    await invoke('set_container_menu_overlay', {
      windowLabel: WINDOW_LABEL, label, extraTop: null,
    }).catch(() => undefined);
  }
}
async function toggleTabsMenu(tab: TabInfo, _anchorBtn: HTMLElement): Promise<void> {
  // v0.8.5: menú Tabs en ventana panel NATIVA. El dropdown HTML
  // perdía siempre contra los webviews nativos vecinos (texto
  // recortado sobre el contenedor de al lado) y bajar/ocultar el
  // webview propio dejaba el contenedor en blanco. En su ventana
  // el menú se ve completo y el contenedor ni se toca.
  try {
    await invoke('open_panel_window', {
      kind: 'tabs', sourceWindowLabel: WINDOW_LABEL, tabLabel: tab.label,
    });
  } catch (error) { showMessage(String(error), true); }
}

/** Panel Tabs (v0.8.5): contenido completo en su ventana. */
function renderTabsPanel(): void {
  const box = document.getElementById('tabs-panel');
  if (!box) return;
  const tab = (layout?.tabs ?? []).find((t) => t.label === PANEL_TAB);
  box.hidden = false;
  if (!tab) {
    box.textContent = 'Ese contenedor ya no existe en la ventana de origen.';
    return;
  }
  const closePanel = () => { void getCurrentWindow().close(); };
  const menu = document.createElement('div');
  menu.className = 'tabs-menu tabs-menu-panel';
  const head = document.createElement('div');
  head.className = 'tabs-menu-head';
  head.textContent = `Tabs de ${displayName(tab)} · misma sesión`;
  menu.appendChild(head);
  innerList(tab).forEach((inner, idx) => {
    const row = document.createElement('div');
    row.className = `tabs-menu-row${inner.id === activeInnerId(tab) ? ' active' : ''}`;
    const pick = document.createElement('button');
    pick.type = 'button'; pick.className = 'tabs-menu-pick';
    pick.textContent = `${inner.id === activeInnerId(tab) ? '● ' : '○ '}${idx + 1}. ${inner.url.replace(/^https?:\/\//, '')}`;
    pick.title = inner.url;
    pick.addEventListener('click', () => {
      void tabAction('select_inner_tab', { label: tab.label, id: inner.id },
        `Contenedor ${posOf(tab)}: tab ${idx + 1}.`).then(closePanel);
    });
    row.appendChild(pick);
    if (inner.id !== 0) {
      const close = document.createElement('button');
      close.type = 'button'; close.className = 'tabs-menu-close'; close.textContent = '✕';
      close.title = `Cerrar tab ${idx + 1} (la sesión se guarda)`;
      close.addEventListener('click', () => {
        void tabAction('close_inner_tab', { label: tab.label, id: inner.id },
          `Tab ${idx + 1} cerrada.`).then(() => renderTabsPanel());
      });
      row.appendChild(close);
    }
    menu.appendChild(row);
  });
  // v0.15: lo que salió de la fila única del toolbar vive aquí:
  // URL editable (Enter navega solo este contenedor) y acciones.
  const urlHead = document.createElement('div');
  urlHead.className = 'tabs-menu-head'; urlHead.textContent = 'URL de este contenedor';
  menu.appendChild(urlHead);
  const urlRow = document.createElement('div'); urlRow.className = 'tabs-menu-row';
  const urlInput = document.createElement('input');
  urlInput.type = 'text'; urlInput.className = 'tab-url tabs-menu-url';
  urlInput.value = activeUrl(tab); urlInput.title = activeUrl(tab);
  urlInput.spellcheck = false; urlInput.autocomplete = 'off';
  urlInput.setAttribute('aria-label', `URL de la pestaña ${tab.slot}`);
  urlInput.addEventListener('focus', () => urlInput.select());
  urlInput.addEventListener('keydown', (event) => {
    event.stopPropagation();
    if (event.key === 'Enter') {
      const next = urlInput.value.trim();
      if (next) void tabAction('navigate_tab', { label: activeLabel(tab), url: next },
        `Pestaña ${tab.slot} navegando a ${next}`).then(closePanel);
    } else if (event.key === 'Escape') { urlInput.value = activeUrl(tab); urlInput.blur(); }
  });
  const goBtn = document.createElement('button');
  goBtn.type = 'button'; goBtn.className = 'tabs-menu-add'; goBtn.textContent = 'Ir';
  goBtn.addEventListener('click', () => {
    const next = urlInput.value.trim();
    if (next) void tabAction('navigate_tab', { label: activeLabel(tab), url: next },
      `Pestaña ${tab.slot} navegando a ${next}`).then(closePanel);
  });
  urlRow.append(urlInput, goBtn);
  menu.appendChild(urlRow);
  const actionsHead = document.createElement('div');
  actionsHead.className = 'tabs-menu-head'; actionsHead.textContent = 'Contenedor';
  menu.appendChild(actionsHead);
  const isSolo = WINDOW_LABEL.startsWith('solo-');
  const noteCount = tab.notes?.length ?? 0;
  const actions: [string, () => void][] = [
    [isSolo ? '↩ Devolver a su ventana de origen' : '🪟 Ventana independiente',
      () => { void toggleContainerWindow(tab).then(closePanel); }],
    ['👥 Grupo independiente', () => { void createGroupFromTab(tab).then(closePanel); }],
    [`📝 Notas${noteCount ? ` (${noteCount})` : ''}`, () => void openNotesDialog(tab)],
    [`+ Acercar zoom (ahora ${Math.round(tab.zoom * 100)}%)`, () => void tabAction('set_tab_zoom',
      { label: tab.label, zoom: Math.min(2, tab.zoom + 0.1) },
      `Zoom pestaña ${tab.slot}: ${Math.round(Math.min(2, tab.zoom + 0.1) * 100)}%.`)],
    ['− Alejar zoom', () => void tabAction('set_tab_zoom',
      { label: tab.label, zoom: tab.zoom - 0.1 },
      `Zoom pestaña ${tab.slot}: ${Math.round(Math.max(0.5, tab.zoom - 0.1) * 100)}%.`)],
    ['← Atrás', () => void tabAction('tab_history', { label: activeLabel(tab), direction: 'back' }, `Pestaña ${tab.slot}: atrás.`)],
    ['→ Adelante', () => void tabAction('tab_history', { label: activeLabel(tab), direction: 'forward' }, `Pestaña ${tab.slot}: adelante.`)],
    [tab.suspended ? '▶ Reanudar pestaña' : '⏸ Suspender pestaña', () => void tabAction('suspend_tab',
      { label: tab.label, suspend: !tab.suspended },
      tab.suspended ? `Pestaña ${tab.slot} reanudada.` : `Pestaña ${tab.slot} suspendida.`)],
    [tab.muted ? '🔊 Quitar silencio' : '🔇 Silenciar pestaña', () => void tabAction('set_tab_muted',
      { label: tab.label, muted: !tab.muted },
      tab.muted ? `Pestaña ${tab.slot} con sonido.` : `Pestaña ${tab.slot} silenciada.`)],
    ['⧉ Copiar URL', () => {
      void navigator.clipboard.writeText(activeUrl(tab))
        .then(() => showMessage(`URL copiada: ${activeUrl(tab)}`, false))
        .catch(() => showMessage(`URL pestaña ${tab.slot}: ${activeUrl(tab)}`, false));
    }],
    ['↗ Abrir en navegador externo', () => {
      void invoke('open_external', { url: activeUrl(tab) })
        .then(() => showMessage(`Pestaña ${tab.slot} abierta en el navegador externo.`, false))
        .catch((error: unknown) => showMessage(String(error), true));
    }],
    ['⌫ Borrar cookies y datos', () => void tabAction('clear_tab_data', { label: tab.label },
      `Datos de la pestaña ${tab.slot} borrados; empieza limpio.`)],
  ];
  actions.forEach(([text, run]) => {
    const btn = document.createElement('button');
    btn.type = 'button'; btn.className = 'tabs-menu-pick'; btn.textContent = text;
    btn.addEventListener('click', run);
    menu.appendChild(btn);
  });
  const add = document.createElement('button');
  add.type = 'button'; add.className = 'tabs-menu-add'; add.textContent = '+ Nueva tab';
  add.addEventListener('click', () => {
    void tabAction('open_inner_tab', { label: tab.label, url: layout?.default_url ?? null },
      `Nueva tab en contenedor ${posOf(tab)} (misma sesión).`).then(closePanel);
  });
  menu.appendChild(add);
  box.replaceChildren(menu);
}
document.addEventListener('click', (event) => {
  if (tabsMenuEl && !(event.target as HTMLElement).closest('.tabs-menu, .tabs-menu-btn')) {
    void closeTabsMenu();
  }
});
document.addEventListener('keydown', (event) => {
  if (event.key === 'Escape' && tabsMenuEl) void closeTabsMenu();
});
let resizeRaf = 0;
window.addEventListener('resize', () => {
  if (tabsMenuEl) void closeTabsMenu();
  // v0.12.0 estabilidad resize: un relayout por frame, sin tormenta de reflows.
  if (resizeRaf) return;
  resizeRaf = window.requestAnimationFrame(() => { resizeRaf = 0; positionHeaders(); });
});

/** Footer POR CONTENEDOR (Damian 2026-12-23): reemplaza el dock
 * global de abajo. Cada contenedor trae los mismos controles
 * compactos con icono+texto corto; son acciones de la ventana
 * (Tarjetas/Lista/Grupos/Herramientas/Live/Todas/idioma/scroll y
 * actualizar % de uso), así que funcionan igual desde cualquier
 * contenedor. En celdas angostas queda solo el icono (tooltip
 * con el nombre completo). */
function cellFooterAction(action: string): void {
  if (action === 'usage') { void refreshUsage(); return; }
  if (action === 'lang') { toggleLanguage(); return; }
  const map: Record<string, string> = {
    cards: 'toggle-cards', list: 'toggle-list', groups: 'open-groups',
    tools: 'open-tools', live: 'open-live', all: 'back-all-tabs',
    up: 'scroll-up', down: 'scroll-down',
  };
  const id = map[action];
  if (id) document.getElementById(id)?.click();
}
function buildCellFooter(tab: TabInfo): HTMLElement {
  const footer = document.createElement('nav');
  footer.className = 'cell-footer';
  footer.setAttribute('aria-label', t(`Acciones rápidas del contenedor ${posOf(tab)}`, `Quick actions for container ${posOf(tab)}`));
  // Sin % Uso aqui: el chip del toolbar (ej. radiosfbl 10%) ya
  // es ese boton y Tabs vive una sola vez en el toolbar; nada
  // duplicado en la franja muerta.
  const items: [string, string, string, string][] = [
    ['cards', '⊞', 'Tarjetas', 'Ver tarjetas de los bots'],
    ['list', '☰', 'Lista', 'Ver lista de bots'],
    ['groups', '👥', 'Grupos', 'Abrir grupos de bots'],
    ['tools', '🛠', 'Herramientas', 'Abrir herramientas'],
    ['live', '🔴', 'Live', 'Abrir Live'],
    ['all', '↩', 'Todas', 'Regresar a todas las tabs'],
    ['lang', hubLang === 'en' ? 'ES' : 'EN', '', 'Cambiar idioma / Switch language'],
    ['up', '▲', 'Subir', 'Subir una fila en la cuadrícula'],
    ['down', '▼', 'Bajar', 'Bajar una fila en la cuadrícula'],
  ];
  for (const [action, icon, label, title] of items) {
    const btn = document.createElement('button');
    btn.type = 'button';
    btn.className = `cell-footer-btn${action === 'lang' ? ' cell-footer-lang' : ''}`;
    btn.dataset.action = action;
    btn.title = title;
    btn.setAttribute('aria-label', title);
    if (action === 'lang') {
      btn.textContent = icon;
    } else {
      const ic = document.createElement('span'); ic.className = 'cell-footer-icon'; ic.textContent = icon;
      const tx = document.createElement('span'); tx.className = 'cell-footer-text'; tx.textContent = label;
      btn.append(ic, tx);
    }
    btn.addEventListener('click', (event) => {
      event.stopPropagation();
      cellFooterAction(action);
    });
    footer.appendChild(btn);
  }
  return footer;
}

/** Dibuja los encabezados alineados con las celdas que Rust posiciona. */
function renderHeaders(): void {
  const allTabs = layout?.tabs ?? [];
  // v0.7.1: cuadrícula filtrada por el grupo elegido.
  const tabs = visibleTabs();
  countEl.textContent = String(allTabs.length);
  restoreGridEl.hidden = !layout?.focused_label
    || !tabs.some((t) => t.label === layout?.focused_label);
  emptyEl.style.display = tabs.length === 0 ? 'block' : 'none';
  if (tabs.length === 0) {
    if (allTabs.length > 0) {
      const active = activeGroup();
      emptyEl.innerHTML = '';
      const span = document.createElement('span');
      span.textContent = `Sin bots de ${active?.name ?? 'ese grupo'} en esta ventana. Elige Todos para ver los ${allTabs.length}, o abre su ventana con ↗ Ventana de grupo.`;
      emptyEl.appendChild(span);
    }
    headersEl.replaceChildren();
    return;
  }
  // Suavidad (v0.6.4): construir todo fuera del DOM y pegarlo de una
  // vez; con 25-50 pestañas evita cientos de reflows por render.
  const frag = document.createDocumentFragment();
  cellCache.clear();
  const focusedIdx = tabs.findIndex((t) => t.label === layout?.focused_label);

  tabs.forEach((tab, i) => {
    const isFocused = i === focusedIdx;
    // Borde morado de la celda completa (v0.4.0). Va en la capa de
    // control, debajo del webview nativo: el borde queda en el hueco
    // (GAP) alrededor del webview y por eso se ve completo.
    // Borde recortado al área visible (v0.6.5): antes el marco se
    // salía por arriba y tapaba la barra de control al hacer scroll.
    const frame = document.createElement('div');
    const matches = tabMatches(tab);
    frame.className = `tab-frame${isFocused ? ' focused' : ''}${searchQuery && matches ? ' match' : ''}`;
    frame.dataset.loading = tab.suspended
      ? `${displayName(tab)} · ⏸ en cola de carga progresiva — carga solo en orden, ▶ para adelantar`
      : `${displayName(tab)} · ⏳ cargando… si tarda, ↻ en su toolbar de abajo`;
    frame.style.borderColor = tab.color || groupById(tab.group_id)?.color || '';
    frag.appendChild(frame);

    const header = document.createElement('div');
    header.className = 'tab-header';

    const row1 = document.createElement('div');
    row1.className = 'tab-row';
    const handle = document.createElement('span');
    handle.className = 'drag-handle';
    handle.textContent = '⠿';
    handle.title = `Arrastra para reorganizar la pestaña ${posOf(tab)}`;
    handle.setAttribute('aria-label', handle.title);
    handle.draggable = true;
    handle.addEventListener('dragstart', (event) => {
      dragTabLabel = tab.label;
      event.dataTransfer?.setData('text/plain', tab.label);
      if (event.dataTransfer) event.dataTransfer.effectAllowed = 'move';
    });
    handle.addEventListener('dragend', () => { dragTabLabel = ''; });
    row1.appendChild(handle);
    const posInput = document.createElement('input');
    posInput.type = 'number';
    posInput.className = 'tab-pos';
    posInput.min = '1';
    posInput.max = String(allTabs.length);
    posInput.value = String(posOf(tab));
    posInput.title = `Número de pestaña: escribe otro lugar (1-${allTabs.length}) y Enter para moverla`;
    posInput.setAttribute('aria-label', posInput.title);
    posInput.addEventListener('click', (event) => event.stopPropagation());
    posInput.addEventListener('focus', () => posInput.select());
    posInput.addEventListener('keydown', (event) => {
      event.stopPropagation();
      if (event.key === 'Enter') {
        const next = Number(posInput.value);
        posInput.blur();
        void moveTabTo(tab, next);
      } else if (event.key === 'Escape') {
        posInput.value = String(posOf(tab));
        posInput.blur();
      }
    });
    posInput.addEventListener('blur', () => {
      const next = Number(posInput.value);
      if (next && next !== posOf(tab)) void moveTabTo(tab, next);
      else posInput.value = String(posOf(tab));
    });
    row1.appendChild(posInput);
    makeDropTarget(header, tab);
    // v0.6.19: sin círculo de iniciales/pfp en el contenedor; el nombre ya está en el título (pidió Damian). La pfp sigue en Lista.
    const title = document.createElement('span');
    title.className = 'tab-title';
    const account = accountOf(tab);
    // v0.8.1 nombre COMPLETO y legible: solo el nombre del bot en
    // el título (antes nombre+cuenta+grupo+tag se truncaba a
    // "Pes…"); cuenta/grupo/tag viven en el tooltip y en Lista.
    title.textContent = displayName(tab);
    title.title = `${displayName(tab)}${account ? ` (${account})` : ''} — ${tab.url} · Doble clic para renombrar`;
    title.setAttribute('aria-label', title.title);
    // v0.7.0 renombrar contenedor: doble clic en el nombre lo vuelve
    // editable (Enter/guarda al salir, Esc cancela, vacío = cuenta).
    // El nombre manual persiste y la detección automática no lo pisa.
    title.addEventListener('dblclick', () => {
      const input = document.createElement('input');
      input.type = 'text';
      input.className = 'tab-rename-input';
      input.value = tab.name?.trim() || displayName(tab);
      input.maxLength = 120;
      input.title = 'Nombre del contenedor: Enter guarda, Esc cancela, vacío vuelve a la cuenta';
      input.setAttribute('aria-label', input.title);
      title.replaceWith(input);
      input.focus();
      input.select();
      let done = false;
      const finish = (save: boolean): void => {
        if (done) return;
        done = true;
        const next = input.value.trim();
        input.replaceWith(title);
        if (save && next !== (tab.name?.trim() ?? '')) {
          void tabAction('set_tab_meta',
            { label: tab.label, name: next, tag: tab.tag ?? '', color: tab.color ?? '' },
            next ? `Contenedor renombrado: ${next}.` : 'Nombre borrado; se muestra la cuenta.');
        }
      };
      input.addEventListener('click', (event) => event.stopPropagation());
      input.addEventListener('keydown', (event) => {
        event.stopPropagation();
        if (event.key === 'Enter') finish(true);
        else if (event.key === 'Escape') finish(false);
      });
      input.addEventListener('blur', () => finish(true));
    });
    const statusDot = document.createElement('span');
    const isLive = liveRunningLabels.has(tab.label);
    statusDot.className = `status-dot${isLive ? ' live' : tab.suspended ? ' suspended' : ' active'}`;
    statusDot.title = isLive ? 'En vivo ahora' : tab.suspended ? 'Suspendido' : 'Activo';
    statusDot.setAttribute('aria-label', statusDot.title);
    row1.appendChild(statusDot);
    row1.appendChild(title);
    // Chip % uso semanal muse.ai de ESTE contenedor (clic =
    // actualizar todos; ronda escalonada en Rust, sin prisa).
    const usageChip = document.createElement('button');
    usageChip.type = 'button';
    usageChip.className = 'usage-chip';
    usageChip.dataset.usageLabel = tab.label;
    usageChip.textContent = usageChipText(tab.label);
    usageChip.title = usageChipTitle(tab.label);
    const usageEntry = usageByLabel.get(tab.label);
    usageChip.classList.toggle('unknown', !usageEntry);
    usageChip.classList.toggle('pace-ok', !!usageEntry && paceState(usageEntry) === 'ok');
    usageChip.classList.toggle('pace-over', !!usageEntry && paceState(usageEntry) === 'over');
    usageChip.setAttribute('aria-label', usageChip.title);
    usageChip.addEventListener('click', (event) => {
      event.stopPropagation();
      void refreshUsage();
    });
    row1.appendChild(usageChip);

    // v0.8.1: tabs internas en MENÚ DROPDOWN compacto (Damian:
    // los chips 1 2 3 + tab ocupaban el header y empujaban el
    // nombre). Un solo botón "Tabs n ▾"; el menú lista las tabs
    // (activa marcada), ✕ cierra y "+ Nueva tab" al final. Misma
    // sesión compartida, persistencia y límite de siempre.
    const innerCount = innerList(tab).length;
    const tabsBtn = headerButton(
      `Tabs ${innerCount} ▾`,
      `Tabs internas de este contenedor (${innerCount}, misma sesión): cambiar, cerrar o abrir nueva`,
      () => void toggleTabsMenu(tab, tabsBtn),
    );
    tabsBtn.className = 'tab-btn tabs-menu-btn';
    tabsBtn.setAttribute('aria-haspopup', 'menu');
    row1.appendChild(tabsBtn);
    // v0.8.1: 🪟 ventana independiente, 👥 grupo y 📝 notas viven
    // en el menú Tabs ▾ (acciones del contenedor): el header queda
    // limpio y el nombre completo cabe en columnas angostas.
    // v0.15 UNA sola fila compacta (40px): número, estado,
    // nombre legible, chip % uso UNA vez, Tabs UNA vez,
    // recargar, enfocar, cerrar. Zoom, navegación, URL editable,
    // suspender, silenciar, copiar/abrir URL y borrar datos
    // viven en el panel Tabs (acciones del contenedor), sin
    // duplicar chips ni saturar la franja.
    row1.appendChild(headerButton('↻', `Recargar pestaña ${tab.slot}`, () =>
      void tabAction('refresh_tab', { label: activeLabel(tab) }, `Pestaña ${tab.slot} recargada.`)));
    row1.appendChild(
      headerButton(
        isFocused ? '⊞' : '⛶',
        isFocused
          ? 'Volver a la cuadrícula normal'
          : `Hacer grande la pestaña ${tab.slot} y chicas las demás`,
        () =>
          void tabAction(
            'set_focus',
            { label: tab.label },
            isFocused
              ? 'Cuadrícula restaurada.'
              : `Pestaña ${tab.slot} enfocada; clic en Restaurar para volver.`,
          ),
      ),
    );
    row1.appendChild(
      headerButton('✕', `Cerrar pestaña ${tab.slot} (la sesión se guarda)`, () =>
        void tabAction(
          'close_tab',
          { label: tab.label },
          `Pestaña ${tab.slot} cerrada; su sesión queda guardada.`,
        ),
      ),
    );
    row1.setAttribute('aria-label', 'Contenedor: número, nombre, uso, tabs internas y vista');
    header.append(row1);

    frag.appendChild(header);
    const footer = buildCellFooter(tab); // v0.15 no se monta: sin footer, una fila
    cellCache.set(tab.label, { frame, header, footer });
  });
  headersEl.replaceChildren(frag);
  positionHeaders();
}

/** v0.6.10 scroll suave: reposiciona elementos ya construidos sin
 * reconstruir DOM (antes cada frame de rueda recreaba 25-50 headers
 * con inputs/botones: brincos y desync con las webviews nativas). */
function positionHeaders(): void {
  const tabs = visibleTabs();
  // v0.8.1 GEOMETRÍA AUTORITATIVA: los headers se dibujan con los
  // rects EXACTOS que Rust usa para los webviews nativos (misma
  // fuente de verdad). Antes TS recalculaba por su cuenta y
  // cualquier divergencia (toolkit, scroll, resize) desfasaba
  // header vs webview y la fila 2 quedaba tapada en casi todos.
  // Fallback local solo si Rust aún no mandó geometría.
  const geom = layout?.geometry;
  // v0.8.2: el alto del toolkit también viene de Rust (bar_h).
  // Si el CSS var local difiere del bar_h con el que Rust puso
  // los webviews, los headers HTML se dibujan corridos y el
  // webview nativo tapa la fila 2. Una sola fuente de verdad.
  if (geom && !IS_PANEL) {
    const want = `${geom.bar_h}px`;
    if (document.documentElement.style.getPropertyValue('--control-bar-height') !== want) {
      document.documentElement.style.setProperty('--control-bar-height', want);
    }
  }
  const geomByLabel = geom && geom.cells.length === tabs.length
    ? new Map(geom.cells.map((c) => [c.label, c]))
    : null;
  const width = geomByLabel ? geom!.grid_width : gridWidth();
  // Las celdas de Rust son relativas a la cuadrícula (x=0 tras la
  // sidebar); los headers HTML viven en #headers a todo ancho, así
  // que hay que sumar grid_x o quedan bajo la sidebar/webviews y
  // los atajos del navegador no se ven (captura Damian 2027-01-02).
  const gridX = geomByLabel ? (geom!.grid_x ?? geom!.sidebar_w ?? 0) : effectiveSidebarW();
  const height = geomByLabel ? geom!.area_height : headersEl.clientHeight;
  if (!tabs.length || !width || !height) return;
  const focusedIdx = tabs.findIndex((t) => t.label === layout?.focused_label);
  const rects = geomByLabel
    ? tabs.map((t) => {
        const c = geomByLabel.get(t.label)!;
        return { x: c.x, y: c.y, w: c.w, h: c.h };
      })
    : cellRects(tabs.length, focusedIdx, width, height, layout?.preset ?? 'libre');
  const contentH = rects.reduce((m, r) => Math.max(m, r.y + r.h), 0);
  // v0.7.5: maxScroll encajado a fila completa (techo): al fondo la
  // última fila se ve entera alineada arriba, nunca cortada.
  const rh = rects[0]?.h ?? 0;
  maxScroll = focusedIdx >= 0 || !rh ? 0
    : (geomByLabel && typeof geom!.max_scroll === 'number'
      ? geom!.max_scroll
      : Math.max(0, Math.ceil((contentH - height) / rh) * rh));
  if (scrollY > maxScroll) {
    scrollY = maxScroll;
    // Avisar a Rust del recorte para que webviews y headers sigan
    // con el mismo offset (sin esto quedaban desfasados al cambiar
    // tamaño/preset/grupo).
    lastLocalScrollAt = Date.now();
    const seq = ++scrollSeq;
    void invoke<number>('set_scroll', { windowLabel: WINDOW_LABEL, scrollY })
      .then((applied) => {
        if (seq === scrollSeq && Math.abs(applied - scrollY) > 1) {
          scrollY = applied;
          positionHeaders();
        }
      })
      .catch(() => undefined);
  }
  const offset = focusedIdx >= 0 ? 0 : scrollY;
  // v0.7.1: scrollbar principal SIEMPRE visible a toda la derecha
  // (pidió Damian); sin scroll el thumb llena todo el alto.
  scrollbarEl.style.display = 'block';
  const thumbH = maxScroll > 0
    ? Math.max(40, (height / contentH) * height)
    : height;
  thumbEl.style.height = `${thumbH}px`;
  thumbEl.style.top = `${maxScroll > 0 ? (scrollY / maxScroll) * (height - thumbH) : 0}px`;
  const preview = geomByLabel || focusedIdx >= 0 ? [] : previewLabels();
  const orderIdx = new Map<string, number>();
  if (preview.length) {
    [...preview, ...tabs.filter((t) => !preview.includes(t.label)).map((t) => t.label)]
      .forEach((label, idx) => orderIdx.set(label, idx));
  }
  tabs.forEach((tab, i) => {
    const cell = cellCache.get(tab.label);
    if (!cell) return;
    const base = rects[orderIdx.get(tab.label) ?? i];
    const rect = { ...base, y: base.y - offset };
    const visible = rect.y + rect.h > 0 && rect.y < height;
    const hh = geomByLabel?.get(tab.label)?.header_h
      ?? headerHeightFor(rect.h, focusedIdx >= 0 && i !== focusedIdx);
    const matches = tabMatches(tab);
    cell.frame.className = `tab-frame${i === focusedIdx ? ' focused' : ''}${searchQuery && matches ? ' match' : ''}`;
    cell.frame.style.display = visible && !(focusedIdx >= 0 && i !== focusedIdx) ? '' : 'none'; // v0.23
    if (visible) {
      // Marco a toda la celda: el borde de grupo de 4px se ve
      // completo alrededor del header/webview (inset GAP/2).
      const fx = Math.max(gridX + rect.x, gridX);
      const fy = Math.max(rect.y, 0);
      // v0.8.6 borde completo: marco 2px adentro de la celda para
      // que el borde inferior no quede cortado por el área/webview.
      // v0.17 borde uniforme 2px: borde interno en inset 3 =
      // mismo pixel que header/webview; gap entre contenedores 6.
      cell.frame.style.left = `${fx + 2}px`;
      cell.frame.style.top = `${fy + 2}px`;
      cell.frame.style.width = `${Math.max(0, Math.min(gridX + rect.x + rect.w, gridX + width) - fx - 4)}px`;
      cell.frame.style.height = `${Math.max(0, Math.min(rect.y + rect.h, height) - fy - 4)}px`;
    }
    // ORDEN DAMIAN 2026-12-26 por fila: pagina del navegador
    // ARRIBA, abajo espacio muerto con toolbar FIJO ahi (header
    // 2 filas + footer = franja reservada que Rust descuenta del
    // webview), abajo el siguiente contenedor. Toolbar nunca
    // encima del chat, sin encime ni flicker de hover.
    const focusedSide = focusedIdx >= 0 && i !== focusedIdx;
    const footerTop = rect.y + rect.h - GAP / 2 - CELL_FOOTER_HEIGHT;
    const showFooter = CELL_FOOTER_HEIGHT > 0 && visible && !focusedSide && rect.h >= CELL_FOOTER_MIN_CELL_H
      && footerTop >= 0 && footerTop + CELL_FOOTER_HEIGHT <= height + 1;
    const footerReserve = !focusedSide && rect.h >= CELL_FOOTER_MIN_CELL_H ? CELL_FOOTER_HEIGHT : 0;
    const headerTop = rect.y + GAP / 2; // v0.27 toolbar arriba
    const showHeader = visible && !focusedSide && headerTop < height && headerTop + hh > 0; // v0.23 sin tira de en medio
    cell.header.style.display = showHeader ? '' : 'none';
    if (showHeader) {
      cell.header.classList.toggle('compact', hh < HEADER_HEIGHT);
      cell.header.classList.toggle('narrow', rect.w <= 420);
      cell.header.classList.toggle('narrow2', rect.w < 220);
      cell.header.style.left = `${gridX + rect.x + GAP / 2}px`;
      cell.header.style.top = `${headerTop}px`;
      cell.header.style.width = `${Math.max(0, Math.min(rect.w - GAP, gridX + width - (gridX + rect.x + GAP / 2)))}px`;
      cell.header.style.height = `${hh}px`; // v0.17 franja exacta, sin vacío
    }
    cell.footer.style.display = showFooter ? '' : 'none';
    if (showFooter) {
      cell.footer.classList.toggle('narrow', rect.w < 560);
      cell.footer.classList.toggle('tiny', rect.w < 380);
      cell.footer.style.left = `${gridX + rect.x + GAP / 2}px`;
      cell.footer.style.top = `${footerTop}px`;
      cell.footer.style.width = `${Math.max(0, Math.min(rect.w - GAP, gridX + width - (gridX + rect.x + GAP / 2)))}px`;
      cell.footer.style.height = `${CELL_FOOTER_HEIGHT}px`;
    }
  });
  syncScrollArrows(); // v0.9.2 antes solo en applyScroll: quedaban disabled
}


/** v0.9.0 vista cuadriculada reconocimiento: tarjeta por bot con
 * logo/avatar propio, nombre, grupo y estado; clic enfoca/abre.
 * También es la pila derecha del enfoque (antes 25 webviews
 * apiladas vacías). Botón Vista normal regresa. */
function renderCards(): void {
  const el = document.getElementById('cards-overlay') as HTMLElement | null;
  const host = document.getElementById('cards-grid-host') as HTMLElement | null;
  const back = document.getElementById('back-normal') as HTMLElement | null;
  if (!el || IS_PANEL) return;
  const tabs = visibleTabs();
  const focused = layout?.focused_label;
  const side = !!focused && !layout?.cards_mode && layout?.cards_panel_open !== false;
  const reopen = document.getElementById('cards-reopen') as HTMLElement | null;
  if (reopen) reopen.hidden = !(!!focused && !layout?.cards_mode && layout?.cards_panel_open === false);
  const show = !!layout?.cards_mode || side;
  el.hidden = !show;
  if (back) back.hidden = !layout?.cards_mode;
  if (!show) { host?.replaceChildren(); return; }
  el.classList.toggle('side', side);
  const list = side ? tabs.filter((t) => t.label !== focused) : tabs;
  const grid = document.createElement('div'); grid.className = 'cards-grid';
  for (const tab of list) {
    const card = document.createElement('button'); card.type = 'button'; card.className = 'bot-card';
    if (tab.color) card.style.borderColor = tab.color;
    const name = document.createElement('b'); name.textContent = `${posOf(tab)}. ${displayName(tab)}`;
    const meta = document.createElement('small');
    meta.textContent = [groupById(tab.group_id)?.name, accountOf(tab)].filter(Boolean).join(' · ') || t('Sin grupo','No group');
    const estado = document.createElement('span'); estado.className = 'estado';
    estado.textContent = tab.suspended ? t('⏸ Suspendida','⏸ Suspended') : t('● Activa','● Active');
    card.append(avatarEl(tab), name, meta, estado);
    card.addEventListener('click', () => void tabAction('set_focus', { label: tab.label }, `${displayName(tab)} enfocado; ↩ Todas las tabs para regresar.`));
    grid.appendChild(card);
  }
  (host ?? el).replaceChildren(grid);
}
let lastLayoutSig = '';
let refreshInFlight: Promise<void> | null = null;
let refreshQueuedForce = false;
async function refreshLayout(force = false, forceUrlSync = false): Promise<void> {
  // v0.9.6 anti-crash: nunca dos refresh a la vez; se coalesce el último.
  if (refreshInFlight) { refreshQueuedForce = refreshQueuedForce || force; return refreshInFlight; }
  refreshInFlight = refreshLayoutInner(force, forceUrlSync).finally(() => { refreshInFlight = null; if (refreshQueuedForce) { refreshQueuedForce = false; void refreshLayout(true); } });
  return refreshInFlight;
}
async function refreshLayoutInner(force = false, forceUrlSync = false): Promise<void> {
  try {
    const next = await invoke<LayoutInfo>('get_layout', { windowLabel: WINDOW_LABEL, forceUrlSync });
    // v0.19: si veníamos con cuentas y llega vacío sin cierre
    // explícito confirmado, es transitorio/accidental: conservar
    // último bueno, reintentar, nunca pintar 0 ni rooms en 0.
    const prevCount = lastGoodLayout?.tabs.length ?? layout?.tabs.length ?? 0;
    const explicit = Date.now() - explicitCloseAt < 15000;
    if (next.tabs.length === 0 && prevCount >= 5 && !explicit && emptyLayoutStrikes < 3) {
      emptyLayoutStrikes += 1;
      layout = lastGoodLayout ?? layout;
      showMessage(t(`Ojo: llegó un estado vacío transitorio; conservo tus ${prevCount} cuentas y reintento.`, `Transient empty state ignored; keeping your ${prevCount} accounts and retrying.`), true);
      window.setTimeout(() => { void refreshLayout(true); }, 1200);
    } else {
      layout = next;
      if (next.tabs.length > 0) { lastGoodLayout = next; emptyLayoutStrikes = 0; }
      if (explicit && next.tabs.length === 0) { lastGoodLayout = null; emptyLayoutStrikes = 0; }
    }
  } catch {
    // La barra sigue usable aunque falle la consulta.
  }
  if (layout && !IS_PANEL && Date.now() - lastLocalScrollAt > 1500 && Math.abs((layout.scroll_y ?? 0) - scrollY) > 2) {
    scrollY = layout.scroll_y ?? 0;
    positionHeaders();
  }
  if (!IS_PANEL) void refreshLiveRunning();
  if (layout) { syncPresetControls(layout.preset); syncColumns(layout.columns ?? 0, layout.rows ?? 0); }
  if (layout) syncGlobalZoom(layout.tabs);
  // v0.6.21: estado colapsado/expandido persistido por ventana.
  // v0.15 topbar mínima por defecto: migración una vez a la
  // franja de una fila; ▼ Más expande el toolkit completo y esa
  // elección ya se respeta (persistida por ventana en Rust).
  if (!IS_PANEL && layout && typeof layout.toolkit_collapsed === 'boolean') {
    let migrated = true;
    try {
      migrated = !!localStorage.getItem('musehub-topbar-v015');
      if (!migrated) localStorage.setItem('musehub-topbar-v015', '1');
    } catch { /* ok */ }
    if (!migrated && !layout.toolkit_collapsed) void setToolkitCollapsed(true);
    else if (!toolkitSyncing && layout.toolkit_collapsed !== toolkitCollapsed) {
      applyToolkit(layout.toolkit_collapsed);
    }
  }
  if (layout?.default_url && document.activeElement !== urlInput && !urlInput.dataset.touched) {
    urlInput.value = layout.default_url;
  }
  const defaultUrlEl = document.getElementById('default-url') as HTMLInputElement | null;
  if (layout?.default_url && defaultUrlEl && document.activeElement !== defaultUrlEl) {
    defaultUrlEl.value = layout.default_url;
  }
  // Suavidad (v0.6.4): si nada cambió, no reconstruir los encabezados.
  // Antes se redibujaban todas las pestañas cada 1.5 s aunque estuviera
  // quieto: con muchas pestañas eso se sentía como trabones periódicos.
  const sig = layout
    ? `${layout.preset}|${layout.columns ?? 0}|${layout.restore_last_window_only ? 1 : 0}|${layout.focused_label ?? ''}|${layout.cards_mode ? 1 : 0}|${layout.active_group_id ?? ''}|${(layout.search_preview_labels ?? []).join(',')}|${(layout.groups ?? []).map((g) => `${g.id}:${g.name}:${g.color}:${g.here}/${g.total}`).join(',')}|${layout.tabs.map((t) => `${t.label}:${t.position ?? t.slot}:${t.zoom}:${t.url}:${t.name ?? ''}:${t.account ?? ''}:${t.avatar_url ?? ''}:${t.tag ?? ''}:${t.group_id ?? ''}:${t.color ?? ''}:${t.muted ? 1 : 0}:${t.suspended ? 1 : 0}:${t.inner_active ?? 0}:${(t.inner_tabs ?? []).map((x) => `${x.id}=${x.url}`).join('/')}:${t.notes?.length ?? 0}/${t.notes?.[t.notes.length - 1]?.id ?? 0}`).join(',')}`
    : '';
  const editingUrl = document.activeElement?.classList.contains('tab-url')
    || document.activeElement?.classList.contains('tab-pos')
    || document.activeElement?.classList.contains('tab-rename-input')
    || document.activeElement?.classList.contains('list-name-input');
  const layoutChanged = force || sig !== lastLayoutSig;
  if (!editingUrl && layoutChanged) {
    renderHeaders();
    lastLayoutSig = sig; // tras render ok: si lanza, el sondeo reintenta
    if (listMode) renderListPanel();
  }
  updateSearchCount();
  // v0.9.10: tarjetas/chips solo si el layout cambió (antes se
  // reconstruía el DOM de tarjetas en cada sondeo aunque nada
  // hubiera cambiado).
  if (layoutChanged) {
    renderCards();
    renderGroupChips();
    if (drawerOpen) renderSidebar();
  }
  if (IS_PANEL && PANEL_KIND === 'groups') renderGroupsPanel();
}

async function open(count: number): Promise<void> {
  try {
    const opened = await invoke<number>('open_tabs', {
      windowLabel: WINDOW_LABEL,
      url: urlInput.value,
      count,
    });
    const max = layout?.max_tabs ?? 50;
    showMessage(
      opened < count
        ? `Se abrieron ${opened} y llegaste al límite de ${max} pestañas.`
        : opened === 1
          ? 'Pestaña abierta; si ese slot tenía sesión, la recuperó.'
          : `${opened} pestañas abiertas, cada una con su sesión guardada.`,
      false,
    );
  } catch (error) {
    showMessage(String(error), true);
  }
  await refreshLayout();
}

// v0.9.6: número escribible en vez de +5/+10/+20.
const openCountEl = document.getElementById('open-count') as HTMLInputElement | null;
const openNBtn = document.getElementById('open-n') as HTMLButtonElement | null;
function openCount(): number { const n = Math.trunc(Number(openCountEl?.value)); return Number.isFinite(n) ? Math.min(50, Math.max(1, n)) : 1; }
function syncOpenN(): void { if (openNBtn) openNBtn.textContent = `＋ Abrir ${openCount()}`; }
openCountEl?.addEventListener('input', syncOpenN);
openCountEl?.addEventListener('keydown', (e) => { if (e.key === 'Enter') void open(openCount()); });
openNBtn?.addEventListener('click', () => { if (openCountEl) openCountEl.value = String(openCount()); syncOpenN(); void open(openCount()); });
syncOpenN();
document.getElementById('open-more')?.addEventListener('click', () => document.getElementById('open-tools')?.click());

let closeAllArmedUntil = 0;
document.getElementById('close-all')?.addEventListener('click', (event) => {
  const btn = event.currentTarget as HTMLButtonElement;
  // v0.19: Cerrar todas NUNCA de un clic (toolbar encimada junto a
  // Ajustes cerraba las 29). Primer clic arma, segundo confirma.
  if (Date.now() > closeAllArmedUntil) {
    closeAllArmedUntil = Date.now() + 6000;
    const old = btn.textContent;
    btn.textContent = t('¿Seguro? Clic otra vez', 'Sure? Click again');
    btn.classList.add('armed');
    showMessage(t(`¿Cerrar las ${layout?.tabs.length ?? 0} pestañas? Clic otra vez en Cerrar todas para confirmar. Quedan restaurables en Historial.`, `Close all ${layout?.tabs.length ?? 0} tabs? Click again to confirm. They stay restorable in History.`), true);
    window.setTimeout(() => { btn.textContent = old; btn.classList.remove('armed'); }, 6000);
    return;
  }
  closeAllArmedUntil = 0;
  explicitCloseAt = Date.now();
  void invoke<number>('close_all', { windowLabel: WINDOW_LABEL })
    .then(() =>
      showMessage(
        'Todas cerradas. Las sesiones quedan guardadas para cuando reabras.',
        false,
      ),
    )
    .catch((error: unknown) => showMessage(String(error), true))
    .finally(() => void refreshLayout());
});

urlInput.addEventListener('input', () => { urlInput.dataset.touched = '1'; });
urlInput.addEventListener('keydown', (event) => {
  if (event.key === 'Enter') {
    void open(1);
  }
});

const customSizeEl = document.getElementById('custom-size') as HTMLElement | null;
const customWEl = document.getElementById('custom-w') as HTMLInputElement | null;
const customHEl = document.getElementById('custom-h') as HTMLInputElement | null;
function syncPresetControls(preset: string): void {
  const custom = parseCustomPreset(preset);
  if (customSizeEl) customSizeEl.hidden = !(custom || presetEl.value === 'custom');
  if (custom) {
    if (presetEl.value !== 'custom') presetEl.value = 'custom';
    if (customWEl && document.activeElement !== customWEl) customWEl.value = String(custom.w);
    if (customHEl && document.activeElement !== customHEl) customHEl.value = String(custom.h);
  } else if (presetEl.value !== preset && presetEl.value !== 'custom') {
    presetEl.value = preset;
  }
}
let relayoutGen = 0;
function beginAtomicRelayout(): number { const g = ++relayoutGen; document.querySelector('.grid-area')?.classList.add('relayout-pending'); return g; }
function endAtomicRelayout(g: number): void { if (g === relayoutGen) requestAnimationFrame(() => document.querySelector('.grid-area')?.classList.remove('relayout-pending')); }
function applyPreset(preset: string, label: string): void {
  const gen = beginAtomicRelayout();
  scrollY = 0;
  void invoke('set_preset', { windowLabel: WINDOW_LABEL, preset })
    .then(() => showMessage(`Tamaño de celda: ${label}.`, false))
    .catch((error: unknown) => showMessage(String(error), true))
    .finally(() => void refreshLayout(true).finally(() => endAtomicRelayout(gen)));
}
function applyCustomSize(): void {
  const w = Math.round(Number(customWEl?.value));
  const h = Math.round(Number(customHEl?.value));
  if (!(w >= 160 && w <= 3840 && h >= 120 && h <= 2160)) {
    showMessage('Custom: ancho 160–3840 y alto 120–2160.', true);
    return;
  }
  applyPreset(`custom:${w}x${h}`, `Custom ${w}×${h}`);
}
presetEl.addEventListener('change', () => {
  if (presetEl.value === 'custom') {
    if (customSizeEl) customSizeEl.hidden = false;
    applyCustomSize();
    return;
  }
  if (customSizeEl) customSizeEl.hidden = true;
  applyPreset(presetEl.value, presetEl.selectedOptions[0]?.textContent ?? presetEl.value);
});
document.getElementById('custom-apply')?.addEventListener('click', applyCustomSize);
// v0.8.6 columnas Y filas libres (1-20, 0=Auto). Ambos puestos
// fuerzan Tamaño=Libre en Rust; tamaño fijo limpia Filas.
const columnsEl = document.getElementById('columns') as HTMLInputElement | null;
const rowsEl = document.getElementById('rows') as HTMLInputElement | null;
function syncColumns(columns: number, rows = 0): void {
  if (columnsEl && document.activeElement !== columnsEl) columnsEl.value = columns ? String(columns) : '';
  if (rowsEl && document.activeElement !== rowsEl) rowsEl.value = rows ? String(rows) : '';
}
function applyGrid(): void {
  const columns = Math.min(20, Math.max(0, Math.round(Number(columnsEl?.value) || 0)));
  const rows = Math.min(20, Math.max(0, Math.round(Number(rowsEl?.value) || 0)));
  const gen = beginAtomicRelayout();
  scrollY = 0;
  void invoke<[number, number, string]>('set_grid', { windowLabel: WINDOW_LABEL, columns, rows })
    .then(([, , preset]) => showMessage(columns && rows
      ? `${columns} columnas × ${rows} filas. Tamaño: Libre.`
      : `Columnas: ${columns || 'Auto'} · Filas: ${rows || 'Auto'} · Tamaño: ${preset}.`, false))
    .catch((error: unknown) => showMessage(String(error), true))
    .finally(() => void refreshLayout(true).finally(() => endAtomicRelayout(gen)));
}
columnsEl?.addEventListener('change', applyGrid);
rowsEl?.addEventListener('change', applyGrid);

// Zoom general (v0.7.2): −/+ en el toolkit mueve TODOS los
// contenedores de esta ventana un paso de 10% (cada uno conserva su
// diferencia, con tope 50–200%); clic en el % los deja todos en 100%.
// El % muestra el zoom si todos coinciden, o el rango si van mixtos.
const zoomAllOutEl = document.getElementById('zoom-all-out') as HTMLButtonElement | null;
const zoomAllInEl = document.getElementById('zoom-all-in') as HTMLButtonElement | null;
const zoomAllResetEl = document.getElementById('zoom-all-reset') as HTMLButtonElement | null;
function syncGlobalZoom(tabs: TabInfo[]): void {
  if (!zoomAllResetEl) return;
  const zooms = tabs.map((t) => Math.round(t.zoom * 100));
  const uniform = zooms.length > 0 && zooms.every((z) => z === zooms[0]);
  zoomAllResetEl.textContent = !zooms.length
    ? '100%'
    : uniform
      ? `${zooms[0]}%`
      : `${Math.min(...zooms)}–${Math.max(...zooms)}%`;
  zoomAllResetEl.title = uniform || !zooms.length
    ? 'Zoom de todos los contenedores; clic para dejarlos todos en 100%'
    : 'Los contenedores van con zoom mixto (rango); clic para dejarlos todos en 100%';
  [zoomAllOutEl, zoomAllInEl, zoomAllResetEl].forEach((el) => {
    if (el) el.disabled = zooms.length === 0;
  });
}
let zoomTimer: ReturnType<typeof setTimeout> | undefined;
let pendingZoomDelta = 0;
function applyGlobalZoom(delta: number, zoom: number | null, label: string): void {
  // v0.9.11 debounce/coalesce clics rápidos de zoom.
  if (zoom === null) {
    pendingZoomDelta += delta;
    clearTimeout(zoomTimer);
    zoomTimer = setTimeout(() => { const d = pendingZoomDelta; pendingZoomDelta = 0; applyGlobalZoom(d, 0.0001, label); }, 70);
    return;
  }
  const finalZoom = zoom === 0.0001 ? null : zoom;
  void invoke<number>('set_all_tabs_zoom', { windowLabel: WINDOW_LABEL, delta, zoom: finalZoom })
    .then((n) => showMessage(`Zoom ${label}: ${n} contenedor(es) de esta ventana.`, false))
    .catch((error: unknown) => showMessage(String(error), true))
    .finally(() => void refreshLayout(true));
}
zoomAllOutEl?.addEventListener('click', () => applyGlobalZoom(-0.1, null, '−10% en todos'));
zoomAllInEl?.addEventListener('click', () => applyGlobalZoom(0.1, null, '+10% en todos'));
zoomAllResetEl?.addEventListener('click', () => applyGlobalZoom(0, 1, '100% en todos'));
[customWEl, customHEl].forEach((el) => el?.addEventListener('keydown', (event) => {
  event.stopPropagation();
  if (event.key === 'Enter') applyCustomSize();
}));
// v0.6.21: scroll por filas local (toolkit pegado en esta ventana).
function scrollGrid(rows: number): void {
  if (IS_PANEL) return;
  applyScroll(scrollY + rows * (rowHeight() || gridAreaEl.clientHeight * 0.8));
}
// v0.7.5: rueda/trackpad acumula y salta de FILA EN FILA completa;
// jamás deja la cuadrícula a medias ni headers tapados por webviews.
let wheelAccum = 0;
let wheelResetTimer: number | undefined;
gridAreaEl.addEventListener('wheel', (event) => {
  if (IS_PANEL || maxScroll <= 0) return;
  // Diálogos/paneles dentro de la ventana principal: su scroll es
  // suyo, no de la cuadrícula que tienen detrás.
  if ((event.target as HTMLElement).closest('.link-dialog, .list-panel, .notes-pop, .tabs-dropdown')) return;
  event.preventDefault();
  const unit = event.deltaMode === 1 ? 33 : event.deltaMode === 2 ? gridAreaEl.clientHeight : 1;
  wheelAccum += event.deltaY * unit;
  window.clearTimeout(wheelResetTimer);
  wheelResetTimer = window.setTimeout(() => { wheelAccum = 0; }, 220);
  const rh = rowHeight();
  if (!rh) return;
  while (Math.abs(wheelAccum) >= 24) {
    const dir = wheelAccum > 0 ? 1 : -1;
    wheelAccum -= dir * 24;
    applyScroll(scrollY + dir * rh);
  }
}, { passive: false });
let dragStartY: number | null = null;
let dragStartScroll = 0;
thumbEl.addEventListener('pointerdown', (event) => {
  dragStartY = event.clientY;
  dragStartScroll = scrollY;
  thumbEl.setPointerCapture(event.pointerId);
});
thumbEl.addEventListener('pointermove', (event) => {
  if (dragStartY === null) return;
  const track = scrollbarEl.clientHeight - thumbEl.clientHeight;
  if (track > 0) applyScroll(dragStartScroll + ((event.clientY - dragStartY) / track) * maxScroll);
});
thumbEl.addEventListener('pointerup', () => { dragStartY = null; snapScroll(); });
scrollbarEl.addEventListener('pointerdown', (event) => {
  if (event.target === thumbEl) return;
  const rect = scrollbarEl.getBoundingClientRect();
  applyScroll(((event.clientY - rect.top) / rect.height) * maxScroll);
});
/** Selector de grupo (v0.6.5): al dar Nuevo grupo pregunta cuáles
 * pestañas existentes se lleva al grupo (se mueven con su sesión) y
 * cuántas nuevas abrir además. Los webviews nativos se ocultan para
 * que el diálogo se vea, igual que el selector de links. */
const groupDialog = document.getElementById('group-dialog') as HTMLElement;
const groupListEl = document.getElementById('group-tab-list') as HTMLElement;
const groupNewCountEl = document.getElementById('group-new-count') as HTMLInputElement;

async function closeGroupDialog(): Promise<void> {
  groupDialog.hidden = true;
  await invoke('set_tabs_visible', { windowLabel: WINDOW_LABEL, visible: true }).catch(() => undefined);
  await refreshLayout(true);
}

document.getElementById('open-group')?.addEventListener('click', () => { void openPanel('groups'); });
async function openGroupSelectorUnused(): Promise<void> {
  await refreshLayout(true, true);
  groupListEl.replaceChildren();
  const tabs = layout?.tabs ?? [];
  const gc = document.getElementById('group-tab-count'); if (gc) gc.textContent = `${tabs.length} pestaña(s) — desplázate para ver todas`;
  if (tabs.length === 0) {
    const p = document.createElement('p');
    p.className = 'group-empty';
    p.textContent = 'No hay pestañas en esta ventana; el grupo abrirá solo pestañas nuevas.';
    groupListEl.appendChild(p);
  }
  for (const tab of tabs) {
    const row = document.createElement('label');
    row.className = 'group-tab-row';
    const check = document.createElement('input');
    check.type = 'checkbox';
    check.value = tab.label;
    check.className = 'group-tab-check';
    const text = document.createElement('span');
    text.textContent = `${posOf(tab)}. ${displayName(tab)}${accountOf(tab) ? ` (${accountOf(tab)})` : ''}${groupById(tab.group_id) ? ` [${groupById(tab.group_id)?.name}]` : ''} — ${tab.url || ''}`;
    text.title = tab.url || '';
    row.append(check, text);
    groupListEl.appendChild(row);
  }
  groupNewCountEl.value = tabs.length === 0
    ? String(Number((document.getElementById('group-count') as HTMLInputElement)?.value || 4))
    : '0';
  await invoke('set_tabs_visible', { windowLabel: WINDOW_LABEL, visible: false }).catch(() => undefined);
  groupDialog.hidden = false;
}
document.getElementById('group-select-all')?.addEventListener('click', () => {
  groupListEl.querySelectorAll<HTMLInputElement>('.group-tab-check').forEach((c) => { c.checked = true; });
});
document.getElementById('group-select-none')?.addEventListener('click', () => {
  groupListEl.querySelectorAll<HTMLInputElement>('.group-tab-check').forEach((c) => { c.checked = false; });
});
document.getElementById('group-cancel')?.addEventListener('click', () => {
  void closeGroupDialog();
});
document.getElementById('group-confirm')?.addEventListener('click', async () => {
  const labels = [...groupListEl.querySelectorAll<HTMLInputElement>('.group-tab-check:checked')].map((c) => c.value);
  const count = Math.max(0, Math.min(50, Number(groupNewCountEl.value || 0)));
  groupDialog.hidden = true;
  try {
    const label = await invoke<string>('open_group_with_tabs', {
      sourceWindowLabel: WINDOW_LABEL,
      labels,
      url: urlInput.value,
      count,
    });
    showMessage(
      labels.length > 0
        ? `Grupo abierto (${label}) con ${labels.length} pestaña(s) movida(s) con su sesión${count > 0 ? ` + ${count} nueva(s)` : ''}; muévela a otra pantalla.`
        : `Grupo abierto en ventana nueva (${label}); muévela a otra pantalla.`,
      false,
    );
  } catch (error) {
    showMessage(String(error), true);
  }
  await invoke('set_tabs_visible', { windowLabel: WINDOW_LABEL, visible: true }).catch(() => undefined);
  await refreshLayout(true);
});
if (!IS_PANEL && WINDOW_LABEL !== 'main') {
  const h1 = document.querySelector('.brand h1');
  if (h1) h1.textContent = `Muse Hub · ${WINDOW_LABEL.replace('grupo-', 'Grupo ').replace('solo-', 'Contenedor ')}`;
}
// v0.7.0: cerrar la ventana independiente devuelve el contenedor a
// su origen (no queda varado invisible); si no cabe, no se cierra.
if (!IS_PANEL && WINDOW_LABEL.startsWith('solo-')) {
  // Botón visible en el toolbar para regresar (el ↩ del contenedor
  // se perdía entre controles).
  const backBtn = document.getElementById('return-solo') as HTMLButtonElement | null;
  if (backBtn) {
    backBtn.hidden = false;
    backBtn.addEventListener('click', () => {
      const tab = layout?.tabs?.[0];
      if (tab) void toggleContainerWindow(tab);
    });
  }
  void getCurrentWindow().onCloseRequested(async (event) => {
    if (returningSolo || !(layout?.tabs?.length)) return;
    event.preventDefault();
    returningSolo = true;
    try {
      await invoke('return_container_window', { windowLabel: WINDOW_LABEL });
      await getCurrentWindow().destroy().catch(() => undefined);
    } catch (error) {
      returningSolo = false;
      showMessage(`No se pudo devolver el contenedor: ${String(error)}`, true);
    }
  });
}
let resizeQueued = false;
window.addEventListener('resize', () => {
  // Headers al instante con la geometría conocida; el trabajo caro
  // (get_layout + relayout nativo) se debounce hasta que el resize
  // se asienta (v0.9.10 anti-crash: antes refreshLayout corría en
  // cada evento de un arrastre de borde).
  if (!resizeQueued) {
    resizeQueued = true;
    requestAnimationFrame(() => { resizeQueued = false; positionHeaders(); });
  }
  window.clearTimeout((window as unknown as {__rz?: number}).__rz);
  (window as unknown as {__rz?: number}).__rz = window.setTimeout(() => {
    void refreshLayout();
    void invoke('relayout_window', { windowLabel: WINDOW_LABEL }).catch(() => undefined);
  }, 250); // v0.10.0 settle más corto; nativo ya sigue en vivo
});
void refreshLayout();
// % uso por contenedor: primera ronda a los 10 s (ya asentó el
// arranque) y luego cada 15 min con la ventana visible. La ronda
// en Rust va escalonada contenedor por contenedor.
window.setTimeout(() => { if (!document.hidden) void refreshUsage(); }, 10000);
window.setInterval(() => { if (!document.hidden) void refreshUsage(); }, 15 * 60 * 1000);
// Botón % Uso de la toolbar (el footer por contenedor trae el suyo).
document.getElementById('refresh-usage')?.addEventListener('click', () => void refreshUsage());
// v0.6.21: sin flotador que espejar, sondeo tranquilo cada 4s
// (antes 2s para el espejo del flotador, que además trababa).
window.setInterval(() => {
  if (!document.hidden) {
    void refreshLayout(); void pollCommandQueue();
    // v0.8.1 auto-sanación de bounds cada sondeo, salvo con un
    // diálogo/dropdown abierto (los webviews nativos taparían el
    // HTML del diálogo si reaparecen).
    const dialogOpen = document.querySelector('.link-dialog:not([hidden])')
      || document.querySelector('.tabs-menu:not([hidden])')
      || (listMode && !IS_PANEL) || !!layout?.cards_mode;
    // v0.9.10: auto-sanación de bounds solo con foco; una ventana
    // detrás de otra app no necesita reposicionar webviews cada 20 s.
    if (!IS_PANEL && !dialogOpen && document.hasFocus()) {
      void invoke('relayout_window', { windowLabel: WINDOW_LABEL }).catch(() => undefined);
    }
  }
}, 20000); // v0.9.6 sondeo 20s

/** Actualizador (v0.4.0): revisa GitHub Releases al arrancar. Si el
 * endpoint/llave todavía son placeholders, falla en silencio. */
async function checkForUpdates(): Promise<void> {
  try {
    const { check } = await import('@tauri-apps/plugin-updater');
    const update = await check();
    if (!update) return;
    // v0.6.7: sin window.confirm (no abre en WKWebView/Tauri).
    showMessage(`Actualización ${update.version} disponible; descárgala de GitHub Releases.`, false);
  } catch {
    // Sin red, sin release o placeholder sin reemplazar: no molestar.
  }
}
if (!IS_PANEL) window.setTimeout(() => void checkForUpdates(), 15000); // v0.9.8: no competir con el arranque

/** Notas por contenedor (v0.7.9): log con fecha/hora persistente. */
function formatNoteWhen(epochSecs: number): string {
  if (!epochSecs) return 'sin fecha';
  return new Intl.DateTimeFormat('es-MX', {
    day: '2-digit', month: 'short', year: 'numeric',
    hour: '2-digit', minute: '2-digit',
  }).format(new Date(epochSecs * 1000));
}
let notesTabLabel = '';
function renderNotesList(): void {
  const list = document.getElementById('notes-list');
  const title = document.getElementById('notes-title');
  const tab = layout?.tabs.find((t) => t.label === notesTabLabel);
  if (!list || !title) return;
  title.textContent = tab ? `Notas · ${displayName(tab)}` : 'Notas';
  const notes = [...(tab?.notes ?? [])].reverse();
  if (!notes.length) {
    const p = document.createElement('p');
    p.className = 'notes-empty';
    p.textContent = 'Sin notas todavía. La primera queda con fecha y hora.';
    list.replaceChildren(p);
    return;
  }
  list.replaceChildren(...notes.map((note) => {
    const box = document.createElement('div');
    box.className = 'note-entry';
    const head = document.createElement('div');
    head.className = 'note-entry-head';
    const when = document.createElement('span');
    when.className = 'note-when';
    when.textContent = formatNoteWhen(note.created_at);
    const del = document.createElement('button');
    del.type = 'button';
    del.className = 'note-delete';
    del.textContent = 'Borrar';
    del.title = 'Borrar esta nota del log';
    del.addEventListener('click', () => {
      void invoke('delete_tab_note', { windowLabel: WINDOW_LABEL, label: notesTabLabel, id: note.id })
        .then(async () => { await refreshLayout(true); renderNotesList(); })
        .catch((e: unknown) => showMessage(String(e), true));
    });
    head.append(when, del);
    const text = document.createElement('p');
    text.className = 'note-text';
    text.textContent = note.text;
    box.append(head, text);
    return box;
  }));
}
async function openNotesDialog(tab: TabInfo): Promise<void> {
  notesTabLabel = tab.label;
  await refreshLayout(true);
  renderNotesList();
  await invoke('set_tabs_visible', { windowLabel: WINDOW_LABEL, visible: false }).catch(() => undefined);
  const dialog = document.getElementById('notes-dialog');
  if (dialog) dialog.hidden = false;
  document.getElementById('notes-input')?.focus();
}
async function closeNotesDialog(): Promise<void> {
  const dialog = document.getElementById('notes-dialog');
  if (dialog) dialog.hidden = true;
  notesTabLabel = '';
  await invoke('set_tabs_visible', { windowLabel: WINDOW_LABEL, visible: true }).catch(() => undefined);
  await refreshLayout(true);
}
async function addNoteFromInput(): Promise<void> {
  const input = document.getElementById('notes-input') as HTMLTextAreaElement | null;
  const text = input?.value.trim() ?? '';
  if (!text || !notesTabLabel) return;
  try {
    await invoke('add_tab_note', { windowLabel: WINDOW_LABEL, label: notesTabLabel, text });
    if (input) input.value = '';
    await refreshLayout(true);
    renderNotesList();
    showMessage('Nota guardada con fecha y hora.', false);
    input?.focus();
  } catch (e) {
    showMessage(String(e), true);
  }
}
document.getElementById('notes-add')?.addEventListener('click', () => void addNoteFromInput());
document.getElementById('notes-close')?.addEventListener('click', () => void closeNotesDialog());
document.getElementById('notes-input')?.addEventListener('keydown', (event) => {
  const e = event as KeyboardEvent;
  e.stopPropagation();
  if (e.key === 'Enter' && !e.shiftKey) {
    e.preventDefault();
    void addNoteFromInput();
  } else if (e.key === 'Escape') {
    void closeNotesDialog();
  }
});

// Bug v0.16: ya no hay ajuste "solo la última ventana": al abrir
// se fusionan todas las ventanas que estaban abiertas, cada grupo
// independiente, y se enfoca el grupo correcto (28/29), no la
// última separada (7).

/** Selector de links externos (v0.6.1). */
const linkDialog = document.getElementById('link-dialog') as HTMLElement;
const linkUrlEl = document.getElementById('link-dialog-url') as HTMLElement;
const linkTabSelect = document.getElementById('link-tab-select') as HTMLSelectElement;
let pendingLink = '';

async function closeLinkDialog(): Promise<void> {
  linkDialog.hidden = true;
  pendingLink = '';
  await invoke('set_tabs_visible', { windowLabel: WINDOW_LABEL, visible: true }).catch(() => undefined);
  await refreshLayout();
}

void listen<{ url: string }>('external-link', async (event) => {
  if (IS_PANEL) return;
  pendingLink = event.payload.url;
  linkUrlEl.textContent = pendingLink;
  await refreshLayout();
  linkTabSelect.replaceChildren();
  for (const tab of layout?.tabs ?? []) {
    const option = document.createElement('option');
    option.value = tab.label;
    option.textContent = `${posOf(tab)}. ${displayName(tab)}${accountOf(tab) ? ` (${accountOf(tab)})` : ''}`;
    linkTabSelect.appendChild(option);
  }
  await invoke('set_tabs_visible', { windowLabel: WINDOW_LABEL, visible: false }).catch(() => undefined);
  linkDialog.hidden = false;
});

document.getElementById('link-open-browser')?.addEventListener('click', () => {
  const url = pendingLink;
  void closeLinkDialog().then(() =>
    invoke('open_external', { url })
      .then(() => showMessage('Link abierto en el navegador predeterminado.', false))
      .catch((error: unknown) => showMessage(String(error), true)),
  );
});
document.getElementById('link-open-tab')?.addEventListener('click', () => {
  const url = pendingLink;
  const label = linkTabSelect.value;
  void closeLinkDialog().then(() =>
    invoke('navigate_tab', { windowLabel: WINDOW_LABEL, label, url })
      .then(() => showMessage('Link abierto en la pestaña elegida.', false))
      .catch((error: unknown) => showMessage(String(error), true)),
  );
});
document.getElementById('link-open-new')?.addEventListener('click', () => {
  const url = pendingLink;
  void closeLinkDialog().then(async () => {
    try {
      await invoke('open_tabs', { windowLabel: WINDOW_LABEL, url, count: 1 });
      showMessage('Link abierto en pestaña nueva de Muse Hub.', false);
    } catch (error) {
      showMessage(String(error), true);
    }
    await refreshLayout();
  });
});
document.getElementById('link-copy')?.addEventListener('click', () => {
  // v0.7.6: nomás copiar el link ajeno, sin abrirlo en ningún lado.
  const url = pendingLink;
  if (!url) return;
  void (async () => {
    try {
      await navigator.clipboard.writeText(url);
    } catch {
      // Fallback WKWebView: textarea temporal + execCommand.
      const ta = document.createElement('textarea');
      ta.value = url;
      ta.style.position = 'fixed';
      ta.style.opacity = '0';
      document.body.appendChild(ta);
      ta.select();
      const ok = document.execCommand('copy');
      ta.remove();
      if (!ok) {
        showMessage(`No pude copiar; el link es: ${url}`, true);
        return;
      }
    }
    await closeLinkDialog();
    showMessage('Link copiado.', false);
  })();
});
document.getElementById('link-cancel')?.addEventListener('click', () => {
  void closeLinkDialog();
});

/** v0.6.7: Enviar a todas/seleccionadas y herramientas. */
const broadcastTextEl = document.getElementById('broadcast-text') as HTMLInputElement;
const broadcastAllEl = document.getElementById('broadcast-all') as HTMLButtonElement;
const searchTabEl = document.getElementById('search-tab') as HTMLInputElement;
const toolsDialog = document.getElementById('tools-dialog') as HTMLElement;
const listPanelEl = document.getElementById('list-panel') as HTMLElement;
let sending = false;
function setBulkIndicator(text: string): void {
  const el = document.getElementById('broadcast-progress-indicator');
  if (!el) return;
  el.textContent = text;
  el.hidden = !text;
  el.title = text ? `Envío en lote: ${text}` : '';
}
let pendingBroadcastText = '';
let broadcastPaused = false;
const broadcastPauseEl = document.getElementById('broadcast-pause') as HTMLButtonElement;
const broadcastDelayEl = document.getElementById('broadcast-delay') as HTMLInputElement;
function dripDelaySecs(): number {
  const v = Number(broadcastDelayEl.value);
  return Number.isFinite(v) ? Math.min(60, Math.max(1, v)) : 5; // min 1s: 0 = ráfaga a 28 webviews
}
// v0.6.20: 5s por defecto (Damian: 2s era muy rápido); clave nueva
// para no heredar el 2 guardado de versiones anteriores.
broadcastDelayEl.value = String(loadJson<number>('musehub-drip-delay-v2', 5));
broadcastDelayEl.addEventListener('change', () => {
  broadcastDelayEl.value = String(dripDelaySecs());
  saveJson('musehub-drip-delay-v2', dripDelaySecs());
  void invoke('broadcast_set_delay', { delaySecs: dripDelaySecs() }).catch(() => undefined);
});
const broadcastStartAtEl = document.getElementById('broadcast-start-at') as HTMLInputElement | null;
function broadcastStartAt(): number {
  const v = Math.floor(Number(broadcastStartAtEl?.value));
  return Number.isFinite(v) && v >= 1 ? v : 1;
}
interface BroadcastCheckpointSummary {
  total: number; done: number; resume_at: number; sent: number;
  status: string; window_label: string; updated_at: number;
  preview: string; unconfirmed: boolean; running: boolean;
}
let pendingCheckpoint: BroadcastCheckpointSummary | null = null;
/** Al abrir (o tras cancelar): si quedó un envío guardado en disco,
 * ofrece reanudar desde donde quedó sin repetir confirmados. */
async function refreshBroadcastCheckpoint(): Promise<void> {
  const resumeEl = document.getElementById('broadcast-resume') as HTMLButtonElement | null;
  const discardEl = document.getElementById('broadcast-discard') as HTMLButtonElement | null;
  if (!resumeEl || !discardEl) return;
  try {
    pendingCheckpoint = await invoke<BroadcastCheckpointSummary | null>('broadcast_checkpoint_status');
  } catch {
    pendingCheckpoint = null;
  }
  const ck = pendingCheckpoint;
  const show = !!ck && !ck.running && !sending;
  resumeEl.hidden = !show;
  discardEl.hidden = !show;
  if (show && ck) {
    resumeEl.textContent = `▶ Reanudar desde el ${ck.resume_at} de ${ck.total}`;
    resumeEl.title = `Envío guardado sin terminar: ${ck.done} de ${ck.total} cubiertos, ${ck.sent} ok${ck.unconfirmed ? ', uno sin confirmar se salta para no duplicar' : ''}. Mensaje: ${ck.preview}`;
    setBulkIndicator(`${ck.done} de ${ck.total} · envío sin terminar`);
  }
}
document.getElementById('broadcast-resume')?.addEventListener('click', () => {
  if (sending || !pendingCheckpoint) return;
  const ck = pendingCheckpoint;
  sending = true;
  broadcastAllEl.disabled = true;
  void invoke<BroadcastResult>('broadcast_resume', {
    windowLabel: WINDOW_LABEL,
    delaySecs: dripDelaySecs(),
  }).then((result) => {
    showMessage(`Reanudando desde el ${(result.done ?? ck.done) + 1} de ${result.total}, uno cada ${dripDelaySecs()} s…`, false);
    setBulkIndicator(`${result.done ?? ck.done} de ${result.total}`);
    (document.getElementById('broadcast-cancel') as HTMLButtonElement).hidden = false;
    broadcastPaused = false;
    broadcastPauseEl.textContent = '⏸ Pausar';
    broadcastPauseEl.hidden = false;
    pendingBroadcastText = `Reanudado desde el ${ck.resume_at} de ${ck.total}: ${ck.preview}`;
    pendingCheckpoint = null;
    void refreshBroadcastCheckpoint();
  }).catch((error: unknown) => {
    showMessage(String(error), true);
    sending = false;
    broadcastAllEl.disabled = false;
    void refreshBroadcastCheckpoint();
  });
});
document.getElementById('broadcast-discard')?.addEventListener('click', () => {
  void invoke('broadcast_discard_checkpoint')
    .then(() => {
      pendingCheckpoint = null;
      setBulkIndicator('');
      showMessage('Envío guardado descartado.', false);
      return refreshBroadcastCheckpoint();
    })
    .catch((error: unknown) => showMessage(String(error), true));
});
let listMode = false;

function loadJson<T>(key: string, fallback: T): T {
  try {
    const raw = localStorage.getItem(key);
    return raw ? (JSON.parse(raw) as T) : fallback;
  } catch {
    return fallback;
  }
}
function saveJson(key: string, value: unknown): void {
  try { localStorage.setItem(key, JSON.stringify(value)); } catch { /* sin espacio */ }
}
function isMuseTab(tab: TabInfo): boolean {
  try {
    const host = new URL(tab.url).hostname;
    return host === 'muse.ai' || host.endsWith('.muse.ai');
  } catch {
    return false;
  }
}

interface HistoryItem { text: string; at: number; result: string }
interface ScheduledItem { id: number; text: string; at: number }
interface SavedGroup { name: string; preset: string; tabs: { url: string; name: string }[] }

async function sendBroadcast(labels: string[] | null, textOverride?: string, startAtOverride?: number): Promise<void> {
  const text = (textOverride ?? broadcastTextEl.value).trim();
  if (!text) {
    showMessage('Escribe el mensaje primero.', true);
    broadcastTextEl.focus();
    return;
  }
  if (sending) return;
  sending = true; // síncrono antes de await: doble clic/Enter no duplica
  await refreshLayout(true, true).catch(() => undefined);
  await refreshStatus(false).catch(() => undefined);
  const tabs = layout?.tabs ?? [];
  const active = activeGroup();
  const effectiveLabels = labels ?? (active
    ? tabs.filter((t) => t.group_id === active.id).map((t) => t.label)
    : null);
  const filter = (document.getElementById('broadcast-filter') as HTMLSelectElement | null)?.value ?? 'all';
  const byFilter = (t: TabInfo): boolean =>
    filter === 'idle' ? statusOf(t).key === 'free'
    : filter === 'working' ? statusOf(t).key === 'busy' : true;
  const targets = (effectiveLabels
    ? tabs.filter((t) => effectiveLabels.includes(t.label))
    : tabs).filter(byFilter);
  if (targets.length === 0) {
    showMessage(active && !labels ? `El grupo ${active.name} no tiene bots en esta ventana.` : 'No hay pestañas para enviar.', true);
    sending = false;
    return;
  }
  // v0.6.7: SIN window.confirm. En WKWebView/Tauri el confirm nativo
  // puede no abrir y devolver false en silencio: Damian daba clic en
  // Enviar a todas y no pasaba nada. El clic ya es la confirmación.
  sending = true;
  broadcastAllEl.disabled = true;
  showMessage(`Enviando a ${targets.length} pestaña(s)…`, false);
  try {
    const result = await invoke<BroadcastResult>('broadcast_message', {
      windowLabel: WINDOW_LABEL,
      message: text,
      labels: filter === 'all' ? effectiveLabels : targets.map((t) => t.label),
      delaySecs: dripDelaySecs(),
      startAt: startAtOverride ?? broadcastStartAt(),
    });
    // Gota a gota: esto solo confirma inicio; progreso y resultado
    // final llegan por evento broadcast-progress.
    showMessage(`Enviando gota a gota a ${result.total} pestaña(s), una cada ${dripDelaySecs()} s…`, false);
    setBulkIndicator(`${result.done ?? 0} de ${result.total}`);
    (document.getElementById('broadcast-cancel') as HTMLButtonElement).hidden = false;
    broadcastPaused = false;
    broadcastPauseEl.textContent = '⏸ Pausar';
    broadcastPauseEl.hidden = false;
    pendingBroadcastText = text;
  } catch (error) {
    showMessage(String(error), true);
    sending = false;
    broadcastAllEl.disabled = false;
  }
}

broadcastAllEl.addEventListener('click', () => void sendBroadcast(null));
/** v0.9.9 Lista/array: un item distinto por contenedor, en orden visible. */
function arrayTargets(): TabInfo[] {
  const tabs=[...(layout?.tabs ?? [])].sort((a,b)=>posOf(a)-posOf(b)||a.slot-b.slot);
  const selected=selectedLabels();
  if(selected.length) return tabs.filter(t=>selected.includes(t.label));
  const active=activeGroup();
  return active ? tabs.filter(t=>t.group_id===active.id) : tabs;
}
function arrayData(): {template:string;items:string[];targets:TabInfo[];messages:string[]} {
  const template=(document.getElementById('array-template') as HTMLTextAreaElement|null)?.value.trim() ?? '';
  const items=((document.getElementById('array-items') as HTMLTextAreaElement|null)?.value ?? '')
    .split(/\r?\n/).map(x=>x.trim()).filter(Boolean);
  const targets=arrayTargets();
  const messages=items.slice(0,targets.length).map((item,i)=>
    template.replaceAll('{item}',item).replaceAll('{n}',String(i+1)));
  return {template,items,targets,messages};
}
function renderArrayPreview(): boolean {
  const el=document.getElementById('array-preview'); if(!el) return false;
  const {template,items,targets,messages}=arrayData();
  if(!template){el.textContent='Escribe la plantilla, ej. Revisa {item}';return false;}
  if(!template.includes('{item}')&&!template.includes('{n}')){el.textContent='La plantilla necesita {item} o {n}.';return false;}
  if(!items.length){el.textContent='Pega la lista, un item por línea.';return false;}
  if(!targets.length){el.textContent='No hay contenedores destino.';return false;}
  const lines=messages.map((m,i)=>`${i+1}. Contenedor ${posOf(targets[i])}${targets[i].name?` (${targets[i].name})`:''} → ${m}`);
  if(items.length>targets.length) lines.push(`⚠️ Sobran ${items.length-targets.length} item(s): no se enviarán.`);
  if(items.length<targets.length) lines.push(`ℹ️ Solo ${items.length} de ${targets.length} contenedores reciben.`);
  el.textContent=lines.join('\n');
  return true;
}
async function sendArrayBroadcast(): Promise<void> {
  if(sending) return;
  sending=true;
  await refreshLayout(true,true).catch(()=>undefined);
  if(!renderArrayPreview()){ sending=false; return; }
  const {template,items,targets}=arrayData();
  const labels=targets.map(t=>t.label);
  sending=true; broadcastAllEl.disabled=true;
  showMessage(`Enviando lista a ${Math.min(items.length,targets.length)} contenedor(es)…`,false);
  try{
    const result=await invoke<BroadcastResult>('broadcast_list',{
      windowLabel:WINDOW_LABEL,template,items,labels,delaySecs:dripDelaySecs(),startAt:broadcastStartAt(),
    });
    showMessage(`Enviando lista gota a gota a ${result.total}, uno cada ${dripDelaySecs()} s…`,false);
    setBulkIndicator(`${result.done ?? 0} de ${result.total}`);
    (document.getElementById('broadcast-cancel') as HTMLButtonElement).hidden=false;
    broadcastPaused=false; broadcastPauseEl.textContent='⏸ Pausar'; broadcastPauseEl.hidden=false;
    pendingBroadcastText=`Lista (${result.total}): ${template} | ${items.slice(0,result.total).join(' , ')}`;
    if(!IS_PANEL) await closeTools().catch(()=>undefined); // no liberar envío vivo si cerrar falla
  }catch(error){
    showMessage(String(error),true); sending=false; broadcastAllEl.disabled=false;
  }
}
document.getElementById('array-preview-btn')?.addEventListener('click',()=>{void refreshLayout(true,true).then(()=>renderArrayPreview());});
document.getElementById('array-send')?.addEventListener('click',()=>void sendArrayBroadcast());
for(const id of ['array-template','array-items']){
  document.getElementById(id)?.addEventListener('input',()=>renderArrayPreview());
}

broadcastPauseEl.addEventListener('click', () => {
  broadcastPaused = !broadcastPaused;
  broadcastPauseEl.textContent = broadcastPaused ? '▶ Reanudar' : '⏸ Pausar';
  void invoke('broadcast_pause', { paused: broadcastPaused }).catch(() => undefined);
  showMessage(broadcastPaused ? 'Envío pausado.' : 'Envío reanudado.', false);
});
document.getElementById('broadcast-cancel')?.addEventListener('click', () => {
  void invoke('broadcast_cancel').catch(() => undefined);
  showMessage('Cancelando envío…', false);
});
void listen<{ done: number; total: number; sent: number; detail: string; details?: string[]; finished: boolean; cancelled: boolean }>(
  'broadcast-progress',
  (event) => {
    const p = event.payload;
    if (!p.finished) {
      setBulkIndicator(`${p.done} de ${p.total}${p.detail && p.detail !== 'pausado' ? ` · ${p.detail}` : ''}`);
      showMessage(p.detail === 'pausado' ? `Pausado ${p.done} de ${p.total} · ${p.sent} ok` : `Enviando ${p.done} de ${p.total} · ${p.sent} ok · ${p.detail}`, false);
      return;
    }
    setBulkIndicator(`${p.done} de ${p.total} · listo`);
    sending = false;
    broadcastAllEl.disabled = false;
    (document.getElementById('broadcast-cancel') as HTMLButtonElement).hidden = true;
    broadcastPauseEl.hidden = true;
    broadcastPaused = false;
    const summary = p.cancelled
      ? `Broadcast cancelado: ${p.sent}/${p.total} recibieron antes de cancelar.`
      : `Broadcast: ${p.sent}/${p.total} recibieron.`;
    const fails = (p.details ?? []).filter((d) => !d.includes(': ok:'));
    showMessage(fails.length ? `${summary} ${fails.slice(0, 3).join(' | ')}` : summary, p.sent === 0);
    const history = loadJson<HistoryItem[]>('musehub-history', []);
    history.unshift({ text: pendingBroadcastText, at: Date.now(), result: `${summary} ${(p.details ?? []).join(' | ')}` });
    saveJson('musehub-history', history.slice(0, 50));
    if (p.sent > 0 && !p.cancelled) broadcastTextEl.value = '';
    renderToolsLists();
    void refreshBroadcastCheckpoint();
  },
);
broadcastTextEl.addEventListener('keydown', (event) => {
  if (event.key === 'Enter') void sendBroadcast(null);
});
void refreshBroadcastCheckpoint();

/** Salir del modo enfocado: botón grande + Esc. */
async function restoreGrid(): Promise<void> {
  if (!layout?.focused_label) return;
  await tabAction('set_focus', { label: null }, 'Cuadrícula restaurada.');
}
restoreGridEl.addEventListener('click', () => void restoreGrid());
// v0.8.8 Regresar/Todas las tabs: vista completa sin enfoque,
// búsqueda ni filtro de grupo, scroll arriba, relayout atómico.
document.getElementById('back-all-tabs')?.addEventListener('click', () => {
  const gen = beginAtomicRelayout();
  clearSearch(); scrollY = 0;
  void (async () => {
    try {
      if (layout?.cards_mode) await invoke('set_cards_mode', { windowLabel: WINDOW_LABEL, enabled: false });
      if (layout?.focused_label) await invoke('set_focus', { windowLabel: WINDOW_LABEL, label: null });
      if (layout?.active_group_id) await invoke('set_active_group', { windowLabel: WINDOW_LABEL, groupId: '' });
      await invoke('set_scroll', { windowLabel: WINDOW_LABEL, scrollY: 0 }).catch(() => undefined);
      showMessage('Todas las tabs.', false);
    } catch (e) { showMessage(String(e), true); }
    await refreshLayout(true).finally(() => endAtomicRelayout(gen));
  })();
});


document.getElementById('toggle-cards')?.addEventListener('click', () => {
  if (layout?.focused_label && !layout?.cards_mode) { // v0.23 colapsa/abre panel lateral
    void invoke('set_cards_panel', { windowLabel: WINDOW_LABEL, open: layout?.cards_panel_open === false }).then(() => refreshLayout(true));
    return;
  }
  void invoke('set_cards_mode', { windowLabel: WINDOW_LABEL, enabled: !layout?.cards_mode })
    .then(() => refreshLayout(true)).catch((e) => showMessage(String(e), true));
});
document.getElementById('cards-collapse')?.addEventListener('click', () => { void invoke('set_cards_panel', { windowLabel: WINDOW_LABEL, open: false }).then(() => refreshLayout(true)); });
document.getElementById('cards-reopen')?.addEventListener('click', () => { void invoke('set_cards_panel', { windowLabel: WINDOW_LABEL, open: true }).then(() => refreshLayout(true)); });
document.getElementById('back-normal')?.addEventListener('click', () => {
  void invoke('set_cards_mode', { windowLabel: WINDOW_LABEL, enabled: false })
    .then(() => { showMessage('Vista normal.', false); return refreshLayout(true); })
    .catch((e) => showMessage(String(e), true));
});
searchTabEl.addEventListener('input', () => {
  searchQuery = searchTabEl.value.trim().toLowerCase();
  // Temporal: coincidencias al frente, primera al primer recuadro;
  // al borrar la búsqueda vuelve cada una a su lugar original.
  if (searchQuery) scrollY = 0;
  syncSearchPreview();
  positionHeaders();
  updateSearchCount();
  if (listMode) renderListPanel();
});
searchTabEl.addEventListener('keydown', (event) => {
  if (event.key === 'Escape') {
    clearSearch();
    if (listMode) renderListPanel();
    return;
  }
  if (event.key !== 'Enter') return;
  const tab = (layout?.tabs ?? []).find((t) => tabMatches(t) && tabInActiveGroup(t));
  if (tab) void tabAction('set_focus', { label: tab.label }, `Pestaña ${posOf(tab)} enfocada; Esc o Restaurar cuadrícula para salir.`);
});

/** Lista completa accesible (v0.6.14): todos los bots de la ventana
 * con pfp/iniciales, nombre, cuenta, estado y URL; búsqueda global,
 * filtro por estado, orden, scroll nativo y navegación con flechas.
 * Pensada para que Computer Use/accesibilidad lea 25/50 sin adivinar. */
const statusByLabel = statusByLabelEarly; // v0.19 declarado temprano para avatares
let listSort = 'slot';
let listStatusFilter = '';
let listGroupFilter: string | null = null; // null = sigue grupo activo
let listSearch = ''; // v0.8.5 buscador propio de Lista
let checkSessionOnly = false; // v0.27 filtro Revisar sesión

function statusOf(tab: TabInfo): { key: string; text: string } {
  const st = statusByLabel.get(tab.label);
  if (tab.suspended || st?.suspended) return { key: 'suspended', text: '⏸ Suspendido' };
  if (st?.approval) return { key: 'approval', text: '✋ Aprobación' };
  if (st?.busy) return { key: 'busy', text: '⏳ Trabajando' };
  if (st?.expired) return { key: 'expired', text: '⚠️ Sesión por revisar' };
  if (st) return { key: 'free', text: st.composer ? 'Libre · composer listo' : 'Libre' };
  return { key: 'unknown', text: 'Estado sin revisar' };
}

function pickAvatar(tab: TabInfo): void {
  const input = document.createElement('input');
  input.type = 'file'; input.accept = 'image/png,image/jpeg,image/webp';
  input.addEventListener('change', () => {
    const file = input.files?.[0]; if (!file) return;
    const url = URL.createObjectURL(file);
    const img = new Image();
    img.onload = () => {
      const size = 256;
      const canvas = document.createElement('canvas'); canvas.width = size; canvas.height = size;
      const ctx = canvas.getContext('2d'); if (!ctx) return;
      const side = Math.min(img.width, img.height);
      ctx.drawImage(img, (img.width - side) / 2, (img.height - side) / 2, side, side, 0, 0, size, size);
      URL.revokeObjectURL(url);
      void tabAction('set_tab_avatar', { label: tab.label, avatarUrl: canvas.toDataURL('image/png') },
        `Avatar manual guardado para ${displayName(tab)}; la detección automática ya no lo pisa.`).then(renderListPanel);
    };
    img.onerror = () => showMessage('No pude leer esa imagen.', true);
    img.src = url;
  });
  input.click();
}
function renderListPanel(): void {
  const itemsEl = document.getElementById('list-items');
  const countEl2 = document.getElementById('list-count');
  const titleEl = document.getElementById('list-title');
  const emptyListEl = document.getElementById('list-empty');
  if (!itemsEl || !countEl2 || !titleEl) return;
  const all = layout?.tabs ?? [];
  const groupFilter = listGroupFilter ?? layout?.active_group_id ?? '';
  const groupSelect = document.getElementById('list-group-filter') as HTMLSelectElement | null;
  if (groupSelect) {
    const current = groupSelect.value;
    groupSelect.replaceChildren(new Option('Todos', ''));
    for (const g of groups()) groupSelect.appendChild(new Option(`${g.name} (${g.here})`, g.id));
    groupSelect.value = groups().some((g) => g.id === groupFilter) ? groupFilter : current;
  }
  const q = listSearch.trim().toLowerCase();
  let tabs = all.filter((tab) => !q || [displayName(tab), accountOf(tab), tab.url, tab.tag ?? '', groupById(tab.group_id)?.name ?? '', String(posOf(tab))]
      .join(' ').toLowerCase().includes(q))
    .filter((tab) => !groupFilter || tab.group_id === groupFilter)
    .filter((tab) => {
      if (!listStatusFilter) return true;
      return statusOf(tab).key === listStatusFilter;
    });
  tabs = [...tabs].sort((a, b) => {
    if (listSort === 'name') return displayName(a).localeCompare(displayName(b)) || posOf(a) - posOf(b);
    if (listSort === 'status') return statusOf(a).key.localeCompare(statusOf(b).key) || posOf(a) - posOf(b);
    return posOf(a) - posOf(b);
  });
  titleEl.textContent = `Bots · ${all.length}/50`;
  countEl2.textContent = listSearch || listStatusFilter || groupFilter
    ? `${tabs.length} de ${all.length} bots coinciden.`
    : `${all.length} bots en esta ventana. Flechas ↑/↓ para moverte, Enter en Enfocar.`;
  if (emptyListEl) emptyListEl.hidden = tabs.length > 0;
  const frag = document.createDocumentFragment();
  for (const tab of tabs) {
    const status = statusOf(tab);
    const account = accountOf(tab);
    const li = document.createElement('li');
    li.className = 'list-row';
    li.dataset.label = tab.label;
    if (tab.color) li.style.borderColor = tab.color;
    li.draggable = true;
    li.title = 'Arrastra para reorganizar';
    li.addEventListener('dragstart', (event) => {
      if ((event.target as HTMLElement).closest('button,input,select')) { event.preventDefault(); return; }
      dragTabLabel = tab.label;
      event.dataTransfer?.setData('text/plain', tab.label);
    });
    li.addEventListener('dragend', () => { dragTabLabel = ''; });
    makeDropTarget(li, tab);
    const posInput = document.createElement('input');
    posInput.type = 'number';
    posInput.className = 'tab-pos';
    posInput.min = '1';
    posInput.max = String(all.length);
    posInput.value = String(posOf(tab));
    posInput.title = `Número de pestaña: escribe otro lugar (1-${all.length}) y Enter para moverla`;
    posInput.setAttribute('aria-label', posInput.title);
    posInput.addEventListener('keydown', (event) => {
      event.stopPropagation();
      if (event.key === 'Enter') { const n = Number(posInput.value); posInput.blur(); void moveTabTo(tab, n); }
      else if (event.key === 'Escape') { posInput.value = String(posOf(tab)); posInput.blur(); }
    });
    posInput.addEventListener('blur', () => {
      const n = Number(posInput.value);
      if (n && n !== posOf(tab)) void moveTabTo(tab, n);
    });
    li.appendChild(posInput);
    li.appendChild(avatarEl(tab));
    const main = document.createElement('div');
    main.className = 'list-main';
    const name = document.createElement('input');
    name.type = 'text';
    name.className = 'list-name-input';
    name.value = tab.name?.trim() || displayName(tab);
    name.title = 'Nombre del contenedor: edita y Enter para guardar';
    name.setAttribute('aria-label', name.title);
    const saveName = () => {
      const value = name.value.trim();
      if (value === (tab.name?.trim() || displayName(tab))) return;
      void tabAction('set_tab_meta', { label: tab.label, name: value, tag: tab.tag ?? '', color: tab.color ?? '' },
        `Nombre guardado: ${value || displayName(tab)}`).then(renderListPanel);
    };
    name.addEventListener('keydown', (e) => { e.stopPropagation(); if (e.key === 'Enter') { saveName(); name.blur(); } if (e.key === 'Escape') { name.value = tab.name?.trim() || displayName(tab); name.blur(); } });
    name.addEventListener('blur', saveName);
    const meta = document.createElement('span');
    meta.className = 'list-meta';
    meta.textContent = [
      account || 'cuenta sin detectar',
      groupById(tab.group_id)?.name || 'sin grupo',
      tab.tag || '',
      status.text,
      tab.muted ? '🔇 silenciado' : '',
    ].filter(Boolean).join(' · ');
    const url = document.createElement('span');
    url.className = 'list-url';
    url.textContent = tab.url;
    url.title = tab.url;
    main.append(name, meta, url);
    li.appendChild(main);
    const actions = document.createElement('div');
    actions.className = 'list-actions';
    const mk = (text: string, title: string, fn: () => void) => {
      const b = document.createElement('button');
      b.type = 'button';
      b.textContent = text;
      b.title = title;
      b.setAttribute('aria-label', title);
      b.addEventListener('click', fn);
      actions.appendChild(b);
      return b;
    };
    const who = `${displayName(tab)}${account ? ` (${account})` : ''}`;
    mk('Enfocar', `Enfocar bot ${tab.slot}: ${who}`, () =>
      void tabAction('set_focus', { label: tab.label }, `Bot ${tab.slot} enfocado; Esc para salir.`).then(() => toggleList(false)));
    mk(tab.suspended ? 'Reanudar' : 'Suspender', `${tab.suspended ? 'Reanudar' : 'Suspender'} bot ${tab.slot}: ${who}`,
      () => void tabAction('suspend_tab', { label: tab.label, suspend: !tab.suspended }, 'Listo.').then(renderListPanel));
    mk(tab.muted ? 'Sonido' : 'Silenciar', `${tab.muted ? 'Quitar silencio a' : 'Silenciar'} bot ${tab.slot}: ${who}`,
      () => void tabAction('set_tab_muted', { label: tab.label, muted: !tab.muted }, 'Listo.').then(renderListPanel));
    mk('Duplicar', `Duplicar bot ${tab.slot} con perfil nuevo: ${who}`,
      () => void tabAction('duplicate_tab', { label: tab.label }, 'Pestaña duplicada con perfil nuevo.').then(renderListPanel));
    mk('Avatar', `Cambiar avatar a mano del bot ${tab.slot}: ${who}`, () => pickAvatar(tab));
    if (tab.avatar_manual) mk('Quitar avatar', `Quitar avatar manual del bot ${tab.slot}`, () =>
      void tabAction('set_tab_avatar', { label: tab.label, avatarUrl: '' }, 'Avatar manual quitado; vuelve la detección automática.').then(renderListPanel));
    mk('Cerrar', `Cerrar bot ${tab.slot}: ${who}`,
      () => void tabAction('close_tab', { label: tab.label }, 'Pestaña cerrada.').then(renderListPanel));
    li.appendChild(actions);
    frag.appendChild(li);
  }
  itemsEl.replaceChildren(frag);
  updateSearchCount();
  void renderListHistory();
}
/** v0.8.5: historial en Lista — cerradas restaurables + abiertos
 * antes, con el mismo buscador. Antes solo vivía en Herramientas. */
async function renderListHistory(): Promise<void> {
  const box = document.getElementById('list-history');
  if (!box) return;
  let info: HistoryInfo;
  try { info = await invoke<HistoryInfo>('get_history'); }
  catch { box.textContent = ''; return; }
  // v0.8.9: el buscador filtra BOTS, no esconde el historial
  // (buscar 'Musi' dejaba 0 y sin botones: parecía no interactivo).
  const match = (_s: string) => true;
  const nodes: HTMLElement[] = [];
  const head = document.createElement('h3');
  head.className = 'list-history-head';
  head.textContent = `Historial · cerradas restaurables (${info.closed.length}) · abiertos antes (${info.entries.length})`;
  nodes.push(head);
  for (const c of info.closed.filter((c) => match(`${c.name} ${c.url}`)).slice(0, 30)) {
    const row = document.createElement('div'); row.className = 'list-row';
    const main = document.createElement('div'); main.className = 'list-main';
    const name = document.createElement('strong'); name.textContent = c.name || c.url;
    const meta = document.createElement('span'); meta.className = 'list-meta';
    meta.textContent = `Cerrada ${fmtWhen(c.closed_at)} · ${c.url}`;
    main.append(name, meta);
    const btn = document.createElement('button'); btn.type = 'button'; btn.textContent = 'Restaurar';
    btn.addEventListener('click', () => {
      void invoke<string>('restore_closed_tab', { id: c.id, windowLabel: WINDOW_LABEL })
        .then(async () => { await refreshLayout(true); renderListPanel(); })
        .catch((e: unknown) => showMessage(String(e), true));
    });
    row.append(main, btn); nodes.push(row);
  }
  for (const h of info.entries.filter((h) => match(`${h.title} ${h.url}`)).slice(0, 30)) {
    const row = document.createElement('div'); row.className = 'list-row';
    const main = document.createElement('div'); main.className = 'list-main';
    const name = document.createElement('strong'); name.textContent = h.title || h.url;
    const meta = document.createElement('span'); meta.className = 'list-meta';
    meta.textContent = `${fmtWhen(h.opened_at)} · ${h.source} · ${h.url}`;
    main.append(name, meta);
    const btn = document.createElement('button'); btn.type = 'button'; btn.textContent = 'Abrir aquí';
    btn.addEventListener('click', () => {
      void invoke('open_tabs', { windowLabel: WINDOW_LABEL, url: h.url, count: 1 })
        .then(async () => { await refreshLayout(true); renderListPanel(); })
        .catch((e: unknown) => showMessage(String(e), true));
    });
    row.append(main, btn); nodes.push(row);
  }
  if (nodes.length === 1) {
    const p = document.createElement('p'); p.className = 'list-empty';
    p.textContent = 'Sin historial todavía.';
    nodes.push(p);
  }
  box.replaceChildren(...nodes);
}
async function toggleList(next?: boolean): Promise<void> {
  // Lista en la MISMA ventana (opciones arriba), sin ventana aparte.
  if (!IS_PANEL && (next ?? !listMode)) {
    if (layout?.cards_mode) await invoke('set_cards_mode', { windowLabel: WINDOW_LABEL, enabled: false }).catch(() => undefined);
  }
  listMode = next ?? !listMode;
  listPanelEl.hidden = !listMode;
  document.getElementById('toggle-list')?.setAttribute('aria-expanded', String(listMode));
  if (listMode) {
    await refreshLayout(true, true);
    renderListPanel();
    listPanelEl.focus();
  }
  if (!IS_PANEL) {
    await invoke('set_tabs_visible', { windowLabel: WINDOW_LABEL, visible: !listMode }).catch(() => undefined);
  }
  if (!listMode) await refreshLayout(true);
}
document.getElementById('toggle-list')?.addEventListener('click', () => void toggleList());
document.getElementById('list-close')?.addEventListener('click', () => { if (IS_PANEL) void getCurrentWindow().close(); else void toggleList(false); });
document.querySelectorAll<HTMLButtonElement>('[data-view-switch]').forEach((btn) => btn.addEventListener('click', () => {
  const kind = btn.dataset.viewSwitch;
  if (kind === 'list') void toggleList(true);
  else if (kind === 'cards') { void toggleList(false).then(() => invoke('set_cards_mode', { windowLabel: WINDOW_LABEL, enabled: true })).then(() => refreshLayout(true)); }
  else { void toggleList(false).then(() => invoke('set_cards_mode', { windowLabel: WINDOW_LABEL, enabled: false })).then(() => refreshLayout(true)); }
}));
document.getElementById('cards-usage')?.addEventListener('click', () => void refreshUsage());
document.getElementById('cards-groups')?.addEventListener('click', () => void openPanel('groups'));
document.getElementById('list-search')?.addEventListener('input', (event) => {
  listSearch = (event.target as HTMLInputElement).value;
  renderListPanel();
});
document.getElementById('list-sort')?.addEventListener('change', (event) => {
  listSort = (event.target as HTMLSelectElement).value;
  renderListPanel();
});
document.getElementById('list-group-filter')?.addEventListener('change', (event) => {
  listGroupFilter = (event.target as HTMLSelectElement).value;
  renderListPanel();
});
document.getElementById('list-status-filter')?.addEventListener('change', (event) => {
  listStatusFilter = (event.target as HTMLSelectElement).value;
  renderListPanel();
});
document.getElementById('list-top')?.addEventListener('click', () => listPanelEl.scrollTo({ top: 0, behavior: 'auto' }));
document.getElementById('list-bottom')?.addEventListener('click', () =>
  listPanelEl.scrollTo({ top: listPanelEl.scrollHeight, behavior: 'auto' }));
document.getElementById('list-refresh-identities')?.addEventListener('click', () => {
  showMessage('Actualizando nombres, cuentas, pfp y estado…', false);
  void refreshStatus(false).then(() => {
    renderListPanel();
    showMessage('Identidades actualizadas.', false);
  });
});
listPanelEl.addEventListener('keydown', (event) => {
  if (!['ArrowDown', 'ArrowUp', 'Home', 'End', 'PageDown', 'PageUp'].includes(event.key)) return;
  const buttons = [...listPanelEl.querySelectorAll<HTMLButtonElement>('.list-actions button:first-child')];
  if (!buttons.length) return;
  event.preventDefault();
  const current = buttons.indexOf(document.activeElement as HTMLButtonElement);
  const next = event.key === 'Home' ? 0
    : event.key === 'End' ? buttons.length - 1
    : event.key === 'PageDown' ? Math.min(buttons.length - 1, (current < 0 ? 0 : current) + 5)
    : event.key === 'PageUp' ? Math.max(0, (current < 0 ? 0 : current) - 5)
    : event.key === 'ArrowDown' ? Math.min(buttons.length - 1, current + 1)
    : Math.max(0, current - 1);
  buttons[next]?.focus();
  buttons[next]?.scrollIntoView({ block: 'nearest' });
});

/** Herramientas. */
const COLORS: [string, string][] = [
  ['', 'Sin color'], ['#A259FF', 'Morado'], ['#ffd166', 'Amarillo'],
  ['#2ec4b6', 'Verde'], ['#ef476f', 'Rosa'], ['#4cc9f0', 'Azul'], ['#f78c6b', 'Naranja'],
];
function selectedLabels(): string[] {
  return [...toolsDialog.querySelectorAll<HTMLInputElement>('.tool-tab-check:checked')].map((c) => c.value);
}
function renderToolsTabs(): void {
  const list = document.getElementById('tools-tab-list') as HTMLElement;
  list.replaceChildren();
  const checked = new Set(selectedLabels());
  for (const tab of layout?.tabs ?? []) {
    const row = document.createElement('div');
    row.className = 'tool-tab-row';
    const check = document.createElement('input');
    check.type = 'checkbox';
    check.className = 'tool-tab-check';
    check.value = tab.label;
    check.checked = checked.has(tab.label);
    const label = document.createElement('span');
    label.textContent = `${tab.slot}.`;
    const identity = document.createElement('span');
    identity.className = 'tool-identity';
    identity.append(avatarEl(tab, 'bot-avatar bot-avatar-small'));
    const identityText = document.createElement('span');
    identityText.textContent = accountOf(tab) || 'sin cuenta';
    identityText.title = identityText.textContent;
    identity.appendChild(identityText);
    const name = document.createElement('input');
    name.type = 'text';
    name.placeholder = 'Nombre/correo';
    name.value = tab.name ?? '';
    const tag = document.createElement('input');
    tag.type = 'text';
    tag.placeholder = 'Marca/proyecto';
    tag.value = tab.tag ?? '';
    const color = document.createElement('select');
    for (const [value, text] of COLORS) {
      const option = document.createElement('option');
      option.value = value;
      option.textContent = text;
      option.selected = (tab.color ?? '') === value;
      color.appendChild(option);
    }
    const groupSelect = document.createElement('select');
    groupSelect.setAttribute('aria-label', `Grupo del bot ${tab.slot}`);
    groupSelect.appendChild(new Option('Sin grupo', ''));
    for (const g of groups()) groupSelect.appendChild(new Option(g.name, g.id));
    groupSelect.value = tab.group_id ?? '';
    const save = document.createElement('button');
    save.textContent = 'Guardar';
    save.addEventListener('click', () => {
      void (async () => {
        await tabAction('set_tab_meta', { label: tab.label, name: name.value, tag: tag.value, color: color.value },
          `Pestaña ${tab.slot} actualizada.`);
        if (groupSelect.value !== (tab.group_id ?? '')) {
          await invoke('assign_tab_group', {
            windowLabel: WINDOW_LABEL, labels: [tab.label], groupId: groupSelect.value,
          }).catch((e: unknown) => showMessage(String(e), true));
          await refreshLayout(true);
        }
        renderToolsTabs(); renderTagFilter();
      })();
    });
    row.append(check, label, identity, name, tag, groupSelect, color, save);
    list.appendChild(row);
  }
}
function renderTagFilter(): void {
  const select = document.getElementById('tag-filter') as HTMLSelectElement;
  const tags = [...new Set((layout?.tabs ?? []).map((t) => t.tag).filter(Boolean))] as string[];
  const current = select.value;
  select.replaceChildren(new Option('Todas', ''));
  for (const tag of tags) select.appendChild(new Option(tag, tag));
  select.value = tags.includes(current) ? current : '';
}
function renderTemplates(): void {
  const select = document.getElementById('template-select') as HTMLSelectElement;
  const templates = loadJson<string[]>('musehub-templates', []);
  select.replaceChildren(new Option('Elige plantilla…', ''));
  templates.forEach((t, i) => select.appendChild(new Option(t.slice(0, 60), String(i))));
}
function renderToolsLists(): void {
  const historyEl = document.getElementById('broadcast-history');
  if (historyEl) {
    const history = loadJson<HistoryItem[]>('musehub-history', []);
    // v0.9.1 roadmap segmentado: por día, resumen legible
    // (recibieron/total, errores, cancelado), detalle colapsado.
    historyEl.replaceChildren();
    if (!history.length) historyEl.textContent = 'Sin broadcasts todavía.';
    const byDay = new Map<string, HistoryItem[]>();
    for (const h of history.slice(0, 30)) {
      const day = new Date(h.at).toLocaleDateString('es-MX', { weekday: 'long', day: 'numeric', month: 'long' });
      byDay.set(day, [...(byDay.get(day) ?? []), h]);
    }
    let dayIdx = 0;
    for (const [day, items] of byDay) {
      const head = document.createElement('button'); head.type = 'button'; head.className = 'roadmap-day';
      const dayBody = document.createElement('div'); dayBody.className = 'roadmap-day-body';
      const dayOpen = dayIdx === 0;
      dayBody.hidden = !dayOpen;
      head.setAttribute('aria-expanded', String(dayOpen));
      const paintDay = () => { head.textContent = `${dayBody.hidden ? '▶' : '▼'} 📅 ${day} · ${items.length} broadcast${items.length > 1 ? 's' : ''}`; head.setAttribute('aria-expanded', String(!dayBody.hidden)); };
      head.addEventListener('click', () => { dayBody.hidden = !dayBody.hidden; paintDay(); });
      paintDay();
      historyEl.append(head, dayBody);
      dayIdx += 1;
      for (const h of items) {
        const m = h.result.match(/(\d+)\/(\d+) recibieron/);
        const errors = (h.result.match(/error:/g) ?? []).length;
        const cancelled = /cancelado/i.test(h.result);
        const estado = cancelled ? '⏸ Cancelado' : errors ? `⚠️ ${errors} con error` : '✅ Completo';
        const card = document.createElement('div'); card.className = 'roadmap-card';
        const headRow = document.createElement('div'); headRow.className='roadmap-head';
        const time=document.createElement('span'); time.className='roadmap-time';
        time.textContent=new Date(h.at).toLocaleTimeString('es-MX',{hour:'numeric',minute:'2-digit'});
        const status=document.createElement('span'); status.className=`roadmap-status ${cancelled?'cancel':errors?'err':'ok'}`; status.textContent=estado;
        const count=document.createElement('span'); count.className='roadmap-count'; count.textContent=m?`${m[1]} de ${m[2]} recibieron`:'Sin conteo';
        const toggle=document.createElement('button'); toggle.type='button'; toggle.textContent='Ver detalle';
        headRow.append(time,status,count,toggle);
        const text=document.createElement('div'); text.className='roadmap-message'; text.textContent=h.text; text.title=h.text;
        const body=document.createElement('div'); body.hidden=true;
        const full=document.createElement('div'); full.className='roadmap-message full'; full.textContent=h.text;
        const chips=document.createElement('div'); chips.className='roadmap-chips';
        const parts=[...h.result.matchAll(/Pestaña\s+(\d+):\s*([^|]+)/g)];
        if(parts.length){
          for(const part of parts){
            const raw=part[2].trim(); const chip=document.createElement('span');
            const kind=/error|sin-composer|failed/i.test(raw)?'err':/pending|escrito/i.test(raw)?'pending':'ok';
            chip.className=`roadmap-chip ${kind}`;
            chip.textContent=`${part[1]} ${kind==='ok'?'✓':kind==='err'?'✕':'…'}`;
            chip.title=`Pestaña ${part[1]}: ${raw}`; chips.appendChild(chip);
          }
        } else {
          const clean=document.createElement('div'); clean.className='roadmap-message full'; clean.textContent=h.result.replace(/\s+/g,' ').trim(); chips.appendChild(clean);
        }
        const legend=document.createElement('div'); legend.className='live-note'; legend.textContent='✓ enviado · … pendiente/escrito · ✕ error. Pasa el cursor sobre un número para ver el detalle.';
        body.append(full,chips,legend);
        toggle.addEventListener('click',()=>{body.hidden=!body.hidden;text.hidden=!body.hidden;toggle.textContent=body.hidden?'Ver detalle':'Ocultar detalle';toggle.setAttribute('aria-expanded',String(!body.hidden));});
        card.append(headRow,text,body);
        dayBody.appendChild(card);
      }
    }
  }
  const schedEl = document.getElementById('schedule-list');
  if (schedEl) {
    const items = loadJson<ScheduledItem[]>('musehub-scheduled', []);
    schedEl.replaceChildren(...items.map((item) => {
      const div = document.createElement('div');
      div.textContent = `${new Date(item.at).toLocaleString()} — ${item.text} `;
      const cancel = document.createElement('button');
      cancel.textContent = 'Cancelar';
      cancel.addEventListener('click', () => {
        saveJson('musehub-scheduled', loadJson<ScheduledItem[]>('musehub-scheduled', []).filter((x) => x.id !== item.id));
        renderToolsLists();
      });
      div.appendChild(cancel);
      return div;
    }));
    if (!items.length) schedEl.textContent = 'Sin mensajes programados (solo se envían con la app abierta).';
  }
  const groupsEl = document.getElementById('saved-group-list');
  if (groupsEl) {
    const groups = loadJson<SavedGroup[]>('musehub-saved-groups', []);
    groupsEl.replaceChildren(...groups.map((group, i) => {
      const div = document.createElement('div');
      div.textContent = `${group.name} (${group.tabs.length} pestañas) `;
      const open = document.createElement('button');
      open.textContent = 'Abrir grupo';
      open.addEventListener('click', () => {
        void invoke('open_group_urls', {
          urls: group.tabs.map((t) => t.url),
          names: group.tabs.map((t) => t.name),
          preset: group.preset,
        }).then(() => showMessage(`Grupo "${group.name}" abierto en ventana nueva.`, false))
          .catch((e: unknown) => showMessage(String(e), true));
      });
      const del = document.createElement('button');
      del.textContent = 'Borrar';
      del.addEventListener('click', () => {
        const all = loadJson<SavedGroup[]>('musehub-saved-groups', []);
        all.splice(i, 1);
        saveJson('musehub-saved-groups', all);
        renderToolsLists();
      });
      div.append(open, del);
      return div;
    }));
    if (!groups.length) groupsEl.textContent = 'Sin grupos guardados.';
  }
}
/** Perfiles compartidos OAuth (v0.6.11): una sesión persistente por
 * servicio (GitHub, Google…) para los popups de todas las pestañas.
 * Cada Muse conserva su sesión muse.ai; solo se comparte el
 * servicio activado aquí. La config persiste en state.json (Rust). */
interface SharedProfile { id: string; label: string; login_url: string; enabled: boolean }
async function renderSharedProfiles(): Promise<void> {
  const box = document.getElementById('shared-profiles');
  if (!box) return;
  let profiles: SharedProfile[] = [];
  try {
    profiles = await invoke<SharedProfile[]>('get_shared_profiles');
  } catch (e) {
    box.textContent = `No se pudieron cargar los perfiles compartidos: ${String(e)}`;
    return;
  }
  box.replaceChildren(...profiles.map((profile) => {
    const row = document.createElement('div');
    row.className = 'shared-profile-row';
    const check = document.createElement('input');
    check.type = 'checkbox';
    check.checked = profile.enabled;
    check.setAttribute('aria-label', `Compartir sesión de ${profile.label}`);
    check.addEventListener('change', () => {
      void invoke<SharedProfile[]>('set_shared_profile_enabled', { id: profile.id, enabled: check.checked })
        .then(() => {
          showMessage(check.checked
            ? `${profile.label} compartido activado: todas las Muse usarán la misma sesión de ${profile.label} en sus popups OAuth.`
            : `${profile.label} compartido desactivado: cada pestaña vuelve a su propia sesión.`, false);
          void renderSharedProfiles();
        })
        .catch((e: unknown) => { check.checked = !check.checked; showMessage(String(e), true); });
    });
    const name = document.createElement('span');
    name.className = 'shared-name';
    name.textContent = profile.label;
    const state = document.createElement('span');
    state.className = 'shared-state';
    state.textContent = profile.enabled ? 'compartido' : 'por pestaña';
    const login = document.createElement('button');
    login.textContent = 'Iniciar sesión';
    login.title = `Abrir ${profile.label} en el perfil compartido para iniciar sesión una vez`;
    login.addEventListener('click', () => {
      void invoke<string>('open_shared_login', { windowLabel: WINDOW_LABEL, id: profile.id })
        .then((msg) => showMessage(msg, false))
        .catch((e: unknown) => showMessage(String(e), true));
    });
    const clear = document.createElement('button');
    clear.textContent = 'Borrar sesión';
    clear.title = `Borrar cookies/datos del perfil compartido de ${profile.label} (no toca las Muse)`;
    clear.addEventListener('click', () => {
      if (clear.dataset.armed !== '1') {
        clear.dataset.armed = '1';
        clear.textContent = '¿Seguro? Borrar';
        return;
      }
      clear.dataset.armed = '';
      clear.textContent = 'Borrar sesión';
      void invoke<string>('clear_shared_profile', { id: profile.id })
        .then((msg) => showMessage(`${profile.label}: ${msg}`, false))
        .catch((e: unknown) => showMessage(String(e), true));
    });
    row.append(check, name, state, login, clear);
    return row;
  }));
}
document.getElementById('probe-passkeys')?.addEventListener('click', () => {
  const box = document.getElementById('passkey-probe-result');
  if (box) box.textContent = 'Probando…';
  void invoke<string>('probe_passkeys', { windowLabel: WINDOW_LABEL })
    .then((msg) => { if (box) box.textContent = msg; })
    .catch((e: unknown) => { if (box) box.textContent = String(e); });
});
interface ControlApiInfo {
  enabled: boolean;
  write_enabled: boolean;
  running: boolean;
  base_url: string;
  token_path: string;
}
async function renderControlApi(): Promise<void> {
  const box = document.getElementById('control-api-panel');
  if (!box) return;
  let info: ControlApiInfo;
  try {
    info = await invoke<ControlApiInfo>('get_control_api');
  } catch (e) {
    box.textContent = `API local no disponible: ${String(e)}`;
    return;
  }
  const status = document.createElement('div');
  status.textContent = info.enabled
    ? `Activa en ${info.base_url} · lectura con token · escritura ${info.write_enabled ? 'ACTIVA' : 'apagada'} · token en ${info.token_path}`
    : 'Apagada. Al activarla escucha solo en 127.0.0.1 y crea un token local.';
  const row = document.createElement('div');
  row.className = 'tools-row';
  const enabled = document.createElement('label');
  const enabledCheck = document.createElement('input');
  enabledCheck.type = 'checkbox';
  enabledCheck.checked = info.enabled;
  enabledCheck.setAttribute('aria-label', 'Activar API local de control');
  enabled.append(enabledCheck, document.createTextNode(' Activar API local'));
  const write = document.createElement('label');
  const writeCheck = document.createElement('input');
  writeCheck.type = 'checkbox';
  writeCheck.checked = info.write_enabled;
  writeCheck.disabled = !info.enabled;
  writeCheck.setAttribute('aria-label', 'Permitir escritura por API local');
  write.append(writeCheck, document.createTextNode(' Permitir escritura'));
  const apply = async () => {
    try {
      await invoke('set_control_api', {
        enabled: enabledCheck.checked,
        writeEnabled: enabledCheck.checked && writeCheck.checked,
      });
      showMessage(enabledCheck.checked
        ? `API local activa en ${info.base_url}; escritura ${writeCheck.checked ? 'activa' : 'apagada'}.`
        : 'API local apagada.', false);
    } catch (e) {
      showMessage(String(e), true);
    }
    await renderControlApi();
  };
  enabledCheck.addEventListener('change', () => void apply());
  writeCheck.addEventListener('change', () => void apply());
  const rotate = document.createElement('button');
  rotate.type = 'button';
  rotate.textContent = 'Rotar token';
  rotate.addEventListener('click', () => {
    void invoke('rotate_control_api_token')
      .then(() => showMessage('Token de API local rotado; el anterior ya no sirve.', false))
      .catch((e: unknown) => showMessage(String(e), true))
      .finally(() => void renderControlApi());
  });
  row.append(enabled, write, rotate);
  const endpoints = document.createElement('div');
  endpoints.textContent = 'GET /health · GET /v1/windows · GET /v1/tabs?q= · GET /v1/tabs/{slot} · POST focus/navigate/scroll/broadcast (solo escritura)';
  box.replaceChildren(status, row, endpoints);
}
// Puente Muse→Hub sin Terminal (v0.7.2): cola local aprobada.
// Muse deja JSON en ~/Documents/MuseHubQueue/inbox; aquí Damian ve
// el resumen completo y aprueba/rechaza. Nada corre solo.
interface QueueItemInfo {
  id: string;
  action: string;
  summary: string;
  created_at: number;
  expires_in_secs: number;
  error: string;
}
interface QueueInfo {
  enabled: boolean;
  inbox_path: string;
  results_path: string;
  pending: QueueItemInfo[];
}
const seenQueueIds = new Set<string>();
async function renderCommandQueue(): Promise<void> {
  const box = document.getElementById('command-queue-panel');
  if (!box) return;
  let info: QueueInfo;
  try {
    info = await invoke<QueueInfo>('get_command_queue');
  } catch (e) {
    box.textContent = `Cola no disponible: ${String(e)}`;
    return;
  }
  const status = document.createElement('div');
  status.textContent = info.enabled
    ? `Activa · inbox: ${info.inbox_path} · resultados: ${info.results_path}`
    : `Apagada · al activarla, Muse puede dejar comandos en ${info.inbox_path} (siguen necesitando tu aprobación).`;
  const row = document.createElement('div');
  row.className = 'tools-row';
  const label = document.createElement('label');
  const check = document.createElement('input');
  check.type = 'checkbox';
  check.checked = info.enabled;
  check.setAttribute('aria-label', 'Activar cola de comandos Muse');
  label.append(check, document.createTextNode(' Activar cola aprobada'));
  check.addEventListener('change', () => {
    void invoke('set_command_queue', { enabled: check.checked })
      .then(() => showMessage(check.checked
        ? 'Cola Muse activa: cada comando espera tu aprobación aquí.'
        : 'Cola Muse apagada; nada pendiente se ejecutará.', false))
      .catch((e: unknown) => showMessage(String(e), true))
      .finally(() => void renderCommandQueue());
  });
  row.append(label);
  const list = document.createElement('div');
  if (!info.pending.length) {
    list.textContent = 'Sin comandos pendientes.';
  }
  for (const item of info.pending) {
    const card = document.createElement('div');
    card.className = 'queue-item';
    const text = document.createElement('div');
    text.textContent = item.error
      ? `${item.id} · inválido: ${item.error}`
      : `${item.summary} · expira en ${Math.ceil(item.expires_in_secs / 60)} min · id ${item.id}`;
    const actions = document.createElement('div');
    actions.className = 'tools-row';
    if (!item.error) {
      const approve = document.createElement('button');
      approve.type = 'button';
      approve.className = 'primary';
      approve.textContent = 'Aprobar y ejecutar';
      approve.disabled = !info.enabled;
      approve.title = info.enabled ? '' : 'Activa la cola primero';
      approve.addEventListener('click', () => {
        approve.disabled = true;
        void invoke<string>('approve_queue_command', { id: item.id })
          .then((msg) => showMessage(msg, false))
          .catch((e: unknown) => showMessage(String(e), true))
          .finally(() => { void renderCommandQueue(); void refreshLayout(true); });
      });
      actions.append(approve);
    }
    const reject = document.createElement('button');
    reject.type = 'button';
    reject.className = 'danger';
    reject.textContent = 'Rechazar';
    reject.addEventListener('click', () => {
      void invoke<string>('reject_queue_command', { id: item.id })
        .then((msg) => showMessage(msg, false))
        .catch((e: unknown) => showMessage(String(e), true))
        .finally(() => void renderCommandQueue());
    });
    actions.append(reject);
    card.append(text, actions);
    list.append(card);
  }
  box.replaceChildren(status, row, list);
}
/** Aviso en el toolkit cuando Muse deja un comando (sin abrir
 * Herramientas a la fuerza): botón con conteo + mensaje una vez. */
async function pollCommandQueue(): Promise<void> {
  if (IS_PANEL) return;
  try {
    const info = await invoke<QueueInfo>('get_command_queue');
    const valid = info.pending.filter((p) => !p.error);
    const btn = document.getElementById('open-tools');
    if (btn) btn.textContent = valid.length ? `Herramientas (${valid.length})` : 'Herramientas';
    for (const item of valid) {
      if (!seenQueueIds.has(item.id)) {
        seenQueueIds.add(item.id);
        showMessage(`Comando Muse esperando aprobación en Herramientas: ${item.summary}`, false);
      }
    }
  } catch { /* la barra sigue usable */ }
}

/** Historial de navegación + pestañas cerradas restaurables (v0.7.7):
 * Rust lo persiste en state.json; aquí solo se busca/reabre/restaura. */
interface HistoryEntryInfo {
  id: number; url: string; title: string; source: string;
  window_label: string; opened_at: number; visits: number;
}
interface ClosedTabInfo {
  id: number; closed_at: number; window_label: string; window_title: string;
  container_label: string; name: string; url: string; inner_count: number; group_id: string;
}
interface HistoryInfo { entries: HistoryEntryInfo[]; closed: ClosedTabInfo[] }
let historyFilter = '';
function fmtWhen(secs: number): string {
  if (!secs) return '';
  return new Date(secs * 1000).toLocaleString('es-MX', {
    day: '2-digit', month: 'short', hour: '2-digit', minute: '2-digit',
  });
}
async function copyText(text: string): Promise<boolean> {
  try { await navigator.clipboard.writeText(text); return true; } catch {
    const ta = document.createElement('textarea');
    ta.value = text; ta.style.position = 'fixed'; ta.style.opacity = '0';
    document.body.appendChild(ta); ta.select();
    const ok = document.execCommand('copy'); ta.remove(); return ok;
  }
}
function historyButton(text: string, cls: string, fn: () => void): HTMLButtonElement {
  const b = document.createElement('button');
  b.type = 'button'; b.textContent = text; if (cls) b.className = cls;
  b.addEventListener('click', fn); return b;
}
async function renderHistory(): Promise<void> {
  const box = document.getElementById('history-panel');
  if (!box) return;
  let info: HistoryInfo;
  try {
    info = await invoke<HistoryInfo>('get_history');
  } catch (e) {
    box.textContent = `Historial no disponible: ${String(e)}`;
    return;
  }
  const nodes: HTMLElement[] = [];
  // --- Cerradas restaurables primero: es lo que se pierde. ---
  const closedHead = document.createElement('div');
  closedHead.className = 'tools-row';
  const closedTitle = document.createElement('strong');
  closedTitle.textContent = `Pestañas cerradas (${info.closed.length})`;
  closedHead.append(closedTitle);
  if (info.closed.length) {
    closedHead.append(
      historyButton('Restaurar todas', 'primary', () => {
        void invoke<number>('restore_all_closed', { windowLabel: WINDOW_LABEL })
          .then((n) => showMessage(`${n} pestaña(s) restauradas con su sesión.`, false))
          .catch((e: unknown) => showMessage(String(e), true))
          .finally(() => { void renderHistory(); void refreshLayout(true); });
      }),
      historyButton('Vaciar cerradas', 'danger', () => {
        void invoke('clear_history', { kind: 'closed' })
          .then(() => showMessage('Cerradas vaciadas.', false))
          .finally(() => void renderHistory());
      }),
    );
  }
  nodes.push(closedHead);
  if (!info.closed.length) {
    const empty = document.createElement('div');
    empty.textContent = 'Sin pestañas cerradas. Al cerrar una, queda aquí para restaurarla.';
    nodes.push(empty);
  }
  for (const c of info.closed.slice(0, 50)) {
    const card = document.createElement('div'); card.className = 'queue-item';
    const title = document.createElement('div');
    title.textContent = `${c.container_label ? 'Tab interna de ' : ''}${c.name}${c.inner_count ? ` · +${c.inner_count} interna(s)` : ''}`;
    const url = document.createElement('div'); url.className = 'history-url'; url.textContent = c.url;
    const meta = document.createElement('div'); meta.className = 'history-meta';
    meta.textContent = `Cerrada ${fmtWhen(c.closed_at)} · ventana ${c.window_title || c.window_label}${c.group_id ? ` · grupo ${c.group_id}` : ''}`;
    const actions = document.createElement('div'); actions.className = 'tools-row';
    actions.append(
      historyButton('Restaurar', 'primary', () => {
        void invoke<string>('restore_closed_tab', { id: c.id, windowLabel: WINDOW_LABEL })
          .then((msg) => showMessage(msg, false))
          .catch((e: unknown) => showMessage(String(e), true))
          .finally(() => { void renderHistory(); void refreshLayout(true); });
      }),
      historyButton('Copiar link', '', () => {
        void copyText(c.url).then((ok) => showMessage(ok ? 'Link copiado.' : c.url, !ok));
      }),
      historyButton('Borrar', 'danger', () => {
        void invoke('delete_closed_tab', { id: c.id }).finally(() => void renderHistory());
      }),
    );
    card.append(title, url, meta, actions); nodes.push(card);
  }
  // --- Historial de páginas/links abiertos. ---
  const head = document.createElement('div'); head.className = 'tools-row';
  const title = document.createElement('strong');
  title.textContent = `Historial (${info.entries.length})`;
  head.append(title);
  if (info.entries.length) {
    head.append(historyButton('Vaciar historial', 'danger', () => {
      void invoke('clear_history', { kind: 'history' })
        .then(() => showMessage('Historial vaciado.', false))
        .finally(() => void renderHistory());
    }));
  }
  nodes.push(head);
  const search = document.createElement('input');
  search.type = 'search'; search.placeholder = 'Buscar en el historial…';
  search.value = historyFilter; search.setAttribute('aria-label', 'Buscar en el historial');
  search.addEventListener('input', () => { historyFilter = search.value; void renderHistory(); });
  nodes.push(search);
  const q = historyFilter.trim().toLowerCase();
  const shown = info.entries
    .filter((h) => !q || `${h.url} ${h.title} ${h.source}`.toLowerCase().includes(q))
    .slice(0, 100);
  if (!shown.length) {
    const empty = document.createElement('div');
    empty.textContent = info.entries.length ? 'Nada coincide con la búsqueda.' : 'Todavía sin historial; se llena al navegar/abrir links.';
    nodes.push(empty);
  }
  for (const h of shown) {
    const card = document.createElement('div'); card.className = 'queue-item';
    const t = document.createElement('div'); t.textContent = h.title || h.url;
    const url = document.createElement('div'); url.className = 'history-url'; url.textContent = h.url;
    const meta = document.createElement('div'); meta.className = 'history-meta';
    meta.textContent = `${fmtWhen(h.opened_at)}${h.source ? ` · ${h.source}` : ''}${h.visits > 1 ? ` · ${h.visits} veces` : ''}`;
    const actions = document.createElement('div'); actions.className = 'tools-row';
    actions.append(
      historyButton('Abrir aquí', 'primary', () => {
        void invoke('open_tabs', { windowLabel: WINDOW_LABEL, url: h.url, count: 1 })
          .then(() => showMessage('Abierto en pestaña nueva de esta ventana.', false))
          .catch((e: unknown) => showMessage(String(e), true))
          .finally(() => { void renderHistory(); void refreshLayout(true); });
      }),
      historyButton('Navegador Mac', '', () => {
        void invoke('open_external', { url: h.url })
          .then(() => showMessage('Abierto en el navegador de la Mac.', false))
          .catch((e: unknown) => showMessage(String(e), true))
          .finally(() => void renderHistory());
      }),
      historyButton('Copiar', '', () => {
        void copyText(h.url).then((ok) => showMessage(ok ? 'Link copiado.' : h.url, !ok));
      }),
      historyButton('✕', 'danger', () => {
        void invoke('delete_history_entry', { id: h.id }).finally(() => void renderHistory());
      }),
    );
    card.append(t, url, meta, actions); nodes.push(card);
  }
  box.replaceChildren(...nodes);
  // Mantener el foco en el buscador tras re-render por tecla.
  if (q) {
    const again = box.querySelector<HTMLInputElement>('input[type="search"]');
    if (again && document.activeElement !== again) {
      again.focus(); again.setSelectionRange(again.value.length, again.value.length);
    }
  }
}

/** Live (v0.8.0, TonaLive integrado): cada Muse/contenedor tiene su
 * propio perfil de livestream (destinos+keys, fuente, calidad, puerto
 * local propios) y varios pueden transmitir a la vez. Las keys viajan
 * solo entre este panel y Rust (live.json 0600 en app-data); nunca a
 * state.json ni a logs, y nunca se mezclan entre perfiles. */
interface LiveDestination { id: string; name: string; server: string; key: string; enabled: boolean; note: string }
type LiveSource =
  | { kind: 'rtmp_local' }
  | { kind: 'camera'; video: string; audio: string }
  | { kind: 'screen'; audio: string; display?: string }
  | { kind: 'file'; path: string };
interface LiveConfig {
  destinations: LiveDestination[]; source: LiveSource;
  ingest_port: number; ingest_key: string;
  width: number; height: number; fps: number; video_kbps: number; audio_kbps: number;
}
interface LiveProfile { id: string; name: string; container_label: string; config: LiveConfig }
interface LiveProfileStatus { profile_id: string; running: boolean; log: string[] }
interface LiveStatus { ffmpeg_ok: boolean; profiles: LiveProfileStatus[] }
const LIVE_QUALITIES: Record<string, [number, number, number, number]> = {
  '1080p30': [1920, 1080, 30, 4500],
  '1080p60': [1920, 1080, 60, 6000],
  '720p30': [1280, 720, 30, 3000],
  'vertical': [1080, 1920, 30, 4500],
};

/* v0.9.5 selector real de cámara/pantalla/micrófono. */
interface LiveDevice { id:string; name:string; kind:string }
interface LiveDevices { ffmpeg_ok:boolean; video:LiveDevice[]; audio:LiveDevice[]; message:string }
let liveDevicesCache: LiveDevices | null = null;
let livePreviewStream: MediaStream | null = null;
async function loadLiveDevices(force=false): Promise<LiveDevices> {
  if(liveDevicesCache && !force) return liveDevicesCache;
  liveDevicesCache=await invoke<LiveDevices>('live_list_devices');
  return liveDevicesCache;
}
function renderLiveDevicePicker(box:HTMLElement,cfg:LiveConfig,profile:LiveProfile):void{
  const isCamera=cfg.source.kind==='camera';
  const note=document.createElement('div'); note.className='live-note';
  note.textContent=isCamera
    ? 'Elige tu cámara y micrófono por nombre. La primera prueba puede pedir permiso de Cámara/Micrófono para Muse Hub en macOS.'
    : 'Elige qué pantalla compartir y tu micrófono. La primera prueba puede pedir permiso de Grabación de pantalla para Muse Hub en macOS. Para una ventana concreta, usa OBS (Captura de ventana) como fuente.';
  const grid=document.createElement('div'); grid.className='live-device-grid';
  const makeSelect=(label:string)=>{const wrap=document.createElement('label');wrap.textContent=label;const sel=document.createElement('select');sel.setAttribute('aria-label',label);sel.appendChild(new Option('Cargando dispositivos…',''));wrap.appendChild(sel);grid.appendChild(wrap);return sel;};
  const videoSel=makeSelect(isCamera?'📷 Cámara':'🖥️ Pantalla a compartir');
  const audioSel=makeSelect('🎙️ Micrófono');
  const status=document.createElement('div'); status.className='live-note'; status.textContent='Detectando dispositivos…';
  const actions=document.createElement('span'); actions.className='tools-row';
  const refresh=document.createElement('button'); refresh.type='button'; refresh.textContent='↻ Actualizar dispositivos';
  const test=document.createElement('button'); test.type='button'; test.className='primary'; test.textContent='▶ Probar fuente (2 s)';
  const previewBtn=document.createElement('button'); previewBtn.type='button'; previewBtn.textContent='👁 Vista previa';
  const perm=document.createElement('button'); perm.type='button'; perm.textContent=isCamera?'Abrir permisos Cámara/Micrófono':'Abrir permiso Grabación de pantalla';
  actions.append(refresh,test,previewBtn,perm);
  const preview=document.createElement('video'); preview.className='live-preview'; preview.hidden=true; preview.autoplay=true; preview.muted=true; preview.playsInline=true;
  box.append(note,grid,actions,status,preview);
  const save=async(msg:string)=>{await invoke('live_save_profile',{profile});status.textContent=msg;showMessage(msg,false);};
  const fill=async(force=false)=>{
    try{
      const d=await loadLiveDevices(force); status.textContent=d.message;
      const videos=d.video.filter(x=>isCamera?x.kind==='camera':x.kind==='screen');
      const currentVideo=cfg.source.kind==='camera'?cfg.source.video:cfg.source.kind==='screen'?(cfg.source.display??'Capture screen 0'):'';
      videoSel.replaceChildren();
      if(!videos.length) videoSel.appendChild(new Option(isCamera?'Sin cámaras detectadas':'Sin pantallas detectadas',currentVideo));
      for(const dev of videos) videoSel.appendChild(new Option(dev.name,isCamera?dev.id:dev.name));
      if(currentVideo && ![...videoSel.options].some(o=>o.value===currentVideo)) videoSel.appendChild(new Option(`Actual: ${currentVideo}`,currentVideo));
      videoSel.value=currentVideo;
      const currentAudio=(cfg.source.kind==='camera'||cfg.source.kind==='screen')?cfg.source.audio:'0';
      audioSel.replaceChildren();
      if(!d.audio.length) audioSel.appendChild(new Option('Sin micrófonos detectados',currentAudio));
      for(const dev of d.audio) audioSel.appendChild(new Option(dev.name,dev.id));
      if(currentAudio && ![...audioSel.options].some(o=>o.value===currentAudio)) audioSel.appendChild(new Option(`Actual: ${currentAudio}`,currentAudio));
      audioSel.value=currentAudio;
    }catch(e){status.textContent=`No se pudieron listar dispositivos: ${String(e)}`;}
  };
  videoSel.addEventListener('change',()=>{if(cfg.source.kind==='camera')cfg.source.video=videoSel.value; if(cfg.source.kind==='screen')cfg.source.display=videoSel.value; void save(`${isCamera?'Cámara':'Pantalla'} guardada: ${videoSel.selectedOptions[0]?.textContent??videoSel.value}`).catch(e=>showMessage(String(e),true));});
  audioSel.addEventListener('change',()=>{if(cfg.source.kind==='camera'||cfg.source.kind==='screen')cfg.source.audio=audioSel.value; void save(`Micrófono guardado: ${audioSel.selectedOptions[0]?.textContent??audioSel.value}`).catch(e=>showMessage(String(e),true));});
  refresh.addEventListener('click',()=>{status.textContent='Actualizando dispositivos…';void fill(true);});
  test.addEventListener('click',()=>{
    test.disabled=true; test.textContent='Probando 2 segundos…'; status.textContent='Probando la fuente elegida, sin transmitir a ningún destino…';
    void invoke('live_save_profile',{profile})
      .then(()=>invoke<{ok:boolean;message:string}>('live_test_source',{profile}))
      .then(r=>{status.textContent=r.message;showMessage(r.message,!r.ok);})
      .catch(e=>{status.textContent=String(e);showMessage(String(e),true);})
      .finally(()=>{test.disabled=false;test.textContent='▶ Probar fuente (2 s)';});
  });
  perm.addEventListener('click',()=>{
    const kinds=isCamera?['camera','microphone']:['screen'];
    void (async()=>{for(const kind of kinds){const msg=await invoke<string>('live_open_privacy',{kind});status.textContent=msg;showMessage(msg,false);}})()
      .catch(e=>showMessage(String(e),true));
  });
  previewBtn.addEventListener('click',()=>{
    if(livePreviewStream){livePreviewStream.getTracks().forEach(t=>t.stop());livePreviewStream=null;preview.hidden=true;previewBtn.textContent='👁 Vista previa';return;}
    const media=navigator.mediaDevices;
    const request=isCamera?media?.getUserMedia({video:true,audio:false}):media?.getDisplayMedia({video:true,audio:false});
    if(!request){status.textContent='Este panel no pudo abrir vista previa; usa ▶ Probar fuente, que prueba ffmpeg de verdad.';return;}
    void request.then(stream=>{livePreviewStream=stream;preview.srcObject=stream;preview.hidden=false;previewBtn.textContent='Ocultar vista previa';status.textContent='Vista previa local (no se transmite). La prueba de 2 s confirma el dispositivo exacto de ffmpeg.';})
      .catch(e=>{status.textContent=`Vista previa no permitida: ${String(e)}. Abre permisos y usa ▶ Probar fuente.`;});
  });
  void fill();
}

let liveProfiles: LiveProfile[] = [];
let liveSelectedId = '';
let livePoll: number | undefined;
function liveProfile(): LiveProfile | undefined {
  return liveProfiles.find((p) => p.id === liveSelectedId) ?? liveProfiles[0];
}
async function renderLive(refetch = true): Promise<void> {
  const box = document.getElementById('live-panel');
  if (!box) return;
  // v0.8.2: refetch=false re-dibuja desde el estado local. Antes
  // cada clic de fuente llamaba renderLive() que recargaba perfiles
  // de Rust y descartaba la selección sin guardar: parecía que los
  // botones Cámara/Pantalla/Archivo no dejaban seleccionar.
  if (refetch || !liveProfiles.length) try {
    const all = await invoke<{ profiles: LiveProfile[] }>('live_get_profiles');
    liveProfiles = all.profiles;
    if (!liveProfiles.some((p) => p.id === liveSelectedId)) {
      liveSelectedId = liveProfiles[0]?.id ?? '';
    }
  } catch (e) {
    box.textContent = `No se pudo cargar Live: ${String(e)}`;
    return;
  }
  const profile = liveProfile();
  if (!profile) return;
  const cfg = profile.config;
  box.replaceChildren();

  const purpose = document.createElement('div');
  purpose.className = 'live-purpose';
  purpose.textContent = 'Transmites una vez y sale en todas tus redes a la vez. Cada Muse tiene su propio live.';
  box.appendChild(purpose);
  const flow = document.createElement('div');
  flow.className = 'live-flow';
  flow.textContent = '1 FUENTE (tu video)  →  Muse Hub reparte  →  2 DESTINOS (tus redes)';
  box.appendChild(flow);

  const warn = document.createElement('div');
  warn.id = 'live-ffmpeg-warn';
  warn.className = 'live-warn';
  warn.hidden = true;
  const warnText = document.createElement('div');
  warnText.id = 'live-ffmpeg-text';
  warnText.textContent = '⚠️ Falta ffmpeg, el motor que reparte el video. Puedes elegir fuente y destinos desde ya; solo Iniciar live necesita ffmpeg.';
  const warnRow = document.createElement('span');
  warnRow.className = 'tools-row';
  const installBtn = document.createElement('button');
  installBtn.id = 'live-ffmpeg-install';
  installBtn.className = 'primary';
  installBtn.textContent = 'Instalar ffmpeg';
  const recheckBtn = document.createElement('button');
  recheckBtn.id = 'live-ffmpeg-recheck';
  recheckBtn.textContent = 'Volver a comprobar';
  const warnMsg = document.createElement('div');
  warnMsg.id = 'live-ffmpeg-msg';
  warnMsg.className = 'live-note';
  installBtn.addEventListener('click', () => {
    // Confirmación visible en dos pasos: nada se instala con un
    // clic accidental. Rust detecta Homebrew; sin brew devuelve
    // instrucciones paso a paso y no ejecuta nada.
    if (installBtn.dataset.armed !== '1') {
      installBtn.dataset.armed = '1';
      installBtn.textContent = '¿Seguro? Ejecutar brew install ffmpeg';
      warnMsg.textContent = 'Se ejecutará "brew install ffmpeg" en esta Mac. Puede tardar unos minutos y pedir tu contraseña de Mac en la ventana del sistema, nunca aquí.';
      return;
    }
    installBtn.disabled = true;
    installBtn.textContent = 'Instalando ffmpeg…';
    warnMsg.textContent = 'Instalando con Homebrew, no cierres Muse Hub…';
    void invoke<{ ffmpeg_ok: boolean; brew_ok: boolean; message: string }>('live_install_ffmpeg')
      .then((r) => {
        warnMsg.textContent = r.message;
        showMessage(r.message, !r.ffmpeg_ok);
        return pollLive();
      })
      .catch((e: unknown) => { warnMsg.textContent = String(e); showMessage(String(e), true); })
      .finally(() => {
        installBtn.disabled = false;
        installBtn.dataset.armed = '';
        installBtn.textContent = 'Instalar ffmpeg';
      });
  });
  recheckBtn.addEventListener('click', () => {
    void pollLive().then(() => {
      const still = document.getElementById('live-ffmpeg-warn')?.hidden === false;
      warnMsg.textContent = still
        ? 'Todavía no aparece ffmpeg. Si lo acabas de instalar, espera unos segundos y vuelve a comprobar.'
        : 'ffmpeg detectado. Ya puedes iniciar el live.';
    });
  });
  // Damian: el comando tal cual, visible y copiable.
  const cmdRow = document.createElement('span');
  cmdRow.className = 'tools-row';
  const cmdInput = document.createElement('input');
  cmdInput.type = 'text';
  cmdInput.value = 'brew install ffmpeg';
  cmdInput.readOnly = true;
  cmdInput.spellcheck = false;
  cmdInput.setAttribute('aria-label', 'Comando para instalar ffmpeg en Terminal');
  const copyCmdBtn = document.createElement('button');
  copyCmdBtn.textContent = 'Copiar comando';
  copyCmdBtn.addEventListener('click', () => {
    void navigator.clipboard.writeText('brew install ffmpeg')
      .then(() => showMessage('Comando copiado: brew install ffmpeg. Pégalo en Terminal y luego pulsa Volver a comprobar.', false))
      .catch(() => { cmdInput.select(); showMessage('Cópialo manualmente, está seleccionado.', true); });
  });
  cmdRow.append(cmdInput, copyCmdBtn);
  warnRow.append(installBtn, recheckBtn);
  warn.append(warnText, cmdRow, warnRow, warnMsg);
  box.appendChild(warn);

  // Selector de perfil + crear desde contenedor.
  const profileRow = document.createElement('span');
  profileRow.className = 'tools-row';
  const profileSel = document.createElement('select');
  profileSel.setAttribute('aria-label', 'Perfil de live (cada Muse el suyo)');
  for (const p of liveProfiles) profileSel.appendChild(new Option(`Perfil: ${p.name}`, p.id));
  profileSel.value = profile.id;
  profileSel.addEventListener('change', () => { liveSelectedId = profileSel.value; showMessage(`Perfil Live: ${profileSel.selectedOptions[0]?.textContent ?? ''}`, false); void renderLive(false); });
  const containerSel = document.createElement('select');
  containerSel.setAttribute('aria-label', 'Crear perfil desde un contenedor');
  containerSel.appendChild(new Option('Crear perfil desde contenedor…', ''));
  for (const tab of layout?.tabs ?? []) {
    const label = tab.name || accountOf(tab) || `Bot ${tab.slot}`;
    containerSel.appendChild(new Option(label, tab.label));
  }
  containerSel.addEventListener('change', () => {
    const tab = (layout?.tabs ?? []).find((t) => t.label === containerSel.value);
    if (!tab) return;
    const name = tab.name || accountOf(tab) || `Bot ${tab.slot}`;
    void invoke<{ profiles: LiveProfile[] }>('live_create_profile', { name, containerLabel: tab.label })
      .then((all) => {
        liveProfiles = all.profiles;
        liveSelectedId = liveProfiles[liveProfiles.length - 1]?.id ?? '';
        showMessage(`Perfil Live creado para ${name}, con puerto y keys propios.`, false);
        return renderLive();
      })
      .catch((e: unknown) => showMessage(String(e), true));
  });
  const deleteBtn = document.createElement('button');
  deleteBtn.textContent = 'Borrar perfil';
  deleteBtn.addEventListener('click', () => {
    if (deleteBtn.dataset.armed !== '1') {
      deleteBtn.dataset.armed = '1';
      deleteBtn.textContent = '¿Seguro? Borrar';
      return;
    }
    void invoke<{ profiles: LiveProfile[] }>('live_delete_profile', { profileId: profile.id })
      .then((all) => { liveProfiles = all.profiles; liveSelectedId = liveProfiles[0]?.id ?? ''; return renderLive(); })
      .catch((e: unknown) => showMessage(String(e), true));
  });
  profileRow.append(profileSel, containerSel, deleteBtn);
  box.appendChild(profileRow);
  const profileNote = document.createElement('div');
  profileNote.className = 'live-note';
  profileNote.textContent = 'Puedes tener varios perfiles EN VIVO al mismo tiempo, uno por Muse.';
  box.appendChild(profileNote);

  // 1) FUENTE
  const sourceTitle = document.createElement('h4');
  sourceTitle.className = 'live-section';
  sourceTitle.textContent = '1 · FUENTE — ¿de dónde sale tu video?';
  box.appendChild(sourceTitle);
  const sourceOptions: [LiveSource['kind'], string][] = [
    ['rtmp_local', 'OBS (recomendado)'],
    ['camera', 'Cámara + micrófono'],
    ['screen', 'Pantalla + micrófono'],
    ['file', 'Archivo en loop'],
  ];
  const sourceRow = document.createElement('span');
  sourceRow.className = 'tools-row';
  for (const [kind, label] of sourceOptions) {
    const btn = document.createElement('button');
    btn.textContent = label;
    btn.className = cfg.source.kind === kind ? 'primary' : '';
    btn.setAttribute('aria-pressed', String(cfg.source.kind === kind));
    btn.addEventListener('click', () => {
      cfg.source = kind === 'camera' ? { kind, video: '0', audio: '0' }
        : kind === 'screen' ? { kind, audio: '0', display: 'Capture screen 0' }
        : kind === 'file' ? { kind, path: '' }
        : { kind: 'rtmp_local' };
      showMessage(`Fuente: ${label}. Guardando…`, false);
      void invoke('live_save_profile', { profile }).then(() => showMessage(`Fuente guardada: ${label}.`, false)).catch((e: unknown) => showMessage(String(e), true));
      void renderLive(false);
    });
    sourceRow.appendChild(btn);
  }
  box.appendChild(sourceRow);
  const sourceExtra = document.createElement('div');
  sourceExtra.className = 'live-dest';
  if (cfg.source.kind === 'rtmp_local') {
    const server = `rtmp://127.0.0.1:${cfg.ingest_port}/live`;
    const steps = document.createElement('div');
    steps.className = 'live-note';
    steps.textContent = `En OBS: Ajustes → Emisión → Servicio: Personalizado. Pega este servidor y esta clave (son solo de este perfil, en tu compu), dale "Iniciar transmisión" en OBS y luego ▶ Iniciar live aquí.`;
    const copyRow = (label: string, value: string): HTMLElement => {
      const row = document.createElement('span');
      row.className = 'tools-row';
      const input = document.createElement('input');
      input.type = 'text'; input.value = value; input.readOnly = true; input.spellcheck = false;
      input.setAttribute('aria-label', label);
      const copy = document.createElement('button');
      copy.textContent = `Copiar ${label}`;
      copy.addEventListener('click', () => {
        void navigator.clipboard.writeText(value)
          .then(() => showMessage(`${label} copiado.`, false))
          .catch(() => { input.select(); showMessage('Cópialo manualmente, está seleccionado.', true); });
      });
      row.append(input, copy);
      return row;
    };
    sourceExtra.append(steps, copyRow('servidor', server), copyRow('clave', cfg.ingest_key));
  } else if (cfg.source.kind === 'camera' || cfg.source.kind === 'screen') {
    renderLiveDevicePicker(sourceExtra,cfg,profile);
  } else {
    const src = cfg.source;
    const row = document.createElement('span');
    row.className = 'tools-row';
    const path = document.createElement('input');
    path.type = 'text'; path.value = src.path; path.placeholder = 'Ruta del archivo de video (ej. /Users/tu/Video.mp4)';
    path.addEventListener('input', () => { src.path = path.value; });
    const picker = document.createElement('input');
    picker.type = 'file';
    picker.accept = 'video/*';
    picker.setAttribute('aria-label', 'Elegir archivo de video');
    picker.addEventListener('change', () => {
      const file = picker.files?.[0] as (File & { path?: string }) | undefined;
      if (file?.path) { src.path = file.path; path.value = file.path; }
      else if (file) showMessage(`Elegiste ${file.name}; pega su ruta completa en el campo para transmitirlo.`, true);
    });
    row.append(path, picker);
    sourceExtra.appendChild(row);
  }
  box.appendChild(sourceExtra);

  // Calidad
  const qualityRow = document.createElement('span');
  qualityRow.className = 'tools-row';
  const qualityLabel = document.createElement('span');
  qualityLabel.textContent = 'Calidad:';
  const qualitySel = document.createElement('select');
  qualitySel.setAttribute('aria-label', 'Calidad del live');
  qualitySel.append(
    new Option('1080p30', '1080p30'), new Option('1080p60', '1080p60'),
    new Option('720p', '720p30'), new Option('Vertical 1080×1920', 'vertical'),
  );
  const currentQ = Object.entries(LIVE_QUALITIES)
    .find(([, [w, h, f]]) => w === cfg.width && h === cfg.height && f === cfg.fps);
  qualitySel.value = currentQ ? currentQ[0] : '1080p30';
  qualitySel.addEventListener('change', () => {
    const [w, h, f, kbps] = LIVE_QUALITIES[qualitySel.value];
    cfg.width = w; cfg.height = h; cfg.fps = f; cfg.video_kbps = kbps;
    void invoke('live_save_profile', { profile }).then(() => showMessage(`Calidad guardada: ${qualitySel.value}.`, false)).catch((e: unknown) => showMessage(String(e), true));
  });
  qualityRow.append(qualityLabel, qualitySel);
  box.appendChild(qualityRow);

  // 2) DESTINOS
  const destTitle = document.createElement('h4');
  destTitle.className = 'live-section';
  destTitle.textContent = '2 · DESTINOS — ¿a qué redes sale? (activa y pega la key de cada una)';
  box.appendChild(destTitle);
  for (const dest of cfg.destinations) {
    const card = document.createElement('div');
    card.className = 'live-dest';
    const head = document.createElement('label');
    head.className = 'live-dest-head';
    const toggle = document.createElement('input');
    toggle.type = 'checkbox';
    toggle.checked = dest.enabled;
    toggle.addEventListener('change', () => { dest.enabled = toggle.checked; showMessage(`${dest.name} ${dest.enabled ? 'activado' : 'desactivado'}; guarda el perfil para conservarlo.`, false); });
    head.append(toggle, document.createTextNode(dest.name));
    const serverRow = document.createElement('span');
    serverRow.className = 'tools-row';
    const server = document.createElement('input');
    server.type = 'text'; server.value = dest.server; server.spellcheck = false;
    server.placeholder = 'Servidor rtmp://…';
    server.setAttribute('aria-label', `Servidor de ${dest.name}`);
    server.addEventListener('input', () => { dest.server = server.value; });
    serverRow.appendChild(server);
    const keyRow = document.createElement('span');
    keyRow.className = 'tools-row';
    const key = document.createElement('input');
    key.type = 'password'; key.value = dest.key; key.spellcheck = false;
    key.placeholder = 'Stream key';
    key.autocomplete = 'off';
    key.setAttribute('aria-label', `Stream key de ${dest.name}`);
    key.addEventListener('input', () => { dest.key = key.value; });
    const show = document.createElement('button');
    show.textContent = 'Mostrar';
    show.addEventListener('click', () => {
      key.type = key.type === 'password' ? 'text' : 'password';
      show.textContent = key.type === 'password' ? 'Mostrar' : 'Ocultar';
    });
    keyRow.append(key, show);
    card.append(head, serverRow, keyRow);
    if (dest.note) {
      const note = document.createElement('div');
      note.className = 'live-note';
      note.textContent = dest.note;
      card.appendChild(note);
    }
    box.appendChild(card);
  }

  const actions = document.createElement('span');
  actions.className = 'tools-row';
  const startBtn = document.createElement('button');
  startBtn.id = 'live-start';
  startBtn.className = 'primary';
  startBtn.textContent = `▶ Iniciar live (${profile.name})`;
  startBtn.addEventListener('click', () => {
    void invoke('live_start', { profile })
      .then(() => { showMessage(`Live de ${profile.name} iniciado.`, false); void pollLive(); })
      .catch((e: unknown) => showMessage(String(e), true));
  });
  const stopBtn = document.createElement('button');
  stopBtn.id = 'live-stop';
  stopBtn.className = 'danger';
  stopBtn.textContent = '■ Detener';
  stopBtn.addEventListener('click', () => {
    void invoke('live_stop', { profileId: profile.id })
      .then(() => { showMessage(`Live de ${profile.name} detenido.`, false); void pollLive(); })
      .catch((e: unknown) => showMessage(String(e), true));
  });
  const saveBtn = document.createElement('button');
  saveBtn.textContent = 'Guardar perfil';
  saveBtn.addEventListener('click', () => {
    void invoke('live_save_profile', { profile })
      .then(() => showMessage(`Perfil ${profile.name} guardado en esta computadora.`, false))
      .catch((e: unknown) => showMessage(String(e), true));
  });
  const statusEl = document.createElement('span');
  statusEl.id = 'live-status';
  statusEl.className = 'live-status';
  statusEl.textContent = 'Sin transmitir';
  actions.append(startBtn, stopBtn, saveBtn, statusEl);
  box.appendChild(actions);
  const logEl = document.createElement('div');
  logEl.id = 'live-log';
  logEl.className = 'live-log';
  logEl.textContent = 'El log de este perfil aparece aquí (sin stream keys).';
  box.appendChild(logEl);
  void pollLive();
  if (livePoll === undefined) {
    livePoll = window.setInterval(() => { void pollLive(); }, 2000);
  }
}
async function pollLive(): Promise<void> {
  const statusEl = document.getElementById('live-status');
  if (!statusEl) return;
  // v0.9.10: sin sondear Live cada 2 s con Herramientas cerrado.
  if (document.getElementById('tools-dialog')?.hidden) return;
  let status: LiveStatus;
  try {
    status = await invoke<LiveStatus>('live_status');
  } catch {
    return;
  }
  const mine = status.profiles.find((p) => p.profile_id === liveSelectedId);
  const othersLive = status.profiles.filter((p) => p.running && p.profile_id !== liveSelectedId).length;
  statusEl.textContent = mine?.running
    ? '🔴 EN VIVO'
    : othersLive ? `Sin transmitir (otros ${othersLive} en vivo)` : 'Sin transmitir';
  statusEl.classList.toggle('on', Boolean(mine?.running));
  const warn = document.getElementById('live-ffmpeg-warn');
  if (warn) warn.hidden = status.ffmpeg_ok;
  const startBtn = document.getElementById('live-start') as HTMLButtonElement | null;
  if (startBtn) startBtn.disabled = Boolean(mine?.running) || !status.ffmpeg_ok;
  const logEl = document.getElementById('live-log');
  if (logEl && mine && mine.log.length) {
    const nearBottom = logEl.scrollHeight - logEl.scrollTop - logEl.clientHeight < 40;
    logEl.textContent = mine.log.join('\n');
    if (nearBottom) logEl.scrollTop = logEl.scrollHeight;
  }
}
async function openTools(): Promise<void> {
  await refreshLayout(true, true);
  renderToolsTabs();
  renderTagFilter();
  renderTemplates();
  renderToolsLists();
  renderToolbarManager();
  await renderLive();
  await renderSharedProfiles();
  await renderControlApi();
  await renderCommandQueue();
  await renderHistory();
  if (!IS_PANEL) {
    await invoke('set_tabs_visible', { windowLabel: WINDOW_LABEL, visible: false }).catch(() => undefined);
  }
  toolsDialog.hidden = false;
  try {
    if (sessionStorage.getItem('musehub-open-live') === '1') {
      sessionStorage.removeItem('musehub-open-live');
      document.getElementById('live-title')?.scrollIntoView({ block: 'start' });
    }
  } catch { /* sin scroll, el panel Live sigue en Herramientas */ }
}
async function closeTools(): Promise<void> {
  if (IS_PANEL) { await getCurrentWindow().close(); return; }
  toolsDialog.hidden = true;
  if (!listMode) {
    await invoke('set_tabs_visible', { windowLabel: WINDOW_LABEL, visible: true }).catch(() => undefined);
  }
  await refreshLayout(true);
}
document.getElementById('open-tools')?.addEventListener('click', () => void openPanel('tools'));
document.getElementById('open-live')?.addEventListener('click', () => {
  try { sessionStorage.setItem('musehub-open-live', '1'); } catch { /* panel igual abre */ }
  void openPanel('tools');
});
document.getElementById('tools-close')?.addEventListener('click', () => void closeTools());
document.getElementById('tools-select-all')?.addEventListener('click', () => {
  toolsDialog.querySelectorAll<HTMLInputElement>('.tool-tab-check').forEach((c) => { c.checked = true; });
});
document.getElementById('tools-select-none')?.addEventListener('click', () => {
  toolsDialog.querySelectorAll<HTMLInputElement>('.tool-tab-check').forEach((c) => { c.checked = false; });
});
document.getElementById('tools-send-selected')?.addEventListener('click', async () => {
  const labels = selectedLabels();
  if (!labels.length) {
    showMessage('Selecciona al menos una pestaña.', true);
    return;
  }
  const toolsText = (document.getElementById('tools-message') as HTMLInputElement | null)?.value ?? '';
  if (!IS_PANEL) await closeTools();
  await sendBroadcast(labels, toolsText || undefined);
});
document.getElementById('template-use')?.addEventListener('click', () => {
  const select = document.getElementById('template-select') as HTMLSelectElement;
  const templates = loadJson<string[]>('musehub-templates', []);
  broadcastTextEl.value = templates[Number(select.value)] ?? '';
  const tm = document.getElementById('tools-message') as HTMLInputElement | null;
  if (tm) tm.value = broadcastTextEl.value;
  if (!IS_PANEL) void closeTools().then(() => broadcastTextEl.focus());
});
document.getElementById('template-save')?.addEventListener('click', () => {
  const text = ((document.getElementById('tools-message') as HTMLInputElement | null)?.value || broadcastTextEl.value).trim();
  if (!text) { showMessage('Escribe el mensaje primero.', true); return; }
  const templates = loadJson<string[]>('musehub-templates', []);
  if (!templates.includes(text)) templates.unshift(text);
  saveJson('musehub-templates', templates.slice(0, 30));
  renderTemplates();
  showMessage('Plantilla guardada.', false);
});
document.getElementById('template-delete')?.addEventListener('click', () => {
  const select = document.getElementById('template-select') as HTMLSelectElement;
  const templates = loadJson<string[]>('musehub-templates', []);
  templates.splice(Number(select.value), 1);
  saveJson('musehub-templates', templates);
  renderTemplates();
});
document.getElementById('tag-filter')?.addEventListener('change', (event) => {
  const value = (event.target as HTMLSelectElement).value;
  searchTabEl.value = value;
  searchQuery = value.toLowerCase();
  positionHeaders();
});

/** Panel de estado + aviso cuando una Muse termina (ocupada → libre). */
const busyBefore = new Map<string, boolean>();
async function refreshStatus(showPanel: boolean): Promise<void> {
  try {
    const statuses = await invoke<TabStatus[]>('check_tabs_status', { windowLabel: WINDOW_LABEL });
    // v0.20: statuses trae TODAS las ventanas; la cola es global.
    for (const st of statuses) statusByLabel.set(st.label, st);
    // attempted se limpia cuando la tarjeta desaparece.
    for (const key of [...approvalAttempted]) {
      const label = key.split('|')[0];
      if (!statusByLabel.get(label)?.approval) approvalAttempted.delete(key);
    }
    for (const st of statuses) {
      if (busyBefore.get(st.label) && !st.busy && !st.suspended) {
        showMessage(`✅ ${st.name || `Pestaña ${st.slot}`} terminó.`, false);
        if ('Notification' in window && Notification.permission === 'granted') {
          new Notification('Muse Hub', { body: `${st.name || `Pestaña ${st.slot}`} terminó.` });
        }
      }
      busyBefore.set(st.label, st.busy);
    }
    if (showPanel) {
      const panel = document.getElementById('tools-status-panel') as HTMLElement;
      const table = document.createElement('table');
      const head = document.createElement('tr');
      head.innerHTML = '<th>#</th><th>Cuenta</th><th>Estado</th><th>Composer</th><th>Sesión</th>';
      table.appendChild(head);
      for (const st of statuses.filter((x) => !x.window_label || x.window_label === WINDOW_LABEL)) {
        const row = document.createElement('tr');
        const state = st.suspended ? '⏸ suspendida' : st.busy ? '⏳ trabajando' : st.expired ? '⚠️ caducada?' : 'libre';
        const cells = [String(st.slot), st.name || st.account || st.email || st.host || '-', state,
          st.composer ? 'sí' : 'no', st.expired ? 'revisar login' : st.is_muse ? 'muse.ai' : st.host];
        for (const cell of cells) {
          const td = document.createElement('td');
          td.textContent = cell;
          row.appendChild(td);
        }
        table.appendChild(row);
      }
      panel.replaceChildren(table);
    }
    await refreshLayout(true);
    if (drawerOpen) { renderSidebar(); renderApprovalQueue(); }
    if (!toolsDialog.hidden) renderToolsTabs();
  } catch (error) {
    if (showPanel) showMessage(String(error), true);
  }
}
document.getElementById('tools-status')?.addEventListener('click', () => void refreshStatus(true));
// v0.6.7 (50 pestañas): sin polling automático de estado (serían 50 eval);
// el panel de estado es manual desde Herramientas.

const armedTools = new Map<string, number>();
const toolsInFlight = new Set<string>();
async function toolsAction(command: string, args: Record<string, unknown>, confirmText: string | null, done: (n: number) => string, btn?: HTMLButtonElement): Promise<void> {
  // v0.8.9: window.confirm NO abre en WKWebView/Tauri (botones
  // muertos). Confirmación en 2 clics con feedback visible.
  if (confirmText && armedTools.get(command) !== 1) {
    armedTools.set(command, 1);
    if (btn) { const old = btn.textContent; btn.textContent = '¿Seguro? Clic otra vez'; btn.classList.add('danger'); setTimeout(() => { armedTools.delete(command); btn.textContent = old; btn.classList.remove('danger'); }, 6000); }
    showMessage(`${confirmText} Da clic otra vez para confirmar.`, true);
    return;
  }
  armedTools.delete(command);
  if (toolsInFlight.has(command)) return;
  toolsInFlight.add(command);
  showMessage('Trabajando…', false);
  try {
    const n = await invoke<number>(command, { windowLabel: WINDOW_LABEL, ...args });
    showMessage(done(n), false);
  } catch (error) {
    showMessage(String(error), true);
  }
  toolsInFlight.delete(command);
  await refreshLayout(true);
  renderToolsTabs();
}
document.getElementById('tools-reload-all')?.addEventListener('click', () =>
  void toolsAction('reload_all', {}, null, (n) => `Recargando ${n} pestaña(s) escalonado…`, document.getElementById('tools-reload-all') as HTMLButtonElement));

/* v0.9.5 administrar botones: mostrar/ocultar/reordenar toolbar
   expandido y franja colapsada. Persistente en localStorage de la
   app; storage event lo aplica también si se edita desde el panel
   Herramientas en ventana aparte. */
const TOOLBAR_ITEMS: [string,string][] = [
  ['url','URL a abrir'],['open-n','＋ Abrir N pestañas'],['preset','Tamaño'],
  ['columns','Columnas'],['rows','Filas'],['zoom','Zoom general'],['arrows','▲▼ Subir/Bajar'],
  ['new-group','Nuevo grupo'],['close-all','Cerrar todas'],['broadcast-text','Mensaje para todas'],
  ['broadcast-send','Enviar a todas'],['broadcast-delay','Cada N segundos'],['all-tabs','↩ Todas las tabs'],
  ['search','Buscar bot'],['group-filter','Grupo activo'],['group-window','Ventana de grupo'],
  ['groups','Grupos'],['cards','⊞ Tarjetas'],['list','Lista'],['tools','Herramientas'],['live','🔴 Live'],
];
const QUICK_ITEMS: [string,string][] = [
  ['quick-restart','↻ Reiniciar'],['quick-reload','Recargar'],['quick-cards','⊞ Tarjetas'],
  ['quick-list','Lista'],['quick-tools','Herramientas'],['quick-live','🔴 Live'],
  ['quick-groups','👥 Grupos'],['quick-all-tabs','↩ Todas'],
];
interface ToolbarConfig { toolbarOrder:string[]; toolbarHidden:string[]; quickOrder:string[]; quickHidden:string[] }
function toolbarConfig(): ToolbarConfig {
  const d: ToolbarConfig = { toolbarOrder:TOOLBAR_ITEMS.map(x=>x[0]), toolbarHidden:[], quickOrder:QUICK_ITEMS.map(x=>x[0]), quickHidden:[] };
  const c = loadJson<Partial<ToolbarConfig>>('musehub-toolbar-v095', {});
  const merge=(saved:string[]|undefined,all:[string,string][])=>[...(saved??[]).filter(id=>all.some(x=>x[0]===id)),...all.map(x=>x[0]).filter(id=>!(saved??[]).includes(id))];
  return { toolbarOrder:merge(c.toolbarOrder,TOOLBAR_ITEMS), toolbarHidden:(c.toolbarHidden??[]).filter(id=>TOOLBAR_ITEMS.some(x=>x[0]===id)),
    quickOrder:merge(c.quickOrder,QUICK_ITEMS), quickHidden:(c.quickHidden??[]).filter(id=>QUICK_ITEMS.some(x=>x[0]===id)) };
}
function applyToolbarConfig(): void {
  const c=toolbarConfig();
  document.querySelectorAll<HTMLElement>('[data-tool]').forEach(el=>{
    const id=el.dataset.tool??''; el.style.order=String(c.toolbarOrder.indexOf(id));
    el.classList.toggle('tool-hidden',c.toolbarHidden.includes(id));
  });
  for(const [id] of QUICK_ITEMS){ const el=document.getElementById(id); if(el){el.style.order=String(c.quickOrder.indexOf(id)); el.classList.toggle('tool-hidden',c.quickHidden.includes(id));} }
}
function renderToolbarManager(): void {
  const box=document.getElementById('toolbar-manager'); if(!box) return;
  const c=toolbarConfig(); box.replaceChildren();
  const grid=document.createElement('div'); grid.className='toolbar-manager-grid';
  const section=(title:string,items:[string,string][],order:string[],hidden:string[],save:(o:string[],h:string[])=>void)=>{
    const wrap=document.createElement('div'); const h=document.createElement('h4'); h.textContent=title; wrap.appendChild(h);
    const list=document.createElement('div'); list.className='toolbar-manager-list';
    order.forEach((id,idx)=>{
      const label=items.find(x=>x[0]===id)?.[1]??id;
      const row=document.createElement('div'); row.className='toolbar-manager-row';
      const lab=document.createElement('label'); const check=document.createElement('input'); check.type='checkbox'; check.checked=!hidden.includes(id);
      check.addEventListener('change',()=>{ const next=check.checked?hidden.filter(x=>x!==id):[...hidden,id]; save(order,next); });
      lab.append(check,document.createTextNode(label));
      const up=document.createElement('button'); up.type='button'; up.textContent='↑'; up.title=`Subir ${label}`; up.disabled=idx===0;
      up.addEventListener('click',()=>{ const o=[...order]; [o[idx-1],o[idx]]=[o[idx],o[idx-1]]; save(o,hidden); });
      const down=document.createElement('button'); down.type='button'; down.textContent='↓'; down.title=`Bajar ${label}`; down.disabled=idx===order.length-1;
      down.addEventListener('click',()=>{ const o=[...order]; [o[idx+1],o[idx]]=[o[idx],o[idx+1]]; save(o,hidden); });
      row.append(lab,up,down); list.appendChild(row);
    });
    wrap.appendChild(list); return wrap;
  };
  grid.append(
    section('Toolbar expandido',TOOLBAR_ITEMS,c.toolbarOrder,c.toolbarHidden,(o,h)=>{saveJson('musehub-toolbar-v095',{...toolbarConfig(),toolbarOrder:o,toolbarHidden:h});applyToolbarConfig();renderToolbarManager();showMessage('Botones del toolbar guardados.',false);}),
    section('Franja colapsada',QUICK_ITEMS,c.quickOrder,c.quickHidden,(o,h)=>{saveJson('musehub-toolbar-v095',{...toolbarConfig(),quickOrder:o,quickHidden:h});applyToolbarConfig();renderToolbarManager();showMessage('Botones de la franja colapsada guardados.',false);}),
  );
  const reset=document.createElement('button'); reset.type='button'; reset.textContent='Restablecer botones';
  reset.addEventListener('click',()=>{saveJson('musehub-toolbar-v095',{});applyToolbarConfig();renderToolbarManager();showMessage('Botones restablecidos.',false);});
  box.append(grid,reset);
}
applyToolbarConfig();
window.addEventListener('storage',(e)=>{ if(e.key==='musehub-toolbar-v095') applyToolbarConfig(); });

// v0.9.4 acciones rápidas en franja colapsada.
document.getElementById('quick-restart')?.addEventListener('click', () =>
  void toolsAction('restart_all_tabs', {}, null, (n) => `Reiniciando ${n} pestaña(s) una por una…`, document.getElementById('quick-restart') as HTMLButtonElement));
document.getElementById('quick-reload')?.addEventListener('click', () =>
  void toolsAction('reload_all', {}, null, (n) => `Recargando ${n} pestaña(s) escalonado…`, document.getElementById('quick-reload') as HTMLButtonElement));
for (const [q, t] of [['quick-cards','toggle-cards'],['quick-list','toggle-list'],['quick-tools','open-tools'],['quick-live','open-live'],['quick-groups','open-groups'],['quick-all-tabs','back-all-tabs']] as const) {
  document.getElementById(q)?.addEventListener('click', () => document.getElementById(t)?.click());
}
document.getElementById('tools-open-url-all')?.addEventListener('click', () =>
  void toolsAction('open_url_all', { url: urlInput.value },
    `¿Abrir ${urlInput.value} en TODAS las pestañas de esta ventana? Se pierde la página actual de cada una.`,
    (n) => `URL abierta en ${n} pestaña(s).`, document.getElementById('tools-open-url-all') as HTMLButtonElement));
document.getElementById('tools-suspend-inactive')?.addEventListener('click', () =>
  void toolsAction('suspend_inactive', {}, '¿Suspender todas menos la enfocada/primera? Las sesiones se conservan.',
    (n) => `${n} pestaña(s) suspendidas.`, document.getElementById('tools-suspend-inactive') as HTMLButtonElement));
document.getElementById('tools-close-duplicates')?.addEventListener('click', () =>
  void toolsAction('close_duplicates', {},
    '¿Cerrar duplicadas (misma URL + mismo nombre/correo)? Nunca cierra por URL sola.',
    (n) => n ? `${n} duplicada(s) cerradas.` : 'Sin duplicadas.', document.getElementById('tools-close-duplicates') as HTMLButtonElement));
document.getElementById('tools-export')?.addEventListener('click', async () => {
  await refreshLayout(true, true);
  const data = {
    app: 'muse-hub', version: 1, exportedAt: new Date().toISOString(),
    tabs: (layout?.tabs ?? []).map((t) => ({ slot: t.slot, name: t.name ?? '', account: t.account ?? '', avatar_url: t.avatar_url ?? '', tag: t.tag ?? '', group_id: t.group_id ?? '', color: t.color ?? '', url: t.url, zoom: t.zoom })),
  };
  const blob = new Blob([JSON.stringify(data, null, 2)], { type: 'application/json' });
  const a = document.createElement('a');
  a.href = URL.createObjectURL(blob);
  a.download = 'muse-hub-cuentas.json';
  a.click();
  URL.revokeObjectURL(a.href);
  showMessage('Cuentas exportadas (lista, sin cookies ni contraseñas).', false);
});
document.getElementById('tools-import-file')?.addEventListener('change', async (event) => {
  const file = (event.target as HTMLInputElement).files?.[0];
  if (!file) return;
  try {
    const parsed = JSON.parse(await file.text()) as { tabs?: { url: string; name?: string }[] } | { url: string; name?: string }[];
    const tabs = Array.isArray(parsed) ? parsed : (parsed.tabs ?? []);
    const opened = await invoke<number>('open_tabs_with_urls', {
      windowLabel: WINDOW_LABEL,
      urls: tabs.map((t) => t.url),
      names: tabs.map((t) => t.name ?? ''),
    });
    showMessage(`${opened} pestaña(s) importadas.`, false);
  } catch (error) {
    showMessage(`Importar falló: ${String(error)}`, true);
  }
  await refreshLayout(true);
  renderToolsTabs();
});
document.getElementById('schedule-add')?.addEventListener('click', () => {
  const text = ((document.getElementById('tools-message') as HTMLInputElement | null)?.value || broadcastTextEl.value).trim();
  const minutes = Number((document.getElementById('schedule-minutes') as HTMLInputElement).value || 0);
  if (!text || minutes < 1) { showMessage('Escribe el mensaje y los minutos.', true); return; }
  const items = loadJson<ScheduledItem[]>('musehub-scheduled', []);
  items.push({ id: Date.now(), text, at: Date.now() + minutes * 60000 });
  saveJson('musehub-scheduled', items);
  renderToolsLists();
  showMessage(`Programado en ${minutes} min (con la app abierta).`, false);
});
window.setInterval(() => {
  if (IS_PANEL) return; // solo la ventana de bots envía programados
  const items = loadJson<ScheduledItem[]>('musehub-scheduled', []);
  const due = items.find((i) => i.at <= Date.now());
  if (!due || sending) return;
  saveJson('musehub-scheduled', items.filter((i) => i.id !== due.id));
  broadcastTextEl.value = due.text;
  void sendBroadcast(null, undefined, 1);
}, 20000);
document.getElementById('saved-group-save')?.addEventListener('click', async () => {
  const nameEl = document.getElementById('saved-group-name') as HTMLInputElement;
  const name = nameEl.value.trim() || `Grupo ${new Date().toLocaleString()}`;
  await refreshLayout(true, true);
  const groups = loadJson<SavedGroup[]>('musehub-saved-groups', []);
  groups.unshift({
    name,
    preset: layout?.preset ?? 'libre',
    tabs: (layout?.tabs ?? []).map((t) => ({ url: t.url, name: t.name ?? '' })),
  });
  saveJson('musehub-saved-groups', groups.slice(0, 30));
  nameEl.value = '';
  renderToolsLists();
  showMessage(`Grupo "${name}" guardado.`, false);
});

/** Atajos: Cmd/Ctrl+B mensaje, K buscar, L lista, Esc salir. */
window.addEventListener('keydown', (event) => {
  if ((event.target as HTMLElement)?.classList?.contains('tab-url')) return;
  if (event.key === 'Escape') {
    if (!toolsDialog.hidden) { void closeTools(); return; }
    if (listMode) { void toggleList(false); return; }
    void restoreGrid();
    return;
  }
  if (!(event.metaKey || event.ctrlKey)) return;
  const key = event.key.toLowerCase();
  // v0.6.21: B/K expanden el toolkit pegado y enfocan
  // mensaje/búsqueda en esta misma ventana.
  if (key === 'b' || key === 'k') {
    event.preventDefault();
    // v0.15 mensaje/buscar viven en la topbar mínima: sin expandir.
    (key === 'b' ? broadcastTextEl : searchTabEl).focus();
  }
  if (key === 'l') { event.preventDefault(); void toggleList(); }
  if (key === 'f') { event.preventDefault(); searchTabEl.focus(); searchTabEl.select(); }
  // v0.10.0 atajos: Cmd/Ctrl+1..9 enfoca contenedor N visible.
  if (/^[1-9]$/.test(key)) {
    const tab = visibleTabs()[Number(key) - 1];
    if (tab) { event.preventDefault(); void tabAction('set_focus', { label: tab.label }, `Enfocado: ${displayName(tab)}`); }
  }
});

/** Grupos persistentes + paneles en ventana aparte (v0.6.15). */
async function openPanel(kind: 'tools' | 'groups' | 'list'): Promise<void> {
  try {
    await invoke('open_panel_window', { kind, sourceWindowLabel: WINDOW_LABEL });
    showMessage(
      kind === 'tools' ? 'Herramientas en ventana aparte.'
        : kind === 'groups' ? 'Grupos en ventana aparte.'
        : 'Lista en ventana aparte.',
      false,
    );
  } catch (error) {
    showMessage(String(error), true);
  }
}

/** v0.6.22: grupos/Todos en DROPDOWN (antes chips + botones ↗ que
 * llenaban la barra). Primer dropdown = grupo activo (Todos n /
 * Grupo n aquí); segundo = abrir la ventana separada de un grupo.
 * No se reconstruyen las opciones si no cambiaron, para no cerrar
 * el dropdown mientras Damian lo tiene abierto. */
let groupSelectSig = '';
function renderGroupChips(): void {
  const activeId = layout?.active_group_id ?? '';
  const tabs = layout?.tabs ?? [];
  const sel = document.getElementById('group-select') as HTMLSelectElement | null;
  const winSel = document.getElementById('group-window-select') as HTMLSelectElement | null;
  const sig = `${activeId}|${tabs.length}|${groups().map((g) => `${g.id}:${g.name}:${g.here}`).join(',')}`;
  if (sel && winSel && sig !== groupSelectSig) {
    groupSelectSig = sig;
    sel.replaceChildren(
      new Option(`Todos (${tabs.length})`, ''),
      ...groups().map((g) => new Option(`${g.name} (${g.here})`, g.id)),
    );
    sel.value = groups().some((g) => g.id === activeId) ? activeId : '';
    sel.title = 'Grupo activo: la cuadrícula muestra SOLO ese grupo (Todos = todos) y el envío va solo a ese grupo';
    winSel.replaceChildren(
      new Option('↗ Ventana de grupo…', ''),
      new Option('↗ Principal', '__main__'),
      ...groups().map((g) => new Option(`↗ ${g.name}`, g.id)),
    );
    winSel.value = '';
    winSel.title = 'Abrir la ventana separada de un grupo o la Principal (guardadas/dormidas se reabren con su sesión intacta)';
    winSel.disabled = false;
  }
  const active = activeGroup();
  broadcastAllEl.textContent = active ? `Enviar a ${active.name}` : 'Enviar a todas';
  broadcastTextEl.placeholder = active
    ? `Mensaje solo para ${active.name}…`
    : 'Mensaje para todas las Muse…';
  if (!IS_PANEL) {
    const h1 = document.querySelector('.brand h1');
    if (h1) {
      h1.textContent = active
        ? `Muse Hub · ${active.name}`
        : layout?.window_title
          ? `Muse Hub · ${layout.window_title}`
          : WINDOW_LABEL === 'main'
            ? 'Muse Hub'
            : `Muse Hub · ${WINDOW_LABEL.replace('grupo-', 'Grupo ').replace('solo-', 'Contenedor ')}`;
    }
    const subtitle = document.querySelector('.subtitle');
    if (subtitle) {
      subtitle.textContent = active
        ? `Toolbar de ${active.name}: ${tabs.filter(tabInActiveGroup).length} bot(s) aquí.`
        : 'Cada pestaña, sus propias cookies.';
    }
  }
}

document.getElementById('group-select')?.addEventListener('change', (event) => {
  void setActiveGroup((event.target as HTMLSelectElement).value);
});
document.getElementById('group-window-select')?.addEventListener('change', (event) => {
  const select = event.target as HTMLSelectElement;
  const groupId = select.value;
  select.value = '';
  if (!groupId) return;
  const g = groupById(groupId);
  const open = groupId === '__main__'
    ? invoke<string>('open_saved_window', { label: 'main' })
    : invoke<string>('open_bot_group', { groupId });
  void open
    .then((label) => {
      showMessage(`Ventana de ${groupId === '__main__' ? 'Principal' : (g?.name ?? groupId)} abierta (${label}); perfiles intactos.`, false);
    })
    .catch((e: unknown) => showMessage(String(e), true))
    .finally(() => void refreshLayout(true));
});

async function setActiveGroup(groupId: string): Promise<void> {
  try {
    await invoke('set_active_group', { windowLabel: WINDOW_LABEL, groupId });
    listGroupFilter = null;
    scrollY = 0;
    await refreshLayout(true);
    const active = activeGroup();
    showMessage(
      active
        ? `Cuadrícula solo de ${active.name}: ${visibleTabs().length} contenedor(es). ↗ Ventana de grupo sigue disponible.`
        : 'Cuadrícula con todos los bots.',
      false,
    );
    if (listMode) renderListPanel();
    if (IS_PANEL && PANEL_KIND === 'groups') renderGroupsPanel();
  } catch (error) {
    showMessage(String(error), true);
  }
}

const groupsDialog = document.getElementById('groups-dialog') as HTMLElement;
function renderGroupsPanel(): void {
  const list = document.getElementById('bot-group-list');
  const assign = document.getElementById('group-assign-list');
  if (!list || !assign) return;
  const activeId = layout?.active_group_id ?? '';
  const hexColor=(v:string)=>/^#[0-9a-f]{6}$/i.test(v)?v.toLowerCase():'#a259ff';
  list.replaceChildren(...groups().map((g, groupIndex) => {
    const row = document.createElement('div');
    row.className = `bot-group-row${activeId === g.id ? ' active' : ''}`;
    row.style.borderColor = g.color;
    // v0.6.22: renombrar/recolorear cualquier grupo (también los de
    // fábrica); se guarda en state.json y queda al reabrir.
    const name = document.createElement('input');
    name.type = 'text';
    name.className = 'group-name-input';
    name.value = g.name;
    name.maxLength = 40;
    name.setAttribute('aria-label', `Nombre del grupo ${g.name}`);
    const colorWrap=document.createElement('span'); colorWrap.className='group-color-picker';
    const color=document.createElement('input'); color.type='color'; color.value=hexColor(g.color);
    color.title=`Color personalizado del grupo ${g.name}`; color.setAttribute('aria-label',`Color personalizado del grupo ${g.name}`);
    const colorHex=document.createElement('input'); colorHex.type='text'; colorHex.value=hexColor(g.color).toUpperCase(); colorHex.maxLength=7; colorHex.spellcheck=false;
    colorHex.setAttribute('aria-label',`Hexadecimal del grupo ${g.name}`);
    color.addEventListener('input',()=>{colorHex.value=color.value.toUpperCase();row.style.borderColor=color.value;});
    colorHex.addEventListener('input',()=>{if(/^#[0-9a-f]{6}$/i.test(colorHex.value)){color.value=colorHex.value.toLowerCase();row.style.borderColor=colorHex.value;}});
    colorWrap.append(color,colorHex, makeColorPresets(g.color, (picked) => { color.value = picked.toLowerCase(); colorHex.value = picked.toUpperCase(); row.style.borderColor = picked; }));
    const save = document.createElement('button');
    save.type = 'button';
    save.textContent = 'Guardar';
    save.title = 'Guardar nombre/color de este grupo (persiste al reabrir)';
    const doSave = () => {
      void invoke<string>('update_bot_group', { groupId: g.id, name: name.value, color: color.value })
        .then(async (savedName) => {
          showMessage(`Grupo guardado como "${savedName}". Queda así al reabrir.`, false);
          await refreshLayout(true);
          renderGroupsPanel();
        })
        .catch((e: unknown) => showMessage(String(e), true));
    };
    save.addEventListener('click', doSave);
    name.addEventListener('keydown', (event) => { if (event.key === 'Enter') doSave(); });
    const up = document.createElement('button');
    up.type = 'button';
    up.textContent = '↑';
    up.disabled = groupIndex === 0;
    up.title = 'Subir este grupo en el dropdown';
    up.setAttribute('aria-label', `Subir el grupo ${g.name}`);
    up.addEventListener('click', () => {
      void invoke('move_bot_group', { groupId: g.id, direction: -1 })
        .then(async () => { await refreshLayout(true); renderGroupsPanel(); })
        .catch((e: unknown) => showMessage(String(e), true));
    });
    const down = document.createElement('button');
    down.type = 'button';
    down.textContent = '↓';
    down.disabled = groupIndex === groups().length - 1;
    down.title = 'Bajar este grupo en el dropdown';
    down.setAttribute('aria-label', `Bajar el grupo ${g.name}`);
    down.addEventListener('click', () => {
      void invoke('move_bot_group', { groupId: g.id, direction: 1 })
        .then(async () => { await refreshLayout(true); renderGroupsPanel(); })
        .catch((e: unknown) => showMessage(String(e), true));
    });
    const del = document.createElement('button');
    del.type = 'button';
    del.className = 'danger';
    del.textContent = 'Borrar';
    del.title = 'Borrar este grupo para siempre (sus bots quedan sin grupo, sesión intacta)';
    del.addEventListener('click', () => {
      if (del.dataset.armed !== '1') { del.dataset.armed='1'; del.textContent='¿Seguro? Borrar'; showMessage(`¿Borrar el grupo "${g.name}"? Sus bots quedan sin grupo, sesión intacta. Clic otra vez.`, true); return; }
      void invoke<number>('delete_bot_group', { groupId: g.id })
        .then(async (unassigned) => {
          showMessage(`Grupo "${g.name}" borrado; ${unassigned} bot(s) sin grupo.`, false);
          await refreshLayout(true);
          renderGroupsPanel();
        })
        .catch((e: unknown) => showMessage(String(e), true));
    });
    const meta = document.createElement('span');
    meta.textContent = `${g.here} aquí · ${g.total} total${g.window_label ? ' · ventana abierta' : ''}${activeId === g.id ? ' · toolbar activa' : ''}`;
    const activate = document.createElement('button');
    activate.type = 'button';
    activate.textContent = activeId === g.id ? 'Quitar toolbar' : 'Activar toolbar';
    activate.addEventListener('click', () => void setActiveGroup(activeId === g.id ? '' : g.id));
    const openWin = document.createElement('button');
    openWin.type = 'button';
    openWin.textContent = g.window_label ? 'Ir a su ventana' : 'Abrir ventana';
    openWin.title = 'Mueve los bots del grupo a su ventana con su sesión intacta';
    openWin.addEventListener('click', () => {
      void invoke<string>('open_bot_group', { groupId: g.id })
        .then(async (label) => {
          showMessage(`Ventana de ${g.name} abierta (${label}); perfiles/sesiones intactos.`, false);
        })
        .catch((e: unknown) => showMessage(String(e), true))
        .finally(() => void refreshLayout(true));
    });
    const send = document.createElement('button');
    send.type = 'button';
    send.className = 'primary';
    send.textContent = `Enviar a ${g.name}`;
    send.addEventListener('click', () => {
      const text = (document.getElementById('groups-message') as HTMLInputElement | null)?.value ?? '';
      const labels = (layout?.tabs ?? []).filter((t) => t.group_id === g.id).map((t) => t.label);
      if (!text.trim()) { showMessage('Escribe el mensaje del grupo primero.', true); return; }
      if (!labels.length) { showMessage(`${g.name} no tiene bots en esta ventana; abre su ventana o asigna bots.`, true); return; }
      void sendBroadcast(labels, text);
    });
    row.append(name, colorWrap, save, up, down, meta, activate, openWin, send, del);
    return row;
  }));
  assign.replaceChildren(...(layout?.tabs ?? []).map((tab) => {
    const row = document.createElement('div');
    row.className = 'tool-tab-row';
    const identity = document.createElement('span');
    identity.className = 'tool-identity';
    identity.append(avatarEl(tab, 'bot-avatar bot-avatar-small'));
    const text = document.createElement('span');
    text.textContent = `${posOf(tab)}. ${displayName(tab)}${accountOf(tab) ? ` (${accountOf(tab)})` : ''}`;
    text.title = text.textContent;
    identity.appendChild(text);
    const select = document.createElement('select');
    select.setAttribute('aria-label', `Grupo del bot ${tab.slot}: ${displayName(tab)}`);
    select.appendChild(new Option('Sin grupo', ''));
    for (const g of groups()) select.appendChild(new Option(g.name, g.id));
    select.value = tab.group_id ?? '';
    select.addEventListener('change', () => {
      void invoke<number>('assign_tab_group', {
        windowLabel: WINDOW_LABEL, labels: [tab.label], groupId: select.value,
      })
        .then(async () => {
          showMessage(
            select.value
              ? `Bot ${tab.slot} asignado a ${groupById(select.value)?.name ?? select.value}; sesión intacta.`
              : `Bot ${tab.slot} sin grupo.`,
            false,
          );
          await refreshLayout(true);
          renderGroupsPanel();
        })
        .catch((e: unknown) => showMessage(String(e), true));
    });
    row.append(identity, select);
    return row;
  }));
}

document.getElementById('open-groups')?.addEventListener('click', () => void openPanel('groups'));
document.getElementById('groups-close')?.addEventListener('click', () => {
  if (IS_PANEL) void getCurrentWindow().close();
  else groupsDialog.hidden = true;
});
{
  const picker=document.getElementById('new-group-color') as HTMLInputElement|null;
  const hex=document.getElementById('new-group-color-hex') as HTMLInputElement|null;
  const presetHost=document.getElementById('new-group-presets');
  if(presetHost&&picker&&hex) presetHost.replaceChildren(makeColorPresets(picker.value,(picked)=>{picker.value=picked.toLowerCase();hex.value=picked.toUpperCase();}));
  picker?.addEventListener('input',()=>{if(hex)hex.value=picker.value.toUpperCase();});
  hex?.addEventListener('input',()=>{if(picker&&/^#[0-9a-f]{6}$/i.test(hex.value))picker.value=hex.value.toLowerCase();});
}
document.getElementById('new-group-create')?.addEventListener('click', () => {
  const nameEl = document.getElementById('new-group-name') as HTMLInputElement;
  const colorEl = document.getElementById('new-group-color') as HTMLInputElement;
  void invoke<string>('create_bot_group', { name: nameEl.value, color: colorEl.value })
    .then(async (id) => {
      nameEl.value = '';
      await refreshLayout(true);
      renderGroupsPanel();
      showMessage(`Grupo creado (${id}). Asigna bots abajo.`, false);
    })
    .catch((e: unknown) => showMessage(String(e), true));
});

/** Arranque de panel en ventana aparte: solo su panel, sin cuadrícula. */
if (IS_PANEL) {
  document.title = PANEL_KIND === 'tools'
    ? 'Muse Hub — Herramientas'
    : PANEL_KIND === 'groups'
      ? 'Muse Hub — Grupos'
      : PANEL_KIND === 'tabs' ? 'Muse Hub — Tabs del contenedor'
      : 'Muse Hub — Lista de bots';
  void (async () => {
    await refreshLayout(true, true);
    if (PANEL_KIND === 'tools') await openTools();
    else if (PANEL_KIND === 'groups') {
      groupsDialog.hidden = false;
      renderGroupsPanel();
    } else if (PANEL_KIND === 'tabs') {
      renderTabsPanel();
    } else {
      await toggleList(true);
    }
  })();
  window.setInterval(() => { if (!document.hidden) void refreshLayout(); }, 15000);
}


/** Toolkit pegado expandible/colapsable (v0.6.21): vive arriba de
 * cada ventana de contenedores, SIN ventana flotante (el flotador
 * de v0.6.20 se trababa con ventanas blancas). Expandido = barra
 * de 2 filas en desktop (116px; en ventana angosta refluye
 * a 3 filas con scroll-snap, 2 visibles); colapsado = franja (40px)
 * con marca, contador, aviso y botón ▼ Expandir. El estado se
 * guarda por ventana en Rust (state.json) y Rust reposiciona los
 * webviews nativos debajo de la franja: nunca tapan el toolkit. */
const TOOLKIT_EXPANDED_H = 48; // v0.18 arriba solo título; toolbar izquierda; = lib.rs
const TOOLKIT_COLLAPSED_H = 48; // v0.17 topbar mínima una fila sin margen; = lib.rs
let toolkitCollapsed = false;
let toolkitSyncing = false;
function applyToolkit(collapsed: boolean): void {
  toolkitCollapsed = collapsed;
  // Espejo local solo para el primer pintado sin parpadeo; la
  // fuente de verdad es el estado por ventana en Rust.
  try {
    localStorage.setItem(`musehub-toolkit-collapsed-${WINDOW_LABEL}`, collapsed ? '1' : '0');
  } catch { /* ok */ }
  document.body.classList.toggle('toolkit-collapsed', collapsed);
  document.documentElement.style.setProperty(
    '--control-bar-height',
    `${collapsed ? TOOLKIT_COLLAPSED_H : TOOLKIT_EXPANDED_H}px`,
  );
  const btn = document.getElementById('toggle-toolkit');
  if (btn) {
    btn.textContent = collapsed ? '▼ Más' : '▲ Menos';
    btn.setAttribute('aria-expanded', String(!collapsed));
    btn.title = collapsed
      ? 'Más herramientas: URL, abrir, tamaño, zoom, grupos (Cmd/Ctrl+B o K también expande)'
      : 'Volver a la topbar mínima de una fila';
  }
  // La cuadrícula cambió de alto: redibujar headers ya y el
  // recorte de la sidebar sigue el nuevo alto de topbar.
  requestAnimationFrame(() => { positionHeaders(); syncDrawerOverlay(); });
}
async function setToolkitCollapsed(collapsed: boolean): Promise<void> {
  applyToolkit(collapsed);
  if (IS_PANEL) return;
  toolkitSyncing = true;
  try {
    await invoke('set_toolkit_collapsed', { windowLabel: WINDOW_LABEL, collapsed });
  } catch (error) {
    showMessage(String(error), true);
  } finally {
    toolkitSyncing = false;
  }
  showMessage(
    collapsed
      ? 'Topbar mínima: mensaje, buscar, grupo y cuentas. ▼ Más para el toolkit.'
      : 'Toolkit completo expandido.',
    false,
  );
}
document.getElementById('toggle-toolkit')?.addEventListener('click', () => {
  void setToolkitCollapsed(!toolkitCollapsed);
});
// v0.9.2 responsive de verdad: la toolbar envuelve botones según
// el ancho; su alto REAL medido va a Rust para que webviews y
// cuadrícula bajen exacto, sin cortes ni solapes a ninguna medida.
if (!IS_PANEL) {
  const bar = document.querySelector<HTMLElement>('.control-bar');
  let lastBarH = 0; let barTimer: number | undefined;
  const reportBar = () => {
    if (!bar) return;
    const h = Math.min(48, Math.ceil(bar.getBoundingClientRect().height)); // v0.18 tope exacto: toolbar arriba nunca enorme
    if (Math.abs(h - lastBarH) < 2) return;
    lastBarH = h;
    document.documentElement.style.setProperty('--control-bar-height', `${h}px`);
    window.clearTimeout(barTimer);
    barTimer = window.setTimeout(() => {
      void invoke('set_control_bar_height', { windowLabel: WINDOW_LABEL, height: h })
        .then(() => refreshLayout(true)).catch(() => undefined);
    }, 120);
  };
  if (bar && 'ResizeObserver' in window) new ResizeObserver(reportBar).observe(bar);
  window.addEventListener('resize', reportBar);
  requestAnimationFrame(reportBar);
}
/** v0.7.4 scroll-snap de la toolbar angosta (iPad/Sidecar ≤1100px):
 * la barra refluye a 3 filas y se ven 2 completas; la rueda/trackpad
 * avanza de fila en fila (paso exacto 52px = 46 de fila + 6 de gap),
 * nunca deja una fila a medias. En desktop (2 filas, sin scroll
 * interno) y colapsado no hace nada. El CSS scroll-snap cubre el
 * gesto táctil/momentum; esto cubre la rueda. */
const TOOL_ROW_PITCH = 52;
let toolWheelAcc = 0;
let toolWheelCooldownUntil = 0;
document.querySelector<HTMLElement>('.control-bar')?.addEventListener('wheel', (event) => {
  const bar = event.currentTarget as HTMLElement;
  if (IS_PANEL || toolkitCollapsed || window.innerWidth > 1100) return;
  if (bar.scrollHeight <= bar.clientHeight + 1) return;
  event.preventDefault();
  const now = performance.now();
  if (now < toolWheelCooldownUntil) return;
  const unit = event.deltaMode === 1 ? 33 : event.deltaMode === 2 ? bar.clientHeight : 1;
  toolWheelAcc += event.deltaY * unit;
  if (Math.abs(toolWheelAcc) < 24) return;
  const dir = toolWheelAcc > 0 ? 1 : -1;
  toolWheelAcc = 0;
  toolWheelCooldownUntil = now + 280;
  const maxTop = bar.scrollHeight - bar.clientHeight;
  const target = Math.min(maxTop, Math.max(0,
    Math.round(bar.scrollTop / TOOL_ROW_PITCH) * TOOL_ROW_PITCH + dir * TOOL_ROW_PITCH));
  bar.scrollTo({ top: target, behavior: 'auto' });
}, { passive: false });
// Primer pintado con el último estado conocido de esta ventana;
// refreshLayout lo corrige con el estado persistido en Rust.
if (!IS_PANEL) {
  try {
    if (localStorage.getItem(`musehub-toolkit-collapsed-${WINDOW_LABEL}`) === '1') {
      applyToolkit(true);
    }
  } catch { /* expandido por defecto */ }
}

document.getElementById('default-url-save')?.addEventListener('click', () => {
  const input = document.getElementById('default-url') as HTMLInputElement;
  void invoke<string>('set_default_url', { url: input.value })
    .then(async (url) => {
      input.value = url;
      urlInput.value = url;
      delete urlInput.dataset.touched;
      await refreshLayout(true);
      showMessage(`Link por defecto guardado: ${url}`, false);
    })
    .catch((e: unknown) => showMessage(String(e), true));
});

/** Sidebar + Settings estilo BotArk (patrones MIT, reimplementado
 * para Muse Hub, sin copiar código): cuentas/rooms limpios con
 * estado idle/trabajando/aprobación/suspendido y Settings por
 * secciones. Paneles overlay HTML: al abrir se manda su rect a
 * set_html_overlay y Rust recorta (avoid_overlay) los webviews que
 * lo intersectan — el panel nunca queda tapado ni tapa el chat.
 * Un panel a la vez; al cerrar se manda null y cada webview vuelve
 * a su rect exacto. Geometría de la cuadrícula intacta. */
type DrawerKind = 'sidebar' | 'settings' | null;
let drawerOpen: DrawerKind = null;
function drawerEl(kind: Exclude<DrawerKind, null>): HTMLElement | null {
  return document.getElementById(kind === 'sidebar' ? 'hub-sidebar' : 'hub-settings');
}
function effectiveSidebarW(): number {
  // v0.17: <900px rail forzado (CSS igual), nunca sidebar que
  // recorte contenedores en ventana chica/iPad vertical.
  return window.innerWidth < 900 || sidebarMode === 'rail' ? SIDEBAR_RAIL_W : SIDEBAR_OPEN_W;
}
function syncDrawerOverlay(): void {
  if (IS_PANEL) return;
  // Sidebar = columna de layout (set_sidebar_width), no overlay.
  void invoke('set_sidebar_width', {
    windowLabel: WINDOW_LABEL, width: effectiveSidebarW(),
  }).catch(() => undefined);
  const el = settingsOpen ? drawerEl('settings') : null;
  if (!el || el.hidden) return; // sin settings no se toca el tooltip
  const r = el.getBoundingClientRect();
  void invoke('set_html_overlay', {
    windowLabel: WINDOW_LABEL,
    rect: [r.left, r.top, r.width, r.height],
  }).catch(() => undefined);
}
// v0.15 sidebar IZQUIERDA real: visible por defecto con cuentas
// y estado, colapsable a rail de 60px (avatar + punto de estado),
// persistida. Settings es temporal a la derecha: al cerrarlo la
// sidebar vuelve como estaba. Un overlay a la vez para el recorte
// de webviews (avoid_overlay), como antes.
let sidebarMode: 'open' | 'rail' = (() => {
  try { return localStorage.getItem('musehub-sidebar-mode') === 'rail' ? 'rail' : 'open'; }
  catch { return 'open'; }
})();
let settingsOpen = false;
let leftToolbarMoved = false;
/** v0.18 toolbar completa barra izquierda, no arriba (Damian):
 * Más, 1, Abrir 1, Libre, 3, 2, Zoom, Grupo, Pestañas… se mueven
 * a la sidebar; arriba solo queda el título Muse Hub. Mismos ids
 * y handlers, solo cambia el padre en el DOM. */
function moveToolbarLeft(): void {
  if (leftToolbarMoved || IS_PANEL) return;
  const host = document.getElementById('left-toolbar');
  const header = document.querySelector('.control-bar');
  if (!host || !header) return;
  const brand = header.querySelector('.brand');
  if (brand) header.appendChild(brand); // título solo arriba
  header.querySelectorAll('.tool-row').forEach((row) => host.appendChild(row));
  leftToolbarMoved = true;
}
function syncDrawer(): void {
  moveToolbarLeft();
  if (IS_PANEL) return;
  drawerOpen = settingsOpen ? 'settings' : 'sidebar';
  const sb = drawerEl('sidebar'); if (sb) sb.hidden = false; // v0.17 siempre pegada
  const st = drawerEl('settings'); if (st) st.hidden = !settingsOpen;
  document.body.classList.toggle('sidebar-rail', effectiveSidebarW() === SIDEBAR_RAIL_W);
  document.body.classList.toggle('sidebar-open', effectiveSidebarW() === SIDEBAR_OPEN_W);
  document.documentElement.style.setProperty('--sidebar-width', `${effectiveSidebarW()}px`);
  document.getElementById('quick-sidebar')?.setAttribute('aria-expanded', String(sidebarMode === 'open'));
  document.getElementById('quick-settings')?.setAttribute('aria-expanded', String(settingsOpen));
  const closeBtn = document.getElementById('sidebar-close');
  if (closeBtn) {
    closeBtn.textContent = sidebarMode === 'rail' ? '›' : '‹';
    closeBtn.title = sidebarMode === 'rail' ? 'Expandir cuentas' : 'Colapsar cuentas a rail';
    closeBtn.setAttribute('aria-label', closeBtn.title);
  }
  renderSidebar();
  renderApprovalQueue();
  if (drawerOpen === 'settings') renderSettings();
  requestAnimationFrame(syncDrawerOverlay);
}
function setSidebarMode(mode: 'open' | 'rail'): void {
  sidebarMode = mode;
  try { localStorage.setItem('musehub-sidebar-mode', mode); } catch { /* ok */ }
  settingsOpen = false;
  syncDrawer();
}
function setDrawer(kind: DrawerKind): void {
  // Compatibilidad: 'settings' abre ajustes, 'sidebar' muestra
  // cuentas expandidas, null solo cierra ajustes (la sidebar
  // real no desaparece; se colapsa a rail).
  if (IS_PANEL) return;
  if (kind === 'settings') { settingsOpen = true; syncDrawer(); }
  else if (kind === 'sidebar') setSidebarMode('open');
  else { settingsOpen = false; syncDrawer(); }
}
function sidebarStatus(tab: TabInfo): { key: string; text: string } {
  const st = statusOf(tab);
  if (st.key === 'free') return { key: 'idle', text: t('Idle', 'Idle') };
  if (st.key === 'busy') return { key: 'working', text: t('Trabajando', 'Working') };
  if (st.key === 'approval') return { key: 'approval', text: t('Aprobación', 'Approval') };
  if (st.key === 'suspended') return { key: 'suspended', text: t('Suspendido', 'Suspended') };
  if (st.key === 'expired') return { key: 'expired', text: t('Revisar sesión', 'Check session') };
  return { key: 'unknown', text: t('Sin revisar', 'Unchecked') };
}
/* v0.19 COLA DE APROBACIONES (Damian): bots esperando aprobación
 * en sidebar, Abrir, Aceptar todas y auto-loop. Seguridad dura:
 * solo approval_safe de Rust (tarjeta permiso Muse, botón once,
 * sin pago/login/password/2FA/compra/borrado, nunca always).
 * Incierto queda manual. Loop apagado por defecto, cooldown,
 * un intento por tarjeta (label+detail), se detiene al apagar. */
let approvalAutoLoop = false;
let approvalLoopTimer: number | undefined;
const approvalAttempted = new Set<string>();
let approvalAccepting = false;
interface ApprovalItem { st: TabStatus; tab?: TabInfo; name: string; count: number; safeCount: number }
function approvalQueue(): ApprovalItem[] {
  // v0.20: TODAS las ventanas/cuentas desde statusByLabel (Rust
  // escanea was_open), no solo layout.tabs de esta ventana.
  const seen = new Set<string>();
  return [...statusByLabel.values()]
    .filter((st) => st.approval && !st.suspended && !seen.has(st.label) && (seen.add(st.label), true))
    .sort((a, b) => (a.window_label ?? '').localeCompare(b.window_label ?? '') || a.slot - b.slot)
    .map((st) => {
      const tab = (layout?.tabs ?? []).find((x) => x.label === st.label);
      return {
        st, tab,
        name: tab ? displayName(tab) : (st.name || st.account || st.email || st.label),
        count: Math.max(1, st.approval_count ?? 1),
        safeCount: st.approval_safe_count ?? (st.approval_safe ? 1 : 0),
      };
    });
}
function approvalTotal(): number {
  return approvalQueue().reduce((n, x) => n + x.count, 0);
}
function approvalKindLabel(st: TabStatus): string {
  const kinds = (st.approval_kind ?? '').split(',').filter(Boolean);
  const map: Record<string, string> = {
    'use-browser': t('Needs review · Use browser', 'Needs review · Use browser'),
    review: t('A task needs review · Review', 'A task needs review · Review'),
    permission: t('Permiso', 'Permission'),
    always: t('Always (manual)', 'Always (manual)'),
  };
  return kinds.map((k) => map[k] ?? k).join(' + ') || t('Aprobación', 'Approval');
}
async function acceptApprovals(onlySafe = true): Promise<void> {
  if (approvalAccepting) return;
  const queue = approvalQueue().filter(({ st }) =>
    (!onlySafe || (st.approval_safe_count ?? 0) > 0 || st.approval_safe)
    && !approvalAttempted.has(`${st.label}|${st.approval_detail ?? ''}|${st.approval_count ?? 1}`));
  if (!queue.length) {
    showMessage(t('Sin aprobaciones seguras en cola. Las inciertas se aprueban a mano en su contenedor.', 'No safe approvals queued. Uncertain ones are approved manually in their container.'), false);
    return;
  }
  approvalAccepting = true;
  let clicked = 0; const skipped: string[] = [];
  try {
    for (const { st, name } of queue) {
      approvalAttempted.add(`${st.label}|${st.approval_detail ?? ''}|${st.approval_count ?? 1}`);
      try {
        const r = await invoke<string>('approve_tab', { windowLabel: st.window_label || WINDOW_LABEL, label: st.label });
        const m = /^clicked:(\d+)/.exec(r);
        if (m) clicked += Number(m[1]);
        else if (r.startsWith('clicked')) clicked += 1;
        else skipped.push(`${name}: ${r}`);
      } catch (e) { skipped.push(`${name}: ${String(e)}`); }
      await new Promise((res) => window.setTimeout(res, 900)); // cooldown entre contenedores
    }
  } finally { approvalAccepting = false; }
  showMessage(t(
    `Aprobaciones: ${clicked} aceptada(s) segura(s)${skipped.length ? ` · ${skipped.length} manual(es): ${skipped.join(' | ')}` : ''}.`,
    `Approvals: ${clicked} safe accepted${skipped.length ? ` · ${skipped.length} manual: ${skipped.join(' | ')}` : ''}.`), skipped.length > 0);
  await refreshStatus(false).catch(() => undefined);
  renderSidebar();
}
function setApprovalAutoLoop(on: boolean): void {
  approvalAutoLoop = on;
  window.clearInterval(approvalLoopTimer);
  approvalLoopTimer = undefined;
  const toggle = document.getElementById('approval-auto-loop') as HTMLInputElement | null;
  if (toggle) toggle.checked = on;
  if (!on) { showMessage(t('Auto-aprobación apagada.', 'Auto-approval off.'), false); return; }
  showMessage(t('Auto-aprobación ON: busca en todas las ventanas tarjetas Needs review/permiso seguras y acepta una vez cada una. Pago/password/2FA/borrado nunca.', 'Auto-approval ON: finds safe permission cards, accepts each once. Payment/login/2FA/delete never.'), false);
  const tick = async (): Promise<void> => {
    if (!approvalAutoLoop || document.hidden || bootVisible) return;
    await refreshStatus(false).catch(() => undefined);
    if (approvalAutoLoop) await acceptApprovals(true);
    renderSidebar();
  };
  void tick();
  approvalLoopTimer = window.setInterval(() => { void tick(); }, 20000);
}
function renderApprovalQueue(): void {
  const host = document.getElementById('approval-queue');
  const list = document.getElementById('approval-list');
  const count = document.getElementById('approval-count');
  if (!host || !list) return;
  const queue = approvalQueue();
  host.hidden = queue.length === 0; // v0.27 solo banner si hay algo
  host.classList.toggle('banner-only', !host.classList.contains('expanded'));
  if (count) count.textContent = String(queue.reduce((n, x) => n + x.count, 0));
  const acceptAll = document.getElementById('approval-accept-all') as HTMLButtonElement | null;
  if (acceptAll) acceptAll.disabled = !queue.some(({ safeCount }) => safeCount > 0);
  if (!queue.length) {
    const empty = document.createElement('p');
    empty.className = 'approval-empty';
    empty.textContent = t('Sin bots esperando aprobación.', 'No bots waiting for approval.');
    list.replaceChildren(empty);
    return;
  }
  list.replaceChildren(...queue.map(({ st, tab, name, count: n, safeCount }) => {
    const row = document.createElement('div');
    row.className = `approval-row${safeCount > 0 ? ' safe' : ' manual'}`;
    const main = document.createElement('span'); main.className = 'account-main';
    const nameEl = document.createElement('span'); nameEl.className = 'account-name';
    nameEl.textContent = `${name}${n > 1 ? ` ×${n}` : ''}`;
    nameEl.title = st.approval_detail || nameEl.textContent;
    const meta = document.createElement('span'); meta.className = 'account-meta';
    const win = st.window_label && st.window_label !== WINDOW_LABEL
      ? ` · ${t('ventana', 'window')} ${st.window_title || st.window_label}` : '';
    meta.textContent = `${approvalKindLabel(st)}${win} · ${safeCount > 0
      ? t(`${safeCount} segura(s): se puede aceptar aquí`, `${safeCount} safe: can accept here`)
      : t(`Manual en su chat (${st.approval_detail || 'incierto'})`, `Manual in its chat (${st.approval_detail || 'uncertain'})`)}`;
    main.append(nameEl, meta);
    const open = document.createElement('button'); open.type = 'button';
    open.textContent = t('Abrir', 'Open');
    open.addEventListener('click', () => {
      void invoke<string>('focus_approval_container', { windowLabel: st.window_label || WINDOW_LABEL, label: st.label })
        .then((r) => showMessage(r === 'focused' ? t(`Enfocado: ${name}`, `Focused: ${name}`) : `${name}: ${r}`, r !== 'focused'))
        .catch((e) => showMessage(String(e), true));
    });
    if (tab) row.append(avatarEl(tab), main, open);
    else row.append(main, open);
    if (safeCount > 0) {
      const accept = document.createElement('button'); accept.type = 'button';
      accept.className = 'primary'; accept.textContent = t('Aceptar', 'Accept');
      accept.addEventListener('click', () => {
        approvalAttempted.delete(`${st.label}|${st.approval_detail ?? ''}|${st.approval_count ?? 1}`);
        void (async () => {
          const r = await invoke<string>('approve_tab', { windowLabel: st.window_label || WINDOW_LABEL, label: st.label }).catch((e) => String(e));
          showMessage(`${name}: ${r}`, !r.startsWith('clicked'));
          await refreshStatus(false).catch(() => undefined); renderSidebar();
        })();
      });
      row.appendChild(accept);
    }
    return row;
  }));
}
function renderSidebar(): void {
  const roomsEl = document.getElementById('sidebar-rooms');
  const accountsEl = document.getElementById('sidebar-accounts');
  const summaryEl = document.getElementById('sidebar-summary');
  if (!roomsEl || !accountsEl) return;
  // v0.18 lista de chats: sin duplicados por contenedor/cuenta,
  // orden estable; click enfoca el chat correcto (set_focus label).
  const seenTabs = new Set<string>();
  const tabs = [...(layout?.tabs ?? [])]
    .sort((a, b) => posOf(a) - posOf(b) || a.slot - b.slot)
    .filter((tab) => {
      const key = tab.label || accountOf(tab);
      if (!key || seenTabs.has(key)) return false;
      seenTabs.add(key); return true;
    });
  const counts = { idle: 0, working: 0, approval: 0, suspended: 0 };
  for (const tab of tabs) {
    const k = sidebarStatus(tab).key;
    if (k in counts && k !== 'approval') counts[k as keyof typeof counts] += 1;
  }
  counts.approval = approvalTotal(); // v0.20 coincide con la cola global
  if (summaryEl) {
    summaryEl.textContent = t(
      `${tabs.length} cuentas · ${tabs.length - counts.suspended}/${tabs.length} cargadas${counts.suspended ? ` · ${counts.suspended} en cola` : ''} · ${counts.working} trabajando · ${counts.approval} aprobación · ${counts.idle} idle`,
      `${tabs.length} accounts · ${tabs.length - counts.suspended}/${tabs.length} loaded${counts.suspended ? ` · ${counts.suspended} queued` : ''} · ${counts.working} working · ${counts.approval} approval · ${counts.idle} idle`);
  }
  const activeId = layout?.active_group_id ?? '';
  const roomBtn = (id: string, name: string, count: number, color: string): HTMLButtonElement => {
    const b = document.createElement('button');
    b.type = 'button';
    b.className = `sidebar-room${activeId === id ? ' active' : ''}`;
    const dot = document.createElement('span'); dot.className = 'room-dot'; dot.style.background = color;
    const label = document.createElement('span'); label.className = 'room-name'; label.textContent = name;
    const n = document.createElement('span'); n.className = 'room-count'; n.textContent = String(count);
    b.append(dot, label, n);
    b.title = t(`Room ${name}: la cuadrícula y el broadcast van solo a este room`, `Room ${name}: grid and broadcast go to this room only`);
    b.addEventListener('click', () => void setActiveGroup(id).then(renderSidebar));
    return b;
  };
  roomsEl.replaceChildren(
    roomBtn('', t('Todas las cuentas', 'All accounts'), tabs.length, '#A259FF'),
    ...groups().map((g) => roomBtn(g.id, g.name, g.here, g.color || '#A259FF')),
  );
  if (!tabs.length) {
    const empty = document.createElement('p');
    empty.className = 'sidebar-empty';
    empty.textContent = t('Sin cuentas todavía: abre pestañas desde la barra.', 'No accounts yet: open tabs from the toolbar.');
    accountsEl.replaceChildren(empty);
    renderApprovalQueue();
    return;
  }
  const shownTabs = checkSessionOnly ? tabs.filter((tab) => sidebarStatus(tab).key === 'expired') : tabs;
  accountsEl.replaceChildren(...shownTabs.map((tab) => {
    const status = sidebarStatus(tab);
    const b = document.createElement('button');
    b.type = 'button';
    b.className = `sidebar-account${layout?.focused_label === tab.label ? ' focused' : ''}`;
    const main = document.createElement('span'); main.className = 'account-main';
    const name = document.createElement('span'); name.className = 'account-name';
    name.textContent = `${posOf(tab)}. ${displayName(tab)}`;
    name.title = name.textContent;
    const meta = document.createElement('span'); meta.className = 'account-meta';
    meta.textContent = [accountOf(tab), groupById(tab.group_id)?.name ?? ''].filter(Boolean).join(' · ')
      || t('cuenta sin detectar', 'account not detected');
    main.append(name, meta);
    const pill = document.createElement('span');
    pill.className = `status-pill ${status.key}`;
    pill.textContent = status.text;
    pill.title = status.text;
    b.append(avatarEl(tab), main, pill);
    // Un toque lleva al contenedor (ahí se aprueba a mano si espera
    // aprobación). Sin allow-all: nunca se aprueba solo, y menos
    // pagos o logins.
    b.title = status.key === 'approval'
      ? t(`Esperando aprobación: un toque abre ${displayName(tab)} para aprobar ahí`, `Waiting for approval: one tap opens ${displayName(tab)} to approve there`)
      : t(`Enfocar ${displayName(tab)}`, `Focus ${displayName(tab)}`);
    b.setAttribute('aria-label', `${name.textContent} — ${status.text}`);
    b.setAttribute('aria-selected', String(layout?.focused_label === tab.label));
    b.dataset.chatLabel = tab.label;
    b.draggable = true; // v0.27 arrastrar bot arriba/abajo en panel
    b.addEventListener('dragstart', (event) => {
      dragTabLabel = tab.label;
      event.dataTransfer?.setData('text/plain', tab.label);
      if (event.dataTransfer) event.dataTransfer.effectAllowed = 'move';
    });
    b.addEventListener('dragend', () => { dragTabLabel = ''; });
    makeDropTarget(b, tab);
    b.addEventListener('click', () => {
      // v0.15: enfocar sin esconder la sidebar (estado visible).
      void tabAction('set_focus', { label: tab.label }, t(`Enfocado: ${displayName(tab)}`, `Focused: ${displayName(tab)}`));
    });
    return b;
  }));
}
// (renderApprovalQueue se llama desde syncDrawer/refresh)
function hubTheme(): 'light' | 'dark' {
  // v0.15 claro sand por defecto (morado de acento). Migración
  // una vez: el oscuro guardado por el default anterior no era
  // elección; después manda lo que elija en Ajustes.
  try {
    if (!localStorage.getItem('musehub-theme-v015')) {
      localStorage.setItem('musehub-theme-v015', '1');
      localStorage.setItem('musehub-theme', 'light');
      return 'light';
    }
    return localStorage.getItem('musehub-theme') === 'dark' ? 'dark' : 'light';
  } catch { return 'light'; }
}
function applyHubTheme(theme: 'light' | 'dark'): void {
  document.body.classList.toggle('hub-light', theme === 'light');
  try { localStorage.setItem('musehub-theme', theme); } catch { /* ok */ }
  document.getElementById('theme-light')?.classList.toggle('active', theme === 'light');
  document.getElementById('theme-dark')?.classList.toggle('active', theme === 'dark');
}
function renderSettings(): void {
  const tabs = layout?.tabs ?? [];
  const accounts = document.getElementById('settings-accounts-summary');
  if (accounts) {
    accounts.textContent = t(
      `${tabs.length} cuenta(s) en esta ventana · ${groups().length} room(s).`,
      `${tabs.length} account(s) in this window · ${groups().length} room(s).`);
  }
  const broadcast = document.getElementById('settings-broadcast-state');
  if (broadcast) {
    const indicator = document.getElementById('broadcast-progress-indicator');
    broadcast.textContent = indicator && !indicator.hidden && indicator.textContent
      ? indicator.textContent
      : t(`Sin envío en curso. Pausa entre contenedores: ${dripDelaySecs()} s.`,
          `No send in progress. Pause between containers: ${dripDelaySecs()} s.`);
  }
  applyHubTheme(hubTheme());
  void getVersion().then((v) => {
    const el = document.getElementById('settings-version');
    if (el) el.textContent = `v${v}`;
  }).catch(() => undefined);
}
document.getElementById('quick-sidebar')?.addEventListener('click', () =>
  setSidebarMode(sidebarMode === 'open' && !settingsOpen ? 'rail' : 'open'));
document.getElementById('quick-settings')?.addEventListener('click', () =>
  setDrawer(settingsOpen ? null : 'settings'));
document.getElementById('sidebar-close')?.addEventListener('click', () =>
  setSidebarMode(sidebarMode === 'rail' ? 'open' : 'rail'));
document.getElementById('settings-close')?.addEventListener('click', () => setDrawer(null));
document.getElementById('sidebar-refresh')?.addEventListener('click', () =>
  void refreshStatus(false).then(() => { renderSidebar(); renderApprovalQueue(); }));
document.getElementById('approval-accept-all')?.addEventListener('click', () => void acceptApprovals(true));
document.getElementById('approval-auto-loop')?.addEventListener('change', (event) =>
  setApprovalAutoLoop((event.target as HTMLInputElement).checked));
document.getElementById('approval-refresh')?.addEventListener('click', () =>
  void refreshStatus(false).then(() => { renderSidebar(); renderApprovalQueue(); }));
// Cola viva sin saturar: estado cada 45 s con ventana visible y
// sin splash; el loop ON usa su propio ciclo de 20 s.
if (!IS_PANEL) {
  window.setTimeout(() => { if (!document.hidden && !bootVisible) void refreshStatus(false).then(() => { renderSidebar(); renderApprovalQueue(); }); }, 25000);
  window.setInterval(() => {
    if (!document.hidden && !bootVisible && !approvalAutoLoop) {
      void refreshStatus(false).then(() => { renderSidebar(); renderApprovalQueue(); });
    }
  }, 45000);
}
document.getElementById('approval-title')?.addEventListener('click', () => {
  const host = document.getElementById('approval-queue');
  host?.classList.toggle('expanded'); renderApprovalQueue();
});
document.getElementById('check-session-filter')?.addEventListener('click', (event) => {
  checkSessionOnly = !checkSessionOnly;
  (event.currentTarget as HTMLButtonElement).classList.toggle('active', checkSessionOnly);
  if (checkSessionOnly) void refreshStatus(false).then(renderSidebar).catch(() => renderSidebar());
  else renderSidebar();
});
document.getElementById('sidebar-open-settings')?.addEventListener('click', () => setDrawer('settings'));
document.getElementById('sidebar-open-tools')?.addEventListener('click', () => { setDrawer(null); void openPanel('tools'); });
document.getElementById('settings-open-sidebar')?.addEventListener('click', () => setDrawer('sidebar'));
document.getElementById('settings-open-list')?.addEventListener('click', () => { setDrawer(null); void openPanel('list'); });
document.getElementById('settings-open-groups')?.addEventListener('click', () => { setDrawer(null); void openPanel('groups'); });
document.getElementById('theme-light')?.addEventListener('click', () => applyHubTheme('light'));
document.getElementById('theme-dark')?.addEventListener('click', () => applyHubTheme('dark'));
// v0.18 QR status-only primero: ping local de estado, sin cuentas,
// sin sesiones, sin QR falso. No hay servidor LAN/token en esta base,
// así que el resultado honesto es "pairing no disponible".
document.getElementById('settings-mobile-ping')?.addEventListener('click', () => {
  const el = document.getElementById('settings-mobile-status');
  const t0 = performance.now();
  requestAnimationFrame(() => {
    const ms = Math.max(1, Math.round(performance.now() - t0));
    if (el) el.textContent = t(
      `Ping local OK (${ms} ms). Pairing: no disponible en esta base (sin servidor LAN ni token). Status-only: no se exponen cuentas ni sesiones, no hay QR escaneable.`,
      `Local ping OK (${ms} ms). Pairing: not available in this build (no LAN server or token). Status-only: no accounts or sessions exposed, no scannable QR.`);
  });
});
document.getElementById('settings-language')?.addEventListener('click', () => { toggleLanguage(); renderSettings(); });
document.getElementById('settings-broadcast-focus')?.addEventListener('click', () => {
  setDrawer(null);
  broadcastTextEl.focus(); // el mensaje vive en la topbar mínima
});
document.getElementById('settings-broadcast-pause')?.addEventListener('click', () => {
  document.getElementById('broadcast-pause')?.click();
  renderSettings();
});
document.getElementById('settings-broadcast-cancel')?.addEventListener('click', () => {
  document.getElementById('broadcast-cancel')?.click();
  renderSettings();
});
document.querySelectorAll<HTMLElement>('[data-settings-go]').forEach((b) => {
  b.addEventListener('click', () => {
    document.getElementById(b.dataset.settingsGo ?? '')?.scrollIntoView({ block: 'start' });
  });
});
window.addEventListener('resize', syncDrawer); // v0.17 rail forzado <900 al redimensionar
window.addEventListener('keydown', (event) => {
  if (event.key === 'Escape' && settingsOpen) {
    // Solo Settings: la sidebar real no roba Esc a restaurar grid.
    event.stopPropagation();
    setDrawer(null);
  }
}, true);
applyHubTheme(hubTheme());
syncDrawer(); // v0.15 sidebar visible por defecto (o rail guardado)

initTooltips();
applyLanguage(false);
document.getElementById('language-toggle')?.addEventListener('click', toggleLanguage);
