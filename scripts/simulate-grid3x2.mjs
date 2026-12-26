// Simulación grid 3x2 tableta M4 (2026-12-26): selector 3x2,
// 6 bots, zoom 50%, pero layout real 2x2 visible + scroll.
// Causa: el tope tableta ≤1180px (2 columnas) y el tope ≤1366
// (celda ≥320) en cell_rects_grid (lib.rs) y cellRects (main.ts)
// pisaban el grid explícito columnas+filas. Fix: columnas+filas
// explícitas mandan exactas en cualquier ancho; el tope solo
// protege Columnas guardadas SIN filas y Auto. El zoom es zoom
// de página WKWebView, no entra en la geometría.
//   node scripts/simulate-grid3x2.mjs
import assert from 'node:assert';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.join(path.dirname(fileURLToPath(import.meta.url)), '..');
const lib = fs.readFileSync(path.join(root, 'src-tauri/src/lib.rs'), 'utf8');
const main = fs.readFileSync(path.join(root, 'src/main.ts'), 'utf8');

// --- El código real trae el bypass de grid explícito en ambos lados
assert.match(lib, /let explicit_grid = \(1\.\.=20\)\.contains\(&columns\) && \(1\.\.=20\)\.contains\(&rows_wanted\);/);
assert.match(lib, /let cols = if explicit_grid \{\s*cols_wanted\s*\} else if width <= 1180\.0/);
assert.match(main, /const explicitGrid = columns >= 1 && columns <= 20 && rowsWanted >= 1 && rowsWanted <= 20;/);
assert.match(main, /const cols = explicitGrid\s*\? colsWanted\s*: width <= 1180/);
console.log('OK código: grid explícito manda en lib.rs y main.ts antes del tope tableta');

// --- Espejo de cell_rects_grid/cellRects (libre, sin enfoque)
const MIN_CELL_WIDTH = 320;
function cellRects(n, width, height, columns, rowsWanted, { fixed = true } = {}) {
  const baseCols = Math.ceil(Math.sqrt(n));
  const colsWanted = columns >= 1 && columns <= 20
    ? Math.min(columns, n)
    : Math.min(baseCols, Math.max(1, Math.floor(width / MIN_CELL_WIDTH)));
  const explicitGrid = fixed && columns >= 1 && columns <= 20 && rowsWanted >= 1 && rowsWanted <= 20;
  const cols = explicitGrid
    ? colsWanted
    : width <= 1180
      ? Math.max(1, Math.min(colsWanted, width < height ? 1 : 2))
      : width <= 1366
        ? Math.max(1, Math.min(colsWanted, Math.floor(width / MIN_CELL_WIDTH)))
        : colsWanted;
  const rows = Math.ceil(n / cols);
  const cellW = width / cols;
  const visibleRows = rowsWanted >= 1 && rowsWanted <= 20
    ? Math.min(rowsWanted, rows)
    : Math.max(1, Math.min(rows, Math.floor(height / (height / rows))));
  const cellH = rowsWanted >= 1 && rowsWanted <= 20
    ? height / visibleRows
    : Math.max(160, height / rows);
  const lastRow = n - (rows - 1) * cols;
  const rects = Array.from({ length: n }, (_, i) => {
    const row = Math.floor(i / cols);
    const col = i % cols;
    const inRow = row === rows - 1 ? lastRow : cols;
    return { x: (width - inRow * cellW) / 2 + col * cellW, y: row * cellH, w: cellW, h: cellH };
  });
  const contentH = Math.max(...rects.map((r) => r.y + r.h));
  const maxScroll = Math.max(0, Math.ceil((contentH - height) / cellH) * cellH);
  const visible = rects.filter((r) => r.y + r.h <= height + 0.01 && r.x + r.w <= width + 0.01).length;
  return { cols, rows, cellW, cellH, rects, maxScroll, visible };
}

// Ventana -> área útil: grid_width = ventana - scrollbar 24,
// area_height = ventana - toolkit expandido 92 (compute_geometry).
const SCROLLBAR = 24, BAR = 92;
const sizes = [
  ['M4 11" ventana recortada 1180x834', 1180, 834],
  ['M4 11" completa 1210x834', 1210, 834],
  ['M4 13" completa 1376x1032', 1376, 1032],
  ['M4 11" vertical 834x1210', 834, 1210],
  ['M4 13" vertical 1032x1376', 1032, 1376],
  ['ventana partida 1024x768', 1024, 768],
  ['ventana chica 900x700', 900, 700],
  ['escritorio 1512x982', 1512, 982],
  ['escritorio 1920x1080', 1920, 1080],
];

// Antes del fix: 3x2 en ≤1180 útil salía 2 columnas (2x2 visible).
const before = cellRects(6, 1180 - SCROLLBAR, 834 - BAR, 3, 2, { fixed: false });
assert.equal(before.cols, 2, 'antes: tope tableta forzaba 2 columnas');
assert.equal(before.visible, 4, 'antes: solo 4 visibles (2x2) + scroll');
assert.ok(before.maxScroll > 0, 'antes: había scroll');
console.log(`OK causa reproducida: antes 1180x834 -> ${before.cols} cols, ${before.visible}/6 visibles, scroll ${before.maxScroll.toFixed(0)}px`);

for (const [label, winW, winH] of sizes) {
  const w = winW - SCROLLBAR, h = winH - BAR;
  // Zoom 50%: no es parámetro de la geometría; mismo resultado.
  const r = cellRects(6, w, h, 3, 2);
  assert.equal(r.cols, 3, `${label}: 3 columnas exactas`);
  assert.equal(r.rows, 2, `${label}: 2 filas exactas`);
  assert.equal(r.visible, 6, `${label}: 6/6 visibles sin corte`);
  assert.equal(r.maxScroll, 0, `${label}: sin scroll`);
  assert.ok(Math.abs(r.cellW - w / 3) < 0.01 && Math.abs(r.cellH - h / 2) < 0.01, `${label}: celda recalculada`);
  r.rects.forEach((rect, i) => {
    assert.ok(Math.abs(rect.x - (i % 3) * w / 3) < 0.01, `${label} celda ${i} x`);
    assert.ok(Math.abs(rect.y - Math.floor(i / 3) * h / 2) < 0.01, `${label} celda ${i} y`);
    assert.ok(rect.x + rect.w <= w + 0.01 && rect.y + rect.h <= h + 0.01, `${label} celda ${i} sin corte`);
  });
  console.log(`OK ${label}: útil ${w}x${h}, celda ${r.cellW.toFixed(1)}x${r.cellH.toFixed(1)}, 3x2, 6/6 visibles, scroll 0`);
}

// Protección tableta intacta sin filas / Auto.
assert.equal(cellRects(6, 1156, 742, 5, 0).cols, 2, 'columnas guardadas sin filas: tope 2');
assert.equal(cellRects(6, 810, 1118, 5, 0).cols, 1, 'vertical sin filas: tope 1');
assert.equal(cellRects(6, 1156, 742, 0, 0).cols, 2, 'auto tableta: 2');
assert.equal(cellRects(6, 1352, 940, 6, 0).cols, 4, '≤1366 sin filas: celda ≥320');
// Otros grids explícitos también exactos en tableta.
assert.equal(cellRects(16, 1156, 742, 4, 4).visible, 16, '4x4 explícito: 16 visibles');
assert.equal(cellRects(25, 1156, 742, 5, 5).visible, 25, '5x5 explícito: 25 visibles');
const partial = cellRects(7, 1156, 742, 3, 2);
assert.equal(partial.cols, 3); assert.equal(partial.visible, 6);
assert.ok(partial.maxScroll > 0, '7 bots en 3x2: el 7o va a scroll, grid no se rompe');
console.log('OK protección sin filas/Auto intacta; 4x4 y 5x5 explícitos exactos; 7 en 3x2 scrollea el extra');
console.log('simulate-grid3x2: TODO OK');
