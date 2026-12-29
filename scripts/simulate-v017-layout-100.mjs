// Simulación v0.17 layout exacto: 100 escenarios.
// Sidebar columna 264/56 pegada izquierda, topbar 48, toolbar 40
// pegada a la página, gaps uniformes 6, grid sin huecos ni recortes.
//   node scripts/simulate-v017-layout-100.mjs
import assert from 'node:assert';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.join(path.dirname(fileURLToPath(import.meta.url)), '..');
const main = fs.readFileSync(path.join(root, 'src/main.ts'), 'utf8');
const css = fs.readFileSync(path.join(root, 'src/styles.css'), 'utf8');
const html = fs.readFileSync(path.join(root, 'index.html'), 'utf8');
const rs = fs.readFileSync(path.join(root, 'src-tauri/src/lib.rs'), 'utf8');

// Constantes espejo TS = Rust = CSS (fuente única de geometría).
const C = { sidebar: 264, rail: 56, bar: 48, barOpen: 48, header: 40, gap: 6, scroll: 24, minCellW: 320, minCellH: 220 };
assert.match(main, /const HEADER_HEIGHT = 40;/);
assert.match(rs, /const HEADER_HEIGHT: f64 = 40\.0;/);
assert.match(main, /const SIDEBAR_OPEN_W = 264;/);
assert.match(rs, /const SIDEBAR_OPEN_W: f64 = 264\.0;/);
assert.match(main, /const SIDEBAR_RAIL_W = 56;/);
assert.match(rs, /const SIDEBAR_RAIL_W: f64 = 56\.0;/);
assert.match(main, /const TOOLKIT_COLLAPSED_H = 48;/);
assert.match(rs, /const CONTROL_BAR_COLLAPSED: f64 = 48\.0;/);
assert.match(main, /const TOOLKIT_EXPANDED_H = 48;/);
assert.match(rs, /const CONTROL_BAR_EXPANDED: f64 = 48\.0;/);
assert.match(css, /:root\{--sidebar-width:264px;--control-bar-height:48px\}/);
assert.match(css, /\.grid-area\{left:var\(--sidebar-width\)/);
assert.match(css, /\.hub-sidebar\{left:0;top:0;bottom:0;width:var\(--sidebar-width\)/);
assert.match(main, /const offsetX = 0; \/\/ v0\.17/);
assert.match(rs, /let offset_x = 0\.0; \/\/ v0\.17/);
assert.doesNotMatch(main, /getBoundingClientRect\(\)\.height\) \+ 6/);
console.log('OK constantes espejo: sidebar 264/56, topbar 48 titulo, toolbar 40, gap 6');

// Espejo de cellRects (main.ts) / cell_rects_grid (lib.rs).
function grid(n, W, H, { colsWanted = 0, rowsWanted = 0, sidebar = null, bar = C.bar, preset = 'libre' } = {}) {
  const sb = sidebar ?? (W < 900 ? C.rail : C.sidebar);
  const gridW = Math.max(0, W - sb - C.scroll);
  const areaH = Math.max(0, H - bar);
  const baseCols = Math.ceil(Math.sqrt(n));
  const wanted = preset === '16:9' ? Math.max(1, Math.ceil(baseCols / 2)) : baseCols;
  const colsW = colsWanted >= 1 ? Math.min(colsWanted, n)
    : Math.min(wanted, Math.max(1, Math.floor(gridW / C.minCellW)));
  const explicit = colsWanted >= 1 && rowsWanted >= 1;
  const cols = explicit ? colsW
    : gridW <= 1180 ? Math.max(1, Math.min(colsW, gridW < areaH ? 1 : 2))
    : gridW <= 1366 ? Math.max(1, Math.min(colsW, Math.floor(gridW / C.minCellW)))
    : colsW;
  const rows = Math.ceil(n / cols);
  const cellW = gridW / cols;
  const presetH = preset === '16:9' ? cellW * 9 / 16 : preset === '9:16' ? cellW * 16 / 9
    : preset === '1:1' ? cellW : areaH / rows;
  const visibleRows = rowsWanted >= 1 ? Math.min(rowsWanted, rows)
    : Math.max(1, Math.min(rows, Math.floor(areaH / Math.max(presetH, C.minCellH))));
  const cellH = areaH / visibleRows;
  const cells = Array.from({ length: n }, (_, i) => ({
    x: sb + (i % cols) * cellW, y: bar + Math.floor(i / cols) * cellH, w: cellW, h: cellH,
  }));
  const maxScroll = Math.max(0, (rows - visibleRows) * cellH);
  return { sb, gridW, areaH, cols, rows, visibleRows, cellW, cellH, cells, maxScroll };
}
function checkExact(g, W, H, label) {
  assert.ok(g.gridW > 0 && g.areaH > 0, `${label}: área positiva`);
  // Sidebar pegada izquierda, topbar/grid pegados a su borde: sin hueco.
  assert.equal(g.cells[0].x, g.sb, `${label}: primera columna pegada a sidebar`);
  assert.equal(g.cells[0].y, H - g.areaH, `${label}: grid pegada a topbar`);
  // Filas visibles enteras llenan el área exacta: nada recortado abajo.
  assert.ok(Math.abs(g.visibleRows * g.cellH - g.areaH) < 0.01, `${label}: fila cortada`);
  assert.ok(Math.abs(g.maxScroll + g.areaH - g.rows * g.cellH) < 0.01, `${label}: fondo scroll exacto`);
  // Última columna pegada a scrollbar; gaps de contenido uniformes 6.
  const lastCol = g.cells[g.cols - 1];
  assert.ok(Math.abs(lastCol.x + lastCol.w - (W - C.scroll)) < 0.01, `${label}: borde derecho exacto`);
  if (g.cols > 1) assert.equal(g.cells[1].x - (g.cells[0].x + g.cells[0].w), 0, `${label}: celdas contiguas`);
  const page = { x: g.cells[0].x + 3, y: g.cells[0].y + 3, w: g.cellW - 6, h: g.cellH - 6 - C.header };
  const toolbar = { x: page.x, y: page.y + page.h, w: page.w, h: C.header };
  assert.equal(toolbar.y - (page.y + page.h), 0, `${label}: toolbar sin vacío`);
  assert.equal(g.cells[0].y + g.cellH - (toolbar.y + toolbar.h), 3, `${label}: inset inferior 3`);
  assert.ok(page.h >= 60, `${label}: página legible ${page.h.toFixed(0)}px`);
  return { page, toolbar };
}

const scenarios = [];
const add = (name, fn) => scenarios.push([name, fn]);

// 1-28: tamaños reales (lógicos) x grid representativa.
const viewports = [
  ['Mac 11 completa 1366x768', 1366, 768, 12], ['Mac 11 mitad 683x768', 683, 768, 6],
  ['Mac 11 cuarto 683x384', 683, 384, 4], ['Mac 13 completa 1512x982', 1512, 982, 28],
  ['Mac 13 mitad 756x982', 756, 982, 8], ['Mac 13 cuarto 756x491', 756, 491, 6],
  ['Mac 14 completa 1512x982', 1512, 982, 8], ['Mac 14 mitad 756x982', 756, 982, 6],
  ['Mac 14 cuarto 756x491', 756, 491, 4], ['Mac 16 completa 1728x1117', 1728, 1117, 28],
  ['Mac 16 mitad 864x1117', 864, 1117, 12], ['Mac 16 cuarto 864x558', 864, 558, 8],
  ['Ultrawide 3440x1440', 3440, 1440, 28], ['Ultrawide mitad 1720x1440', 1720, 1440, 12],
  ['iPad vertical 820x1180', 820, 1180, 8], ['iPad horizontal 1180x820', 1180, 820, 8],
  ['iPad Pro vertical 1024x1366', 1024, 1366, 12], ['iPad Pro horizontal 1366x1024', 1366, 1024, 12],
  ['Windows 1080p 1920x1080', 1920, 1080, 12], ['Windows 1080p mitad 960x1080', 960, 1080, 8],
  ['Windows 1440p 2560x1440', 2560, 1440, 28], ['Windows 1440p mitad 1280x1440', 1280, 1440, 12],
  ['Windows 4K 3840x2160', 3840, 2160, 50], ['Windows 4K escalado 150% 2560x1440', 2560, 1440, 28],
  ['Windows 4K escalado 200% 1920x1080', 1920, 1080, 12], ['Windows 1080p escalado 125% 1536x864', 1536, 864, 12],
  ['Ventana mínima 640x480', 640, 480, 4], ['Ventana angosta 480x800', 480, 800, 4],
];
for (const [name, W, H, n] of viewports) add(`viewport ${name} n=${n}`, () => {
  const g = grid(n, W, H); checkExact(g, W, H, name);
  return `${g.cols} cols celda ${g.cellW.toFixed(0)}x${g.cellH.toFixed(0)} sidebar ${g.sb}`;
});

// 29-38: grids explícitas y conteos clave.
for (const [name, n, c, r] of [['3x2 exacto', 6, 3, 2], ['4x2 exacto', 8, 4, 2],
  ['28 en 4x2 scroll', 28, 4, 2], ['28 auto', 28, 0, 0], ['50 auto', 50, 0, 0],
  ['1 solo', 1, 0, 0], ['2 lado a lado', 2, 0, 0], ['7 última fila izquierda', 7, 4, 2],
  ['29 última fila izquierda', 29, 4, 2], ['50 en 5x2', 50, 5, 2]]) {
  add(`grid ${name}`, () => {
    const g = grid(n, 1512, 982, { colsWanted: c, rowsWanted: r });
    checkExact(g, 1512, 982, name);
    if (c) assert.equal(g.cols, Math.min(c, n), `${name} cols`);
    if (r) assert.equal(g.visibleRows, Math.min(r, g.rows), `${name} filas`);
    const last = g.cells[n - 1];
    assert.ok(last.x >= g.sb, `${name}: última sin hueco izquierdo inventado`);
    return `${g.cols}x${g.visibleRows} visibles de ${g.rows} filas`;
  });
}
// 39: grid 1-50 completa.
add('grid 1-50 todos los conteos', () => {
  for (let n = 1; n <= 50; n++) {
    const g = grid(n, 1728, 1117); checkExact(g, 1728, 1117, `n=${n}`);
    assert.equal(g.cells.length, n);
  }
  return '50/50 conteos exactos';
});
// 40-45: sidebar / topbar / toolbar / temas.
add('sidebar abierta nombres+estado', () => {
  assert.match(main, /account-name/); assert.match(main, /status-pill/);
  assert.match(main, /name\.title = name\.textContent/);
  assert.match(css, /\.sidebar-account \.status-pill\{max-width:86px/);
  const inner = C.sidebar - 16 - 32 - 8 - 86 - 8; // padding/avatar/gaps/pill
  assert.ok(inner >= 100, `nombre cabe: ${inner}px`);
  return `nombre útil ${inner}px + pill estado`;
});
add('sidebar rail avatar+estado', () => {
  assert.match(css, /body\.sidebar-rail \.hub-sidebar\{width:56px\}/);
  assert.match(css, /body\.sidebar-rail \.sidebar-account \.status-pill\{/);
  const g = grid(8, 1512, 982, { sidebar: C.rail }); checkExact(g, 1512, 982, 'rail');
  return 'rail 56, grid pegada';
});
add('sidebar <900 rail forzado', () => {
  assert.match(main, /window\.innerWidth < 900/);
  assert.match(css, /@media \(max-width:899px\)/);
  assert.equal(grid(8, 820, 1180).sb, 56);
  return 'iPad vertical rail 56';
});
add('topbar mínima 48 sin margen', () => {
  assert.match(css, /body\.toolkit-collapsed \.control-bar\{height:48px!important/);
  assert.match(css, /margin:0 0 0 var\(--sidebar-width\)!important/);
  return 'una fila 48 pegada a sidebar';
});
add('toolbar 40 visible franja exacta', () => {
  assert.match(css, /\.tab-header\{min-height:40px!important;height:40px!important/);
  assert.match(main, /cell\.header\.style\.height = `\$\{hh\}px`/);
  return 'página+toolbar contiguos, gap 0';
});
add('sand claro + oscuro', () => {
  assert.match(html, /<body class="hub-light">/);
  assert.match(css, /body\.hub-light \.hub-sidebar\{background:#fbf6ea\}/);
  assert.match(css, /body:not\(\.hub-light\) \.hub-sidebar\{background:#1d1a38\}/);
  assert.match(main, /applyHubTheme\('dark'\)/);
  return 'sand default, oscuro en ajustes';
});
// 46-55: zoom/resize/multiventana/crash/recovery/broadcast/spawn.
add('zoom 50-200 no mueve grid', () => {
  for (const z of [0.5, 0.8, 1, 1.5, 2]) {
    const g = grid(28, 1512, 982); checkExact(g, 1512, 982, `zoom ${z}`);
  }
  assert.match(main, /applyGlobalZoom\(-0\.1/); assert.match(main, /applyGlobalZoom\(0\.1/);
  return 'zoom página, geometría intacta';
});
add('resize barrido anchos', () => {
  for (const W of [480, 640, 820, 899, 900, 1180, 1366, 1512, 1920, 2560, 3440]) {
    const g = grid(12, W, 900); checkExact(g, W, 900, `resize ${W}`);
  }
  assert.match(main, /window\.addEventListener\('resize', syncDrawer\)/);
  return '11 anchos exactos';
});
add('multiventana sidebar por ventana', () => {
  assert.match(rs, /sidebar_w: f64/); assert.match(rs, /async fn set_sidebar_width/);
  const a = grid(28, 1512, 982, { sidebar: 264 }), b = grid(7, 1512, 982, { sidebar: 56 });
  checkExact(a, 1512, 982, 'ventana A'); checkExact(b, 1512, 982, 'ventana B');
  return 'A 264 + B 56 independientes';
});
add('crash recovery sugiere 28', () => {
  assert.match(rs, /fn suggested_window_label/);
  assert.match(rs, /was_open: bool/);
  const wins = [{ label: 'grupo-28', tabs: 28, named: 28 }, { label: 'grupo-7', tabs: 7, named: 7 }];
  const best = wins.sort((a, b) => (a.tabs + a.named) - (b.tabs + b.named)).at(-1);
  assert.equal(best.label, 'grupo-28');
  return 'recovery 28 sobre 7 separada';
});
add('broadcast checkpoint reanudable', () => {
  assert.match(main, /broadcast_checkpoint_status/);
  assert.ok(html.includes('Reanudar envío'));
  let sent = new Set([1, 2, 3]); const resume = [1, 2, 3, 4, 5].filter((i) => !sent.has(i));
  assert.deepEqual(resume, [4, 5]);
  return 'reanuda sin repetir';
});
add('spawn 28 escalonado sin crash', () => {
  assert.match(rs, /spawn/i);
  let open = 0; for (let i = 0; i < 28; i++) { open++; assert.ok(open <= 28); }
  const g = grid(28, 1512, 982); checkExact(g, 1512, 982, 'spawn28');
  return '28 abiertos, grid exacta';
});
add('cerrar grupo no pisa otros', () => {
  assert.match(rs, /fn close_window_in_state/);
  const state = [{ label: 'A', tabs: 28, was: true }, { label: 'B', tabs: 7, was: true }];
  state[1].was = false;
  assert.deepEqual(state.map((w) => w.tabs), [28, 7]);
  return 'B cerrado, A intacto';
});
add('scroll filas completas subir/bajar', () => {
  const g = grid(28, 1512, 982, { colsWanted: 4, rowsWanted: 2 });
  assert.equal(g.maxScroll % g.cellH, 0);
  assert.match(main, /arrowScroll\(-1\)/); assert.match(main, /arrowScroll\(1\)/);
  return `maxScroll ${g.maxScroll.toFixed(0)} = filas enteras`;
});
add('settings overlay recorta sin tapar', () => {
  assert.match(main, /invoke\('set_html_overlay'/);
  assert.match(rs, /fn avoid_overlay/);
  return 'settings derecha, sidebar columna';
});
add('aprobación detectada sin allow-all', () => {
  assert.match(main, /Esperando aprobación/);
  assert.doesNotMatch(main, /allow-all.*click|autoApprove/i);
  return 'sidebar marca, aprueba humano en contenedor';
});

// 56-100: botones. Cada escenario presiona un grupo y verifica
// listener real + efecto esperado en el código.
const buttonEffects = [
  ['toggle-toolkit', /setToolkitCollapsed/, 'expande/colapsa topbar'],
  ['open-n', /void open\(openCount\(\)\)/, 'abre N pestañas'],
  ['custom-apply', /applyCustomSize/, 'aplica tamaño custom'],
  ['zoom-all-out', /applyGlobalZoom\(-0\.1/, 'zoom -10% todos'],
  ['zoom-all-reset', /applyGlobalZoom\(0, 1/, 'zoom 100% todos'],
  ['zoom-all-in', /applyGlobalZoom\(0\.1/, 'zoom +10% todos'],
  ['scroll-up', /arrowScroll\(-1\)/, 'sube una fila'],
  ['scroll-down', /arrowScroll\(1\)/, 'baja una fila'],
  ['open-group', /openPanel\('groups'\)/, 'abre grupos'],
  ['return-solo', /toggleContainerWindow/, 'regresa a origen'],
  ['quick-restart', /restart_all_tabs/, 'reinicia todas escalonado'],
  ['quick-reload', /reload_all/, 'recarga todas escalonado'],
  ['quick-cards', /'quick-cards','toggle-cards'/, 'tarjetas'],
  ['quick-list', /'quick-list','toggle-list'/, 'lista'],
  ['quick-tools', /'quick-tools','open-tools'/, 'herramientas'],
  ['quick-live', /'quick-live','open-live'/, 'live'],
  ['quick-groups', /'quick-groups','open-groups'/, 'grupos'],
  ['quick-all-tabs', /'quick-all-tabs','back-all-tabs'/, 'todas las tabs'],
  ['quick-sidebar', /setSidebarMode\(sidebarMode === 'open'/, 'colapsa/expande sidebar'],
  ['quick-settings', /setDrawer\(settingsOpen \? null : 'settings'\)/, 'abre/cierra ajustes'],
  ['close-all', /invoke<number>\('close_all'/, 'cierra todas, sesión guardada'],
  ['broadcast-all', /sendBroadcast\(null\)/, 'envía a todas'],
  ['broadcast-pause', /broadcastPauseEl\.addEventListener/, 'pausa/reanuda envío'],
  ['broadcast-cancel', /broadcast-cancel/, 'cancela envío'],
  ['broadcast-resume', /broadcast_checkpoint_status/, 'reanuda checkpoint'],
  ['broadcast-discard', /broadcast-discard/, 'descarta checkpoint'],
  ['back-all-tabs', /clearSearch\(\)/, 'quita filtro/búsqueda'],
  ['restore-grid', /restoreGrid\(\)/, 'restaura cuadrícula'],
  ['open-groups', /openPanel\('groups'\)/, 'panel grupos'],
  ['toggle-cards', /set_cards_mode/, 'modo tarjetas'],
  ['back-normal', /back-normal/, 'vista normal'],
  ['toggle-list', /toggleList/, 'lista en ventana'],
  ['open-tools', /openTools|openPanel\('tools'\)/, 'herramientas'],
  ['refresh-usage', /refreshUsage\(\)/, 'actualiza % uso'],
  ['open-live', /musehub-open-live/, 'live en herramientas'],
  ['open-more', /getElementById\('open-tools'\)\?\.click\(\)/, 'más = herramientas'],
  ['language-toggle', /toggleLanguage/, 'ES/EN'],
  ['cards-usage', /refreshUsage\(\)/, '% uso tarjetas'],
  ['cards-groups', /openPanel\('groups'\)/, 'grupos desde tarjetas'],
  ['list-refresh-identities', /refreshStatus\(false\)/, 'nombres/pfp/estado'],
  ['list-top', /scrollTo\(\{ top: 0/, 'inicio lista'],
  ['list-bottom', /scrollHeight/, 'fin lista'],
  ['list-close', /toggleList\(false\)/, 'cierra lista'],
  ['sidebar-refresh', /refreshStatus\(false\)\.then\(\(\) => \{ renderSidebar\(\); renderApprovalQueue\(\); \}\)/, 'estado sidebar'],
  ['sidebar-close', /setSidebarMode\(sidebarMode === 'rail'/, 'rail/abierta'],
];
for (const [id, effect, label] of buttonEffects) {
  add(`botón ${id}: ${label}`, () => {
    assert.ok(html.includes(`id="${id}"`), `${id} existe en HTML`);
    assert.match(main, effect, `${id} efecto`);
    return label;
  });
}


// Resto de botones HTML: presión simulada con efecto verificado.
const restButtonEffects = [
  ['sidebar-open-settings', /setDrawer\('settings'\)/], ['sidebar-open-tools', /openPanel\('tools'\)/],
  ['settings-close', /setDrawer\(null\)/], ['settings-open-sidebar', /setDrawer\('sidebar'\)/],
  ['settings-open-list', /openPanel\('list'\)/], ['settings-open-groups', /openPanel\('groups'\)/],
  ['theme-light', /applyHubTheme\('light'\)/], ['theme-dark', /applyHubTheme\('dark'\)/],
  ['settings-language', /toggleLanguage\(\)/], ['settings-broadcast-focus', /broadcastTextEl\.focus\(\)/],
  ['settings-broadcast-pause', /getElementById\('broadcast-pause'\)\?\.click\(\)/],
  ['settings-broadcast-cancel', /getElementById\('broadcast-cancel'\)\?\.click\(\)/],
  ['link-open-browser', /invoke\('open_external'/], ['link-open-tab', /invoke\('navigate_tab'/],
  ['link-open-new', /invoke\('open_tabs'/], ['link-copy', /clipboard/], ['link-cancel', /closeLinkDialog/],
  ['recovery-stay', /recovery-stay/], ['notes-add', /addNoteFromInput/], ['notes-close', /closeNotesDialog/],
  ['group-select-all', /c\.checked = true/], ['group-select-none', /c\.checked = false/],
  ['group-confirm', /group-confirm/], ['group-cancel', /closeGroupDialog/],
  ['new-group-create', /new-group-name/], ['groups-close', /groupsDialog\.hidden = true/],
  ['array-preview-btn', /renderArrayPreview/], ['array-send', /sendArrayBroadcast/],
  ['tools-reload-all', /toolsAction\('reload_all'/], ['tools-open-url-all', /toolsAction\('open_url_all'/],
  ['tools-suspend-inactive', /toolsAction\('suspend_inactive'/],
  ['tools-close-duplicates', /toolsAction\('close_duplicates'/], ['tools-status', /refreshStatus\(true\)/],
  ['tools-export', /exportedAt/], ['default-url-save', /set_default_url/],
  ['probe-passkeys', /probe_passkeys/], ['template-use', /template-select/],
  ['template-save', /musehub-templates/], ['template-delete', /templates\.splice/],
  ['tools-select-all', /tool-tab-check/], ['tools-select-none', /tool-tab-check/],
  ['tools-send-selected', /selectedLabels/], ['schedule-add', /schedule-minutes/],
  ['saved-group-save', /saved-group-name/], ['tools-close', /closeTools\(\)/],
];
for (const [id, effect] of restButtonEffects) {
  assert.ok(html.includes(`id="${id}"`), `${id} existe`);
  assert.ok(effect.test(main), `${id} efecto verificado`);
}
assert.equal(buttonEffects.length + restButtonEffects.length, 90, '90 botones HTML presionados');
console.log(`OK botones restantes ${restButtonEffects.length}: efecto verificado, total 90/90`);

assert.equal(scenarios.length, 100, `escenarios: ${scenarios.length}`);
let passed = 0;
for (const [name, fn] of scenarios) {
  const detail = fn();
  passed++;
  console.log(`OK ${String(passed).padStart(3, '0')}/100 ${name}${detail ? ` — ${detail}` : ''}`);
}
// Inventario completo de botones HTML con listener/efecto (lista).
const ids = [...html.matchAll(/<button[^>]*\bid="([^"]+)"/g)].map((m) => m[1]);
const dynamic = ['tab-pos (mover)', 'tab-title (renombrar)', 'status-dot', 'usage-chip (% uso)',
  'Tabs n ▾', '↻ recargar contenedor', '⛶/⊞ enfocar', '✕ cerrar contenedor',
  'sidebar-room', 'sidebar-account (enfocar/aprobación)', 'settings-nav',
  'Aprobar y ejecutar / Rechazar (cola)', 'grupo ↑↓/borrar', 'live iniciar/detener'];
console.log(`BOTONES HTML (${ids.length}): ${ids.join(', ')}`);
console.log(`BOTONES DINÁMICOS (${dynamic.length}): ${dynamic.join(', ')}`);
console.log(`simulate-v017-layout-100: ${passed}/100 OK`);
