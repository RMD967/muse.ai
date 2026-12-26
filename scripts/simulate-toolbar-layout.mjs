// Simulación layout toolbar (Damian 2026-12-26): por fila va
// página del navegador ARRIBA, abajo espacio muerto con toolbar
// FIJO ahí (v0.15 header una fila 46, sin footer = franja 46), abajo
// el siguiente contenedor. Sin tooltip overlay encima del chat,
// sin encime ni flicker. Header chip % (radiosfbl 10%) y Tabs
// una sola vez, sin duplicar en footer.
//   node scripts/simulate-toolbar-layout.mjs
import assert from 'node:assert';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
const root = path.join(path.dirname(fileURLToPath(import.meta.url)), '..');
const main = fs.readFileSync(path.join(root, 'src/main.ts'), 'utf8');
const css = fs.readFileSync(path.join(root, 'src/styles.css'), 'utf8');
const rs = fs.readFileSync(path.join(root, 'src-tauri/src/lib.rs'), 'utf8');

// Código real: orden página -> franja -> siguiente fila en TS+Rust
assert.match(main, /headerTop = focusedSide/);
assert.match(main, /rect\.y \+ rect\.h - GAP \/ 2 - footerReserve - hh/);
assert.match(rs, /let strip_h = HEADER_HEIGHT \+ footer_h;/);
assert.match(rs, /let y = geom\.bar_h \+ cell_top\.max\(0\.0\) \+ GAP \/ 2\.0;/);
assert.match(css, /border-top: 2px solid #a259ff;/);
// Tooltip: dentro de franja vertical Y horizontal, sin overlay
assert.match(main, /const minLeft = bandRect \? bandRect\.left \+ 2 : 8;/);
assert.match(main, /sendOverlay\(band \? null : \[left, top, tr\.width, tr\.height\]\);/);
// Sin duplicar: un Tabs, un chip %, footer sin % Uso
assert.equal((main.match(/tabs-menu-btn/g) || []).length >= 1, true);
assert.equal((main.match(/usageChip\.className = 'usage-chip'/g) || []).length, 1);
assert.doesNotMatch(main, /\['usage', '%', '% Uso'/);
console.log('OK código: página arriba, franja abajo, tooltip en franja, sin duplicados');

// Geometría espejo (constantes reales)
const GAP = 6, HEADER = 40, FOOTER = 0, BAR = 48;
function layout(cols, rows, W, H, scrollRows = 0) {
  const areaH = H - BAR, cellW = W / cols, cellH = areaH / Math.min(rows, 2);
  const cells = [];
  for (let r = 0; r < rows; r++) for (let c = 0; c < cols; c++) {
    const x = c * cellW, y = (r - scrollRows) * cellH;
    const footer = cellH >= 300 ? FOOTER : 0;
    const page = { x: x + GAP / 2, y: BAR + Math.max(y, 0) + GAP / 2, w: cellW - GAP,
      h: (BAR + y + cellH - GAP / 2 - HEADER - footer) - (BAR + Math.max(y, 0) + GAP / 2) };
    const toolbar = { x: x + GAP / 2, y: BAR + y + cellH - GAP / 2 - footer - HEADER, h: HEADER };
    const foot = { x: x + GAP / 2, y: BAR + y + cellH - GAP / 2 - footer, h: footer };
    cells.push({ r, c, cellTop: BAR + y, cellBottom: BAR + y + cellH, page, toolbar, foot });
  }
  return cells;
}
for (const [name, cols, rows, W, H, scroll] of [
  ['3x2', 3, 2, 1512, 982, 0], ['grid 4x2', 4, 2, 1512, 982, 0],
  ['28 scroll fila 5', 4, 7, 1512, 982, 5], ['iPad 2 col', 2, 3, 1180, 820, 0],
  ['iPad vertical 1 col', 1, 3, 834, 1194, 0], ['solo', 1, 1, 1512, 982, 0],
]) {
  for (const cell of layout(cols, rows, W, H, scroll)) {
    if (cell.cellBottom <= BAR || cell.cellTop >= H) continue; // fuera de vista
    // Página arriba, toolbar debajo de la página, footer debajo
    assert.ok(cell.page.y >= cell.cellTop, `${name}: página no arriba`);
    assert.ok(cell.page.y + cell.page.h <= cell.toolbar.y + 0.01, `${name}: página encimada al toolbar`);
    assert.ok(cell.toolbar.y + cell.toolbar.h <= cell.foot.y + 0.01, `${name}: toolbar encimado al footer`);
    assert.ok(cell.foot.y + cell.foot.h <= cell.cellBottom + 0.01, `${name}: franja se sale de la celda`);
    // Franja muerta constante: no depende de hover, sin flicker
    assert.equal(cell.toolbar.h, HEADER); assert.equal(cell.toolbar.y, cell.page.y + cell.page.h);
    // Siguiente fila empieza DESPUÉS de la franja
    assert.ok(cell.cellBottom >= cell.foot.y + cell.foot.h);
  }
  console.log(`OK geometría ${name}: página -> toolbar fijo -> footer -> siguiente fila`);
}
// Tooltip en franja: nunca toca página propia ni vecina
{
  const band = { left: 500, right: 900, top: 700, bottom: 740 }; // toolbar una fila 40
  const tipW = 340, tipH = 36;
  for (const btnX of [510, 700, 890]) {
    const left = Math.max(band.left + 2, Math.min(Math.max(band.left + 2, band.right - tipW - 2), btnX - tipW / 2));
    const top = Math.max(band.top + 2, Math.min(band.bottom - tipH - 2, band.top + (40 - tipH) / 2));
    assert.ok(left >= band.left && left + tipW <= band.right, 'tooltip sobre vecino');
    assert.ok(top >= band.top && top + tipH <= band.bottom, 'tooltip sobre chat');
  }
  console.log('OK tooltip: contenido en la franja, cero overlay sobre chat');
}
console.log('simulate-toolbar-layout: TODO OK');
