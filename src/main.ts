import { invoke } from '@tauri-apps/api/core';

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

const HEADER_HEIGHT = 36; // debe coincidir con HEADER_HEIGHT en lib.rs
const GAP = 6; // debe coincidir con GAP en lib.rs

interface TabInfo {
  slot: number;
  label: string;
  zoom: number;
}

interface LayoutInfo {
  tabs: TabInfo[];
  focused_label: string | null;
  control_bar_height: number;
  header_height: number;
  gap: number;
  max_tabs: number;
}

const urlInput = document.getElementById('url') as HTMLInputElement;
const countEl = document.getElementById('count') as HTMLElement;
const messageEl = document.getElementById('message') as HTMLElement;
const headersEl = document.getElementById('headers') as HTMLElement;
const emptyEl = document.getElementById('empty') as HTMLElement;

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
function cellRects(n: number, focused: number, width: number, height: number): CellRect[] {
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
  const cellH = height / rows;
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
    await invoke(command, args);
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
  headersEl.replaceChildren();
  if (tabs.length === 0) return;

  const width = headersEl.clientWidth;
  const height = headersEl.clientHeight;
  const focusedIdx = tabs.findIndex((t) => t.label === layout?.focused_label);
  const rects = cellRects(tabs.length, focusedIdx, width, height);

  tabs.forEach((tab, i) => {
    const rect = rects[i];
    const isFocused = i === focusedIdx;
    // Borde morado de la celda completa (v0.4.0). Va en la capa de
    // control, debajo del webview nativo: el borde queda en el hueco
    // (GAP) alrededor del webview y por eso se ve completo.
    const frame = document.createElement('div');
    frame.className = isFocused ? 'tab-frame focused' : 'tab-frame';
    frame.style.left = `${rect.x + 1}px`;
    frame.style.top = `${rect.y + 1}px`;
    frame.style.width = `${rect.w - 2}px`;
    frame.style.height = `${rect.h - 2}px`;
    headersEl.appendChild(frame);

    const header = document.createElement('div');
    header.className = 'tab-header';
    header.style.left = `${rect.x + GAP / 2}px`;
    header.style.top = `${rect.y + GAP / 2}px`;
    header.style.width = `${rect.w - GAP}px`;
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
        isFocused ? 'Restaurar' : 'Enfocar',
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
      headerButton('Limpiar', `Borrar cookies y datos de la pestaña ${tab.slot}`, () =>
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

    headersEl.appendChild(header);
  });
}

async function refreshLayout(): Promise<void> {
  try {
    layout = await invoke<LayoutInfo>('get_layout');
  } catch {
    // La barra sigue usable aunque falle la consulta.
  }
  renderHeaders();
}

async function open(count: number): Promise<void> {
  try {
    const opened = await invoke<number>('open_tabs', {
      url: urlInput.value,
      count,
    });
    const max = layout?.max_tabs ?? 20;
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
  void invoke<number>('close_all')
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

window.addEventListener('resize', renderHeaders);
void refreshLayout();
window.setInterval(() => void refreshLayout(), 1500);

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
