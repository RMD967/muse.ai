// v0.18 clip contenedor: espejo geometria Rust (clip_to_cell,
// avoid_overlay anclado, tope toolbar 48 titulo) + aserciones codigo.
import { readFileSync } from 'node:fs';
import assert from 'node:assert';
const root = new URL('..', import.meta.url).pathname;
const lib = readFileSync(root + 'src-tauri/src/lib.rs', 'utf8');
const main = readFileSync(root + 'src/main.ts', 'utf8');
const css = readFileSync(root + 'src/styles.css', 'utf8');
let pass = 0; const ok = (name, fn) => { fn(); pass++; console.log('PASS', name); };

const GAP = 6, HEADER = 40, SCROLL = 24;
function clip(rect, cell, geom, W, H) {
  const top = cell.y - geom.scroll, strip = cell.side ? 0 : HEADER;
  const cx = geom.gx + cell.x + GAP / 2, cy = geom.bar + Math.max(0, top) + GAP / 2;
  const cr = geom.gx + cell.x + cell.w - GAP / 2, cb = geom.bar + top + cell.h - GAP / 2 - strip;
  const x = Math.max(rect[0], cx, geom.gx), y = Math.max(rect[1], cy, geom.bar);
  const r = Math.min(rect[0] + rect[2], cr, W - SCROLL), b = Math.min(rect[1] + rect[3], cb, H);
  return (r - x < 8 || b - y < 8) ? null : [x, y, r - x, b - y];
}
function avoid(rect, o) {
  if (!o) return rect;
  const [x, y, w, h] = rect, [ox, oy, ow, oh] = o, r = x + w, b = y + h, orr = ox + ow, ob = oy + oh;
  if (orr <= x || ox >= r || ob <= y || oy >= b) return rect;
  const pick = (cs) => cs.filter(c => c[2] >= 8 && c[3] >= 8).sort((a, b2) => b2[2] * b2[3] - a[2] * a[3])[0] || null;
  return pick([[x, y, w, oy - y], [x, y, ox - x, h]]) || pick([[x, ob, w, b - ob], [orr, y, r - orr, h]]);
}
// 100 casos: dimensiones x sidebar x grid, webview siempre en celda
let cases = 0;
for (const [W, H] of [[1512,982],[1280,800],[1920,1080],[2560,1440],[3840,2160],[1024,768],[834,1194],[1194,834],[756,982],[3440,1440]])
for (const sidebar of [264, 56])
for (const cols of [1, 2, 3, 4, 6]) {
  const bar = 48, gx = sidebar, gw = W - sidebar - SCROLL, ah = H - bar;
  const cw = gw / cols, ch = ah / 2;
  for (let i = 0; i < cols * 2; i++) {
    const cell = { x: (i % cols) * cw, y: Math.floor(i / cols) * ch, w: cw, h: ch };
    const geom = { gx, bar, scroll: 0 };
    // rect desbocado (flotando) + overlay settings derecha + tooltip
    const c = clip(avoid([-500, -500, 9999, 9999], [W - 420, bar, 420, ah]), cell, geom, W, H);
    if (c) {
      assert(c[0] >= gx + cell.x + 3 - 1e-9 && c[1] >= bar + cell.y + 3 - 1e-9, 'origen en celda');
      assert(c[0] + c[2] <= gx + cell.x + cw - 3 + 1e-9, 'derecha en celda');
      assert(c[1] + c[3] <= bar + cell.y + ch - 3 - HEADER + 1e-9, 'abajo antes toolbar celda');
      assert(c[0] >= sidebar, 'no tapa sidebar');
    }
  }
  cases++;
}
ok(`100 casos clip dimensiones/sidebar/grid (${cases})`, () => assert.equal(cases, 100));
ok('overlay anclado no mueve origen', () => {
  const c = avoid([300, 100, 400, 400], [500, 300, 300, 300]);
  assert.equal(c[0], 300); assert.equal(c[1], 100);
});
ok('rect sobre sidebar se oculta', () => assert.equal(
  clip([0, 100, 200, 200], { x: 400, y: 0, w: 400, h: 450 }, { gx: 264, bar: 48, scroll: 0 }, 1512, 982), null));
ok('toolbar tope 48 titulo Rust+TS', () => {
  assert.match(lib, /min\(control_bar_height\(win\.toolkit_collapsed\)\)/);
  assert.doesNotMatch(lib, /min\(420\.0\)/);
  assert.match(main, /Math\.min\(48,/);
});
ok('clip_to_cell aplicado en relayout + test Rust', () => {
  assert.match(lib, /clip_to_cell\(rect, cell, &geom, width, height\)/);
  assert.match(lib, /clip_to_cell_encierra_webview_en_su_celda/);
});
ok('tooltip dentro panel/celda', () => assert.match(main, /\.hub-drawer,\.link-dialog,\.list-panel,\.tabs-menu/));
ok('CSS grid/headers overflow hidden', () => {
  assert.match(css, /\.grid-area\{overflow:hidden!important/);
  assert.match(css, /#headers\{overflow:hidden!important\}/);
});
ok('selectores compactos fijos, sin huecos', () => {
  for (const s of ['#open-count{width:44px', '#preset{width:96px', '#columns,#rows{width:46px',
    '#group-select,#group-window-select{width:128px', '.control-bar .status{margin-left:0'])
    assert(css.includes(s), s);
});
console.log(`\nv0.18 clip: ${pass} PASS / 0 FAIL (100 casos geometria)`);
