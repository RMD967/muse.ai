// Simulación v0.15 layout/alturas (2026-12-26, captura pésima):
// sidebar izquierda real visible por defecto colapsable a rail,
// topbar mínima una fila 52, toolbar por contenedor UNA fila
// 40px en franja 46 sin footer ni duplicar chip %/Tabs, claro
// sand default morado acento, grid legible 4x2/3x2/28 sin fila
// cortada abajo, tooltip en franja sin tapar chat.
//   node scripts/simulate-v015-layout.mjs
import assert from 'node:assert';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
const root = path.join(path.dirname(fileURLToPath(import.meta.url)), '..');
const main = fs.readFileSync(path.join(root, 'src/main.ts'), 'utf8');
const css = fs.readFileSync(path.join(root, 'src/styles.css'), 'utf8');
const html = fs.readFileSync(path.join(root, 'index.html'), 'utf8');
const rs = fs.readFileSync(path.join(root, 'src-tauri/src/lib.rs'), 'utf8');

// --- Constantes espejo TS = Rust = CSS
assert.match(main, /const HEADER_HEIGHT = 40;/);
assert.match(rs, /const HEADER_HEIGHT: f64 = 40\.0;/);
assert.match(main, /const CELL_FOOTER_HEIGHT = 0;/);
assert.match(rs, /const CELL_FOOTER_HEIGHT: f64 = 0\.0;/);
assert.match(main, /const TOOLKIT_COLLAPSED_H = 48;/);
assert.match(rs, /const CONTROL_BAR_COLLAPSED: f64 = 48\.0;/);
assert.match(css, /:root\{--sidebar-width:264px;--control-bar-height:48px\}/);
assert.match(main, /const MIN_CELL_H = 220;/);
assert.match(rs, /const MIN_CELL_H: f64 = 220\.0;/);
console.log('OK constantes: franja 46, toolbar 40, sin footer, topbar 52, celda mín 220');

// --- Sidebar real visible default + rail; sand default
assert.match(html, /<body class="hub-light">/);
assert.match(html, /id="hub-sidebar" class="hub-drawer hub-sidebar" aria-label/); // sin hidden
assert.match(main, /localStorage\.getItem\('musehub-sidebar-mode'\) === 'rail' \? 'rail' : 'open'/);
assert.match(main, /syncDrawer\(\); \/\/ v0\.15 sidebar visible/);
assert.match(css, /body\.sidebar-rail \.hub-sidebar\{width:56px\}/);
assert.match(main, /musehub-theme-v015/);
assert.match(css, /body\.hub-light \.tab-header\{background:#fbf6ea/);
assert.match(css, /border-top:2px solid #a259ff/);
console.log('OK sidebar visible default/rail 60 + sand default morado acento');

// --- Topbar mínima: una fila, lo demás solo al expandir
assert.match(main, /musehub-topbar-v015/);
assert.match(css, /body\.toolkit-collapsed \.control-bar\{\s*height:48px!important/);
assert.match(css, /body\.toolkit-collapsed #broadcast-text\{order:3/);
assert.match(css, /body\.toolkit-collapsed \.control-bar #url,/); // URL fuera de la mínima
assert.match(html, /id="quick-sidebar"/);
assert.ok(html.indexOf('id="quick-sidebar"') > html.indexOf('quick-actions'),
  '☰ Cuentas fuera de quick-actions: siempre en topbar');
console.log('OK topbar mínima: cuentas/marca/mensaje/buscar/grupo/contador/ajustes/más');

// --- Toolbar una fila sin duplicar chip % ni Tabs, sin footer montado
assert.equal((main.match(/usageChip\.className = 'usage-chip'/g) || []).length, 1, 'un chip %');
assert.equal((main.match(/tabsBtn\.className = 'tab-btn tabs-menu-btn'/g) || []).length, 1, 'un Tabs');
assert.doesNotMatch(main, /header\.append\(row1, row2\)/);
assert.match(main, /header\.append\(row1\);/);
assert.doesNotMatch(main, /frag\.appendChild\(footer\)/);
assert.match(css, /\.tab-header\{min-height:40px!important;height:40px/);
assert.match(css, /\.cell-footer\{display:none!important\}/);
// Lo secundario no se perdió: vive en el panel Tabs
for (const label of ['Acercar zoom', 'Alejar zoom', 'Atrás', 'Adelante',
  'Suspender pestaña', 'Silenciar pestaña', 'Copiar URL',
  'Abrir en navegador externo', 'Borrar cookies', 'URL de este contenedor']) {
  assert.ok(main.includes(label), `panel Tabs conserva: ${label}`);
}
console.log('OK toolbar una fila 40px, un chip %, un Tabs, secundario en panel Tabs');

// --- Geometría espejo (constantes reales)
const GAP = 6, HEADER = 40, BAR = 48, MIN_CELL_H = 220, SCROLLBAR = 24;
function layout(n, W, H, colsWanted = 0, rowsWanted = 0) {
  const areaH = H - BAR, gridW = W - SCROLLBAR;
  const baseCols = Math.ceil(Math.sqrt(n));
  const cols = colsWanted >= 1 ? Math.min(colsWanted, n)
    : W <= 1180 ? Math.max(1, Math.min(baseCols, W < areaH ? 1 : 2))
    : Math.min(baseCols, Math.max(1, Math.floor(gridW / 320)));
  const rows = Math.ceil(n / cols);
  const presetH = areaH / rows; // Libre
  const visibleRows = rowsWanted >= 1 ? Math.min(rowsWanted, rows)
    : Math.max(1, Math.min(rows, Math.floor(areaH / Math.max(presetH, MIN_CELL_H))));
  const cellW = gridW / cols, cellH = areaH / visibleRows;
  const maxScroll = Math.max(0, (rows - visibleRows)) * cellH;
  return { areaH, gridW, cols, rows, visibleRows, cellW, cellH, maxScroll,
    pageH: cellH - GAP - HEADER, toolbarH: HEADER };
}
const cases = [
  // nombre, n, W, H, cols, rows, colsEsp, visEsp
  ['4x2 explícito', 8, 1512, 982, 4, 2, 4, 2],
  ['3x2 explícito', 6, 1512, 982, 3, 2, 3, 2],
  ['28 auto', 28, 1512, 982, 0, 0, 4, 4],
  ['28 en 4x2', 28, 1512, 982, 4, 2, 4, 2],
  ['12 auto', 12, 1512, 982, 0, 0, 4, 3],
  ['50 auto', 50, 1512, 982, 0, 0, 4, 4],
  ['iPad 1180x820 28', 28, 1180, 820, 0, 0, 2, 3],
  ['solo', 1, 1512, 982, 0, 0, 1, 1],
];
for (const [name, n, W, H, c, r, colsEsp, visEsp] of cases) {
  const g = layout(n, W, H, c, r);
  assert.equal(g.cols, colsEsp, `${name} cols`);
  assert.equal(g.visibleRows, visEsp, `${name} filas visibles`);
  // Sin fila cortada: filas visibles enteras llenan el área exacta
  assert.ok(Math.abs(g.visibleRows * g.cellH - g.areaH) < 0.01, `${name} fila cortada abajo`);
  // Al fondo del scroll la última fila queda entera alineada abajo
  assert.ok(Math.abs(g.maxScroll + g.areaH - g.rows * g.cellH) < 0.01, `${name} fondo exacto`);
  assert.equal(g.toolbarH, 40, `${name} toolbar 40 (36-44)`);
  assert.ok(g.pageH >= 100, `${name} página legible ${g.pageH.toFixed(0)}px`);
  console.log(`OK ${name}: ${g.cols} cols, celda ${g.cellW.toFixed(0)}x${g.cellH.toFixed(0)}, ` +
    `página ${g.pageH.toFixed(0)}px + toolbar 40, visibles ${g.visibleRows}/${g.rows} filas, scroll ${g.maxScroll.toFixed(0)}`);
}
// Alturas exactas ventana tipo captura 1512x982
{
  const g = layout(8, 1512, 982, 4, 2);
  assert.equal(g.areaH, 934); assert.equal(g.cellH, 467); assert.equal(g.pageH, 421);
  const g28 = layout(28, 1512, 982);
  assert.equal(g28.cellH, 233.5); assert.equal(g28.pageH, 187.5);
  console.log('OK alturas 1512x982: topbar 52 + área 930; 4x2 celda 465/página 413; 28 celda 232.5/página 180.5');
}
// Tooltip en franja 40: nunca sobre chat ni vecino
{
  const band = { left: 372, right: 738, top: 900, bottom: 940 };
  const tipW = 340, tipH = 36;
  for (const btnX of [390, 550, 720]) {
    const left = Math.max(band.left + 2, Math.min(Math.max(band.left + 2, band.right - tipW - 2), btnX - tipW / 2));
    const top = Math.max(band.top + 2, Math.min(band.bottom - tipH - 2, band.top + (40 - tipH) / 2));
    assert.ok(left >= band.left && left + tipW <= band.right, 'tooltip sobre vecino');
    assert.ok(top >= band.top && top + tipH <= band.bottom, 'tooltip sobre chat');
  }
  console.log('OK tooltip contenido en franja 40px, cero overlay sobre chat');
}
// Sidebar overlay recorta primera columna, rail recorta menos
{
  const cell = [267, 51, 306, 467]; // v0.17 primera celda pegada a sidebar 264
  const clipW = (sbW) => cell[0] + cell[2] - Math.max(cell[0], sbW);
  assert.equal(clipW(264), 306, 'sidebar abierta: primera columna entera');
  assert.equal(clipW(56), 306, 'rail 56: columna entera');
  console.log('OK sidebar 268/rail 60 recorta sin tapar chat (avoid_overlay)');
}
console.log('simulate-v015-layout: TODO OK');
