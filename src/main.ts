import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';

/**
 * Barra de control + encabezados por pestaña.
 *
 * Rust calcula la cuadrícula y manda el rectángulo de cada celda ya
 * desplazado. Este frontend solo dibuja el encabezado en ese hueco: el
 * webview nativo empieza debajo y no lo tapa. Los grupos ocultan
 * webviews; no los cierran.
 */

interface GroupInfo {
  id: string;
  name: string;
}

interface TabInfo {
  slot: number;
  label: string;
  zoom: number;
  name: string | null;
  group_id: string | null;
  group_name: string | null;
  in_view: boolean;
  x: number;
  y: number;
  w: number;
  h: number;
}

interface LayoutInfo {
  tabs: TabInfo[];
  focused_label: string | null;
  preset: string;
  scale: number;
  scroll_y: number;
  max_scroll: number;
  row_height: number;
  content_height: number;
  control_bar_height: number;
  header_height: number;
  gap: number;
  gutter: number;
  max_tabs: number;
  groups: GroupInfo[];
  active_group: string | null;
}

const urlInput = document.getElementById('url') as HTMLInputElement;
const countEl = document.getElementById('count') as HTMLElement;
const messageEl = document.getElementById('message') as HTMLElement;
const headersEl = document.getElementById('headers') as HTMLElement;
const emptyEl = document.getElementById('empty') as HTMLElement;
const presetEl = document.getElementById('preset') as HTMLSelectElement;
const scrollbarEl = document.getElementById('scrollbar') as HTMLElement;
const thumbEl = document.getElementById('scroll-thumb') as HTMLElement;
const groupViewEl = document.getElementById('group-view') as HTMLSelectElement;
const scaleLabelEl = document.getElementById('scale-label') as HTMLElement;
const scrollLabelEl = document.getElementById('scroll-label') as HTMLElement;
const controlBarEl = document.querySelector('.control-bar') as HTMLElement;
const gridAreaEl = document.querySelector('.grid-area') as HTMLElement;
const openCountEl = document.getElementById('open-count') as HTMLInputElement;

let scrollY = 0;
let maxScroll = 0;
let scrollQueued = false;
let layout: LayoutInfo | null = null;
let headerSignature = '';

function showMessage(text: string, isError: boolean): void {
  messageEl.textContent = text;
  messageEl.classList.toggle('error', isError);
}

function applyScroll(next: number): void {
  scrollY = Math.min(Math.max(0, next), maxScroll);
  positionHeaders();
  syncChrome();
  if (!scrollQueued) {
    scrollQueued = true;
    requestAnimationFrame(() => {
      scrollQueued = false;
      void invoke('set_scroll', { scrollY })
        .then(() => refreshLayout())
        .catch((error: unknown) => showMessage(String(error), true));
    });
  }
}

function headerButton(text: string, title: string, onClick: () => void): HTMLButtonElement {
  const button = document.createElement('button');
  button.type = 'button';
  button.className = 'tab-btn';
  button.textContent = text;
  button.title = title;
  button.addEventListener('click', (event) => {
    event.stopPropagation();
    onClick();
  });
  return button;
}

async function tabAction(
  command: string,
  args: Record<string, unknown>,
  okMessage: string,
): Promise<void> {
  try {
    await invoke(command, args);
    showMessage(okMessage, false);
  } catch (error) {
    showMessage(String(error), true);
  }
  await refreshLayout();
}

function tabTitle(tab: TabInfo): string {
  const name = tab.name?.trim() || `Pestaña ${tab.slot}`;
  return tab.group_name ? `${tab.group_name} · ${name}` : name;
}

function syncChrome(): void {
  const open = layout?.tabs.length ?? 0;
  const inView = layout?.tabs.filter((tab) => tab.in_view).length ?? 0;
  countEl.textContent = inView === open ? String(open) : `${inView}/${open}`;
  emptyEl.style.display = open === 0 ? 'block' : 'none';
  scaleLabelEl.textContent = `${Math.round((layout?.scale ?? 1) * 100)}%`;
  const rows = layout && layout.row_height > 0
    ? Math.max(1, Math.round(layout.content_height / layout.row_height))
    : 1;
  const row = layout && layout.row_height > 0 ? Math.min(rows, Math.floor(scrollY / layout.row_height) + 1) : 1;
  scrollLabelEl.textContent = `${row}/${rows}`;
  if (document.activeElement !== presetEl && layout?.preset) presetEl.value = layout.preset;
  if (document.activeElement !== groupViewEl) fillGroupSelect();
  maxScroll = layout?.max_scroll ?? 0;
  scrollbarEl.style.display = maxScroll > 0 ? 'block' : 'none';
  if (maxScroll > 0) {
    const height = headersEl.clientHeight || 1;
    const content = Math.max(height, layout?.content_height ?? height);
    const thumbH = Math.max(36, (height / content) * height);
    thumbEl.style.height = `${thumbH}px`;
    thumbEl.style.top = `${(scrollY / maxScroll) * (height - thumbH)}px`;
  }
}

function fillGroupSelect(): void {
  const groups = layout?.groups ?? [];
  const options = [['', 'Todas'], ['__ungrouped__', 'Sin grupo'], ...groups.map((group) => [group.id, group.name])];
  const key = options.map((option) => option.join(':')).join('|');
  if (groupViewEl.dataset.options !== key) {
    groupViewEl.replaceChildren();
    for (const [id, name] of options) {
      const option = document.createElement('option');
      option.value = id;
      option.textContent = name;
      groupViewEl.appendChild(option);
    }
    groupViewEl.dataset.options = key;
  }
  groupViewEl.value = layout?.active_group ?? '';
}

function positionHeaders(): void {
  const gap = layout?.gap ?? 8;
  const headerHeight = layout?.header_height ?? 44;
  const height = headersEl.clientHeight;
  // tab.y ya viene desplazado desde Rust, en el mismo origen que el
  // webview (y = 0 justo debajo de la barra). No se le resta otro
  // scroll: eso subía los encabezados sobre la barra.
  for (const tab of layout?.tabs ?? []) {
    const y = tab.y;
    const frame = headersEl.querySelector<HTMLElement>(`.tab-frame[data-slot="${tab.slot}"]`);
    const header = headersEl.querySelector<HTMLElement>(`.tab-header[data-slot="${tab.slot}"]`);
    if (!frame || !header) continue;
    const visible = tab.in_view && y + tab.h > 0 && y < height && tab.w > 0;
    frame.style.display = visible ? 'block' : 'none';
    header.style.display = visible ? 'flex' : 'none';
    if (!visible) continue;
    frame.style.left = `${tab.x + 1}px`;
    frame.style.top = `${y + 1}px`;
    frame.style.width = `${Math.max(0, tab.w - 2)}px`;
    frame.style.height = `${Math.max(0, tab.h - 2)}px`;
    header.style.left = `${tab.x + gap / 2}px`;
    header.style.top = `${y + gap / 2}px`;
    header.style.width = `${Math.max(0, tab.w - gap)}px`;
    header.style.height = `${headerHeight - gap / 2}px`;
  }
}

function buildHeaders(tabs: TabInfo[]): void {
  headersEl.replaceChildren();
  const focused = layout?.focused_label;
  for (const tab of tabs) {
    if (!tab.in_view) continue;
    const isFocused = tab.label === focused;
    const frame = document.createElement('div');
    frame.className = isFocused ? 'tab-frame focused' : 'tab-frame';
    frame.dataset.slot = String(tab.slot);
    headersEl.appendChild(frame);

    const header = document.createElement('div');
    header.className = 'tab-header';
    header.dataset.slot = String(tab.slot);

    const title = document.createElement('span');
    title.className = 'tab-title';
    title.textContent = tabTitle(tab);
    title.title = 'Doble clic para renombrar';
    title.addEventListener('dblclick', () => beginRename(tab, title));
    header.appendChild(title);

    header.appendChild(headerButton('−', 'Alejar el contenido de la pestaña', () =>
      void tabAction('set_tab_zoom', { label: tab.label, zoom: tab.zoom - 0.1 }, `Zoom ${tab.slot}: ${Math.round(Math.max(0.5, tab.zoom - 0.1) * 100)}%.`)));
    const zoomEl = document.createElement('span');
    zoomEl.className = 'tab-zoom';
    zoomEl.textContent = `${Math.round(tab.zoom * 100)}%`;
    header.appendChild(zoomEl);
    header.appendChild(headerButton('+', 'Acercar el contenido de la pestaña', () =>
      void tabAction('set_tab_zoom', { label: tab.label, zoom: tab.zoom + 0.1 }, `Zoom ${tab.slot}: ${Math.round(Math.min(2, tab.zoom + 0.1) * 100)}%.`)));
    header.appendChild(headerButton('↻', `Refrescar pestaña ${tab.slot}`, () =>
      void tabAction('refresh_tab', { label: tab.label }, `Pestaña ${tab.slot} refrescada.`)));
    header.appendChild(headerButton('✕', 'Cerrar (la sesión se guarda)', () =>
      void tabAction('close_tab', { label: tab.label }, `Pestaña ${tab.slot} cerrada; su sesión queda guardada.`)));
    header.appendChild(headerButton('✎', `Renombrar pestaña ${tab.slot}`, () => beginRename(tab, title)));

    const menu = document.createElement('details');
    menu.className = 'tab-menu';
    const summary = document.createElement('summary');
    summary.textContent = '⋯';
    summary.title = 'Más acciones';
    menu.appendChild(summary);
    const panel = document.createElement('div');
    panel.appendChild(headerButton(isFocused ? 'Restaurar' : 'Enfocar', 'Hacer grande esta pestaña', () =>
      void tabAction('set_focus', { label: tab.label }, isFocused ? 'Cuadrícula restaurada.' : `Pestaña ${tab.slot} enfocada.`)));
    panel.appendChild(headerButton('Limpiar', 'Borra cookies solo de este slot', () =>
      void tabAction('clear_tab_data', { label: tab.label }, `Datos de la pestaña ${tab.slot} borrados.`)));
    panel.appendChild(headerButton('Renombrar', 'Cambiar el nombre visible', () => beginRename(tab, title)));
    const groupPick = document.createElement('select');
    groupPick.ariaLabel = 'Grupo de esta pestaña';
    const none = document.createElement('option');
    none.value = '';
    none.textContent = 'Sin grupo';
    groupPick.appendChild(none);
    for (const group of layout?.groups ?? []) {
      const option = document.createElement('option');
      option.value = group.id;
      option.textContent = group.name;
      groupPick.appendChild(option);
    }
    groupPick.value = tab.group_id ?? '';
    groupPick.addEventListener('change', () => {
      void tabAction(
        'assign_group',
        { slot: tab.slot, groupId: groupPick.value || null },
        groupPick.value ? `Pestaña ${tab.slot} movida de grupo.` : `Pestaña ${tab.slot} sin grupo.`,
      );
    });
    panel.appendChild(groupPick);
    menu.appendChild(panel);
    header.appendChild(menu);
    headersEl.appendChild(header);
  }
}

function beginRename(tab: TabInfo, title: HTMLElement): void {
  if (title.querySelector('input')) return;
  const input = document.createElement('input');
  input.type = 'text';
  input.value = tab.name ?? '';
  input.placeholder = `Pestaña ${tab.slot}`;
  input.style.width = '100%';
  input.style.padding = '2px 6px';
  title.replaceChildren(input);
  input.focus();
  input.select();
  const finish = (save: boolean) => {
    const name = input.value.trim();
    title.textContent = tabTitle(tab);
    if (!save) return;
    void tabAction('rename_tab', { slot: tab.slot, name: name || null }, name ? `Pestaña ${tab.slot}: ${name}.` : `Nombre de la pestaña ${tab.slot} quitado.`);
  };
  input.addEventListener('keydown', (event) => {
    if (event.key === 'Enter') finish(true);
    if (event.key === 'Escape') finish(false);
  });
  input.addEventListener('blur', () => finish(true));
}

function renderHeaders(): void {
  const tabs = layout?.tabs ?? [];
  syncChrome();
  const signature = JSON.stringify(tabs.map((tab) => [tab.slot, tab.label, tab.name, tab.zoom, tab.group_id, tab.in_view, tab.w, tab.h]));
  const editing = headersEl.querySelector('input, details[open]');
  if (signature !== headerSignature && !editing) {
    headerSignature = signature;
    buildHeaders(tabs);
  }
  positionHeaders();
}

let chromeSyncing = false;

/** Mide la barra real (las dos filas) y se la pasa a Rust. La cuadrícula
 * HTML y los WKWebView usan esa misma altura, así que no pueden
 * desfasarse. */
async function syncChromeHeight(): Promise<void> {
  if (chromeSyncing) return;
  const measured = Math.ceil(controlBarEl.getBoundingClientRect().height);
  if (!Number.isFinite(measured) || measured < 96) return;
  document.documentElement.style.setProperty('--control-bar-height', `${measured}px`);
  gridAreaEl.style.top = `${measured}px`;
  if (layout && Math.abs(layout.control_bar_height - measured) < 1) return;
  chromeSyncing = true;
  try {
    const applied = await invoke<number>('set_control_bar_height', { height: measured });
    document.documentElement.style.setProperty('--control-bar-height', `${applied}px`);
    gridAreaEl.style.top = `${applied}px`;
    if (!layout || Math.abs(layout.control_bar_height - applied) >= 1) {
      await refreshLayout();
    }
  } catch {
    // La barra sigue usable con el piso de 152px.
  } finally {
    chromeSyncing = false;
  }
}

async function refreshLayout(): Promise<void> {
  try {
    layout = await invoke<LayoutInfo>('get_layout');
    if (!scrollbarEl.matches(':active')) scrollY = layout.scroll_y;
    const bar = layout.control_bar_height;
    if (Number.isFinite(bar) && bar >= 96) {
      document.documentElement.style.setProperty('--control-bar-height', `${bar}px`);
      gridAreaEl.style.top = `${bar}px`;
    }
  } catch {
    // La barra sigue usable aunque falle la consulta.
  }
  renderHeaders();
  void syncChromeHeight();
}

async function open(count: number): Promise<void> {
  try {
    const opened = await invoke<number>('open_tabs', { url: urlInput.value, count });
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
  button.addEventListener('click', () => void open(Number(button.dataset.open)));
});

function openTyped(): void {
  const raw = Number(openCountEl.value);
  const want = Number.isFinite(raw) ? Math.floor(raw) : 0;
  if (want < 1) {
    showMessage('Escribe un número de pestañas, por ejemplo 12.', true);
    return;
  }
  const max = layout?.max_tabs ?? 50;
  const openNow = layout?.tabs.length ?? 0;
  const room = Math.max(0, max - openNow);
  if (room === 0) {
    showMessage(`Ya llegaste al límite de ${max} pestañas.`, true);
    return;
  }
  void open(Math.min(want, room, max));
}

document.getElementById('open-custom')?.addEventListener('click', () => openTyped());
openCountEl.addEventListener('keydown', (event) => {
  if (event.key === 'Enter') {
    event.preventDefault();
    openTyped();
  }
});

document.getElementById('close-all')?.addEventListener('click', () => {
  void invoke<number>('close_all')
    .then(() => showMessage('Todas cerradas. Las sesiones quedan guardadas para cuando reabras.', false))
    .catch((error: unknown) => showMessage(String(error), true))
    .finally(() => void refreshLayout());
});

urlInput.addEventListener('keydown', (event) => {
  if (event.key === 'Enter') void open(1);
});

presetEl.addEventListener('change', () => {
  scrollY = 0;
  void invoke('set_preset', { preset: presetEl.value })
    .then(() => showMessage(`Tamaño de celda: ${presetEl.selectedOptions[0]?.textContent ?? presetEl.value}.`, false))
    .catch((error: unknown) => showMessage(String(error), true))
    .finally(() => void refreshLayout());
});

document.getElementById('scale-down')?.addEventListener('click', () => {
  void invoke('set_scale', { scale: (layout?.scale ?? 1) - 0.1 })
    .then(() => showMessage('Celdas más chicas.', false))
    .catch((error: unknown) => showMessage(String(error), true))
    .finally(() => void refreshLayout());
});
document.getElementById('scale-up')?.addEventListener('click', () => {
  void invoke('set_scale', { scale: (layout?.scale ?? 1) + 0.1 })
    .then(() => showMessage('Celdas más grandes.', false))
    .catch((error: unknown) => showMessage(String(error), true))
    .finally(() => void refreshLayout());
});

document.getElementById('scroll-up')?.addEventListener('click', () => {
  applyScroll(scrollY - (layout?.row_height || 240));
});
document.getElementById('scroll-down')?.addEventListener('click', () => {
  applyScroll(scrollY + (layout?.row_height || 240));
});

groupViewEl.addEventListener('change', () => {
  const value = groupViewEl.value;
  void invoke('set_active_group', { groupId: value === '' ? null : value })
    .then(() => showMessage(value === '' ? 'Mostrando todas las pestañas.' : 'Grupo en pantalla. Las demás siguen abiertas, solo ocultas.', false))
    .catch((error: unknown) => showMessage(String(error), true))
    .finally(() => void refreshLayout());
});

document.getElementById('group-add')?.addEventListener('click', () => {
  const name = window.prompt('Nombre del grupo nuevo', 'Grupo');
  if (!name?.trim()) return;
  void invoke('create_group', { name: name.trim() })
    .then(() => showMessage(`Grupo «${name.trim()}» creado. Asígnalo desde ⋯ en cada pestaña.`, false))
    .catch((error: unknown) => showMessage(String(error), true))
    .finally(() => void refreshLayout());
});

function split(count: number): void {
  void invoke('split_groups', { count })
    .then(() => showMessage(`Pestañas abiertas repartidas en ${count} grupos. Ninguna se cerró.`, false))
    .catch((error: unknown) => showMessage(String(error), true))
    .finally(() => void refreshLayout());
}
document.getElementById('group-split-2')?.addEventListener('click', () => split(2));
document.getElementById('group-split-3')?.addEventListener('click', () => split(3));

document.getElementById('group-rename')?.addEventListener('click', () => {
  const id = layout?.active_group;
  if (!id || id === '__ungrouped__') {
    showMessage('Elige un grupo en el selector para renombrarlo.', true);
    return;
  }
  const current = layout?.groups.find((group) => group.id === id)?.name ?? '';
  const name = window.prompt('Nuevo nombre del grupo', current);
  if (!name?.trim()) return;
  void invoke('rename_group', { id, name: name.trim() })
    .then(() => showMessage(`Grupo renombrado a «${name.trim()}».`, false))
    .catch((error: unknown) => showMessage(String(error), true))
    .finally(() => void refreshLayout());
});

document.getElementById('group-delete')?.addEventListener('click', () => {
  const id = layout?.active_group;
  if (!id || id === '__ungrouped__') {
    showMessage('Elige un grupo en el selector para quitarlo. Las pestañas no se cierran.', true);
    return;
  }
  void invoke('delete_group', { id })
    .then(() => showMessage('Grupo quitado. Las pestañas siguen abiertas, sin ese grupo.', false))
    .catch((error: unknown) => showMessage(String(error), true))
    .finally(() => void refreshLayout());
});

window.addEventListener('wheel', (event) => {
  if (maxScroll <= 0) return;
  const target = event.target as HTMLElement | null;
  if (target?.closest('input, textarea, select, button, details')) return;
  applyScroll(scrollY + event.deltaY);
}, { passive: true });

window.addEventListener('keydown', (event) => {
  const target = event.target as HTMLElement | null;
  if (target?.closest('input, textarea, select')) return;
  const row = layout?.row_height || 240;
  if (event.key === 'ArrowDown') applyScroll(scrollY + row);
  else if (event.key === 'ArrowUp') applyScroll(scrollY - row);
  else if (event.key === 'PageDown') applyScroll(scrollY + (headersEl.clientHeight || row));
  else if (event.key === 'PageUp') applyScroll(scrollY - (headersEl.clientHeight || row));
  else if (event.key === 'Home') applyScroll(0);
  else if (event.key === 'End') applyScroll(maxScroll);
  else return;
  event.preventDefault();
});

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

let layoutRefreshQueued = false;
function queueLayoutRefresh(): void {
  if (layoutRefreshQueued) return;
  layoutRefreshQueued = true;
  requestAnimationFrame(() => {
    layoutRefreshQueued = false;
    void refreshLayout();
  });
}

void listen<number>('hub-scroll', (event) => {
  const next = event.payload;
  if (typeof next === 'number' && Number.isFinite(next)) {
    scrollY = Math.max(0, next);
  }
  queueLayoutRefresh();
});

window.addEventListener('resize', () => {
  void syncChromeHeight();
  queueLayoutRefresh();
});
void refreshLayout();
window.setInterval(() => void refreshLayout(), 1500);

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
