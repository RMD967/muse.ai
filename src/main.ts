import { invoke } from '@tauri-apps/api/core';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { listen } from '@tauri-apps/api/event';

const WINDOW_LABEL = getCurrentWindow().label;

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

const HEADER_HEIGHT = 36;
const CELL_SCROLL_W = 14; // franja scroll individual, coincide con lib.rs // debe coincidir con HEADER_HEIGHT en lib.rs
const GAP = 6; // debe coincidir con GAP en lib.rs

interface TabInfo {
  slot: number;
  label: string;
  zoom: number;
  url: string;
}

interface LayoutInfo {
  tabs: TabInfo[];
  focused_label: string | null;
  preset: string;
  scroll_y: number;
  control_bar_height: number;
  header_height: number;
  gap: number;
  max_tabs: number;
  window_label: string;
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
function applyScroll(next: number): void {
  // Suavidad (v0.6.4): la rueda dispara decenas de eventos por segundo;
  // se junta todo en un solo render + un solo invoke por frame.
  scrollY = Math.min(Math.max(0, next), maxScroll);
  if (!scrollQueued) {
    scrollQueued = true;
    requestAnimationFrame(() => {
      scrollQueued = false;
      renderHeaders();
      void invoke('set_scroll', { windowLabel: WINDOW_LABEL, scrollY }).catch(() => undefined);
    });
  }
}

let layout: LayoutInfo | null = null;

function showMessage(text: string, isError: boolean): void {
  messageEl.textContent = text;
  messageEl.classList.toggle('error', isError);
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
function cellRects(n: number, focused: number, width: number, height: number, preset: string): CellRect[] {
  if (n === 0) return [];
  if (focused >= 0 && focused < n && n > 1) {
    const bigW = width * 0.72;
    const smallH = height / (n - 1);
    let smallI = 0;
    return Array.from({ length: n }, (_, i) =>
      i === focused
        ? { x: 0, y: 0, w: bigW, h: height }
        : { x: bigW, y: smallI++ * smallH, w: width - bigW, h: smallH },
    );
  }
  const [cols, rows] = gridDims(n);
  const cellW = width / cols;
  const cellH =
    preset === '16:9' ? (cellW * 9) / 16
    : preset === '9:16' ? (cellW * 16) / 9
    : preset === '1:1' ? cellW
    : height / rows;
  return Array.from({ length: n }, (_, i) => ({
    x: (i % cols) * cellW,
    y: Math.floor(i / cols) * cellH,
    w: cellW,
    h: cellH,
  }));
}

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

/** Dibuja los encabezados alineados con las celdas que Rust posiciona. */
function renderHeaders(): void {
  const tabs = layout?.tabs ?? [];
  countEl.textContent = String(tabs.length);
  emptyEl.style.display = tabs.length === 0 ? 'block' : 'none';
  if (tabs.length === 0) {
    headersEl.replaceChildren();
    return;
  }
  // Suavidad (v0.6.4): construir todo fuera del DOM y pegarlo de una
  // vez; con 25-50 pestañas evita cientos de reflows por render.
  const frag = document.createDocumentFragment();

  const width = headersEl.clientWidth;
  const height = headersEl.clientHeight;
  const focusedIdx = tabs.findIndex((t) => t.label === layout?.focused_label);
  const rects = cellRects(tabs.length, focusedIdx, width, height, layout?.preset ?? 'libre');
  const contentH = rects.reduce((m, r) => Math.max(m, r.y + r.h), 0);
  maxScroll = focusedIdx >= 0 ? 0 : Math.max(0, contentH - height);
  if (scrollY > maxScroll) scrollY = maxScroll;
  const offset = focusedIdx >= 0 ? 0 : scrollY;
  // Barra de scroll propia: los webviews nativos tapan el área, así que
  // el scroll vive en esta franja derecha + botones + rueda en huecos.
  scrollbarEl.style.display = maxScroll > 0 ? 'block' : 'none';
  if (maxScroll > 0) {
    const thumbH = Math.max(40, (height / contentH) * height);
    thumbEl.style.height = `${thumbH}px`;
    thumbEl.style.top = `${(scrollY / maxScroll) * (height - thumbH)}px`;
  }

  tabs.forEach((tab, i) => {
    const base = rects[i];
    const rect = { ...base, y: base.y - offset };
    // Encabezado pegado a su celda dentro del scroll: fuera de vista
    // no se dibuja; al bajar aparece con su celda completa.
    if (rect.y + rect.h <= 0 || rect.y >= height) return;
    const isFocused = i === focusedIdx;
    // Borde morado de la celda completa (v0.4.0). Va en la capa de
    // control, debajo del webview nativo: el borde queda en el hueco
    // (GAP) alrededor del webview y por eso se ve completo.
    // Borde recortado al área visible (v0.6.5): antes el marco se
    // salía por arriba y tapaba la barra de control al hacer scroll.
    const frame = document.createElement('div');
    frame.className = isFocused ? 'tab-frame focused' : 'tab-frame';
    const fx = Math.max(rect.x + 1, 0);
    const fy = Math.max(rect.y + 1, 0);
    frame.style.left = `${fx}px`;
    frame.style.top = `${fy}px`;
    frame.style.width = `${Math.max(0, Math.min(rect.x + rect.w - 1, width) - fx)}px`;
    frame.style.height = `${Math.max(0, Math.min(rect.y + rect.h - 1, height) - fy)}px`;
    frag.appendChild(frame);

    // Encabezado/toolkit encima de cada pestaña (v0.6.5): pegado solo
    // si la celda está parcial arriba; si aún no entra por abajo no se
    // dibuja (antes el clamp lo pegaba abajo y quedaba tapado/encimado).
    if (rect.y >= height - HEADER_HEIGHT) return;
    const header = document.createElement('div');
    header.className = 'tab-header';
    header.style.left = `${Math.max(rect.x + GAP / 2, 0)}px`;
    header.style.top = `${rect.y < 0 ? 0 : rect.y + GAP / 2}px`;
    header.style.width = `${Math.min(rect.w - GAP, width - Math.max(rect.x + GAP / 2, 0))}px`;
    header.style.height = `${HEADER_HEIGHT - GAP / 2}px`;

    const title = document.createElement('span');
    title.className = 'tab-title';
    title.textContent = `Pestaña ${tab.slot}`;
    header.appendChild(title);

    header.appendChild(
      headerButton('↻', `Refrescar pestaña ${tab.slot}`, () =>
        void tabAction(
          'refresh_tab',
          { label: tab.label },
          `Pestaña ${tab.slot} refrescada.`,
        ),
      ),
    );
    header.appendChild(
      headerButton('−', 'Alejar (zoom -)', () =>
        void tabAction(
          'set_tab_zoom',
          { label: tab.label, zoom: tab.zoom - 0.1 },
          `Zoom pestaña ${tab.slot}: ${Math.round(Math.max(0.5, tab.zoom - 0.1) * 100)}%.`,
        ),
      ),
    );
    const zoomEl = document.createElement('span');
    zoomEl.className = 'tab-zoom';
    zoomEl.textContent = `${Math.round(tab.zoom * 100)}%`;
    header.appendChild(zoomEl);
    header.appendChild(
      headerButton('+', 'Acercar (zoom +)', () =>
        void tabAction(
          'set_tab_zoom',
          { label: tab.label, zoom: tab.zoom + 0.1 },
          `Zoom pestaña ${tab.slot}: ${Math.round(Math.min(2, tab.zoom + 0.1) * 100)}%.`,
        ),
      ),
    );
    header.appendChild(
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
    header.appendChild(
      headerButton('⌫', `Borrar cookies y datos de la pestaña ${tab.slot}`, () =>
        void tabAction(
          'clear_tab_data',
          { label: tab.label },
          `Datos de la pestaña ${tab.slot} borrados; empieza limpio.`,
        ),
      ),
    );
    header.appendChild(
      headerButton('✕', `Cerrar pestaña ${tab.slot} (la sesión se guarda)`, () =>
        void tabAction(
          'close_tab',
          { label: tab.label },
          `Pestaña ${tab.slot} cerrada; su sesión queda guardada.`,
        ),
      ),
    );

    // Barra de scroll individual de esta celda (v0.6.0): franja
    // derecha reservada en Rust; arrastrar desplaza solo esta página.
    const cellBar = document.createElement('div');
    cellBar.className = 'cell-scrollbar';
    cellBar.title = `Scroll de la pestaña ${tab.slot} (arrastra)`;
    const barTop = Math.max(rect.y + HEADER_HEIGHT, 0);
    const barBottom = Math.min(rect.y + rect.h - GAP / 2, height);
    cellBar.style.left = `${Math.min(rect.x + rect.w - GAP / 2 - CELL_SCROLL_W, width - CELL_SCROLL_W)}px`;
    cellBar.style.top = `${barTop}px`;
    cellBar.style.height = `${Math.max(0, barBottom - barTop)}px`;
    let lastY: number | null = null;
    let pendingDelta = 0;
    let deltaQueued = false;
    cellBar.addEventListener('pointerdown', (event) => {
      lastY = event.clientY;
      cellBar.setPointerCapture(event.pointerId);
    });
    cellBar.addEventListener('pointermove', (event) => {
      if (lastY === null) return;
      pendingDelta += event.clientY - lastY;
      lastY = event.clientY;
      // Suavidad (v0.6.4): un invoke por frame, no por evento.
      if (!deltaQueued) {
        deltaQueued = true;
        requestAnimationFrame(() => {
          deltaQueued = false;
          const delta = pendingDelta;
          pendingDelta = 0;
          if (delta !== 0) void invoke('scroll_tab', { label: tab.label, deltaY: delta }).catch(() => undefined);
        });
      }
    });
    cellBar.addEventListener('pointerup', () => { lastY = null; });
    frag.appendChild(cellBar);

    frag.appendChild(header);
  });
  headersEl.replaceChildren(frag);
}

let lastLayoutSig = '';
async function refreshLayout(force = false, forceUrlSync = false): Promise<void> {
  try {
    layout = await invoke<LayoutInfo>('get_layout', { windowLabel: WINDOW_LABEL, forceUrlSync });
  } catch {
    // La barra sigue usable aunque falle la consulta.
  }
  if (layout && presetEl.value !== layout.preset) presetEl.value = layout.preset;
  // Suavidad (v0.6.4): si nada cambió, no reconstruir los encabezados.
  // Antes se redibujaban todas las pestañas cada 1.5 s aunque estuviera
  // quieto: con muchas pestañas eso se sentía como trabones periódicos.
  const sig = layout
    ? `${layout.preset}|${layout.focused_label ?? ''}|${layout.tabs.map((t) => `${t.label}:${t.zoom}`).join(',')}`
    : '';
  if (force || sig !== lastLayoutSig) {
    lastLayoutSig = sig;
    renderHeaders();
  }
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

document.querySelectorAll<HTMLButtonElement>('[data-open]').forEach((button) => {
  button.addEventListener('click', () => {
    void open(Number(button.dataset.open));
  });
});

document.getElementById('close-all')?.addEventListener('click', () => {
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

urlInput.addEventListener('keydown', (event) => {
  if (event.key === 'Enter') {
    void open(1);
  }
});

presetEl.addEventListener('change', () => {
  scrollY = 0;
  void invoke('set_preset', { windowLabel: WINDOW_LABEL, preset: presetEl.value })
    .then(() => showMessage(`Tamaño de celda: ${presetEl.selectedOptions[0]?.textContent ?? presetEl.value}.`, false))
    .catch((error: unknown) => showMessage(String(error), true))
    .finally(() => void refreshLayout());
});
document.getElementById('scroll-up')?.addEventListener('click', () =>
  applyScroll(scrollY - gridAreaEl.clientHeight * 0.8),
);
document.getElementById('scroll-down')?.addEventListener('click', () =>
  applyScroll(scrollY + gridAreaEl.clientHeight * 0.8),
);
gridAreaEl.addEventListener('wheel', (event) => {
  if (maxScroll > 0) applyScroll(scrollY + event.deltaY);
}, { passive: true });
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
thumbEl.addEventListener('pointerup', () => { dragStartY = null; });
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

document.getElementById('open-group')?.addEventListener('click', async () => {
  await refreshLayout(true, true);
  groupListEl.replaceChildren();
  const tabs = layout?.tabs ?? [];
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
    text.textContent = `Pestaña ${tab.slot} — ${tab.url || ''}`;
    text.title = tab.url || '';
    row.append(check, text);
    groupListEl.appendChild(row);
  }
  groupNewCountEl.value = tabs.length === 0
    ? String(Number((document.getElementById('group-count') as HTMLInputElement)?.value || 4))
    : '0';
  await invoke('set_tabs_visible', { windowLabel: WINDOW_LABEL, visible: false }).catch(() => undefined);
  groupDialog.hidden = false;
});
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
if (WINDOW_LABEL !== 'main') {
  const h1 = document.querySelector('.brand h1');
  if (h1) h1.textContent = `Muse Hub · ${WINDOW_LABEL.replace('grupo-', 'Grupo ')}`;
}
let resizeQueued = false;
window.addEventListener('resize', () => {
  if (resizeQueued) return;
  resizeQueued = true;
  requestAnimationFrame(() => {
    resizeQueued = false;
    renderHeaders();
  });
});
void refreshLayout();
window.setInterval(() => void refreshLayout(), 4000);

/** Actualizador (v0.4.0): revisa GitHub Releases al arrancar. Si el
 * endpoint/llave todavía son placeholders, falla en silencio. */
async function checkForUpdates(): Promise<void> {
  try {
    const { check } = await import('@tauri-apps/plugin-updater');
    const update = await check();
    if (!update) return;
    const ok = window.confirm(
      `Hay una versión nueva de Muse Hub (${update.version}). ¿Actualizar ahora? La app se reinicia.`,
    );
    if (!ok) {
      showMessage(`Actualización ${update.version} disponible para cuando quieras.`, false);
      return;
    }
    showMessage('Descargando actualización…', false);
    await update.downloadAndInstall();
    const { relaunch } = await import('@tauri-apps/plugin-process');
    await relaunch();
  } catch {
    // Sin red, sin release o placeholder sin reemplazar: no molestar.
  }
}
void checkForUpdates();


/** Selector de links externos (v0.6.1): un popup/window.open en una
 * pestaña llega como evento "external-link"; se ocultan los webviews
 * nativos para que el diálogo se vea y Damian elige dónde abrirlo. */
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
  pendingLink = event.payload.url;
  linkUrlEl.textContent = pendingLink;
  await refreshLayout();
  linkTabSelect.replaceChildren();
  for (const tab of layout?.tabs ?? []) {
    const option = document.createElement('option');
    option.value = tab.label;
    option.textContent = `Pestaña ${tab.slot}`;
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
    invoke('navigate_tab', { label, url })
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
document.getElementById('link-cancel')?.addEventListener('click', () => {
  void closeLinkDialog();
});
