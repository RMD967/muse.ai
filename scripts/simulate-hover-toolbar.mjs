// Simulación hover toolbar (2026-12-26): al pasar el mouse por el
// contenedor el tooltip/toolbar se encimaba al chat y parpadeaba.
// Causa: pointerover/pointerout sin filtrar hijos escondían en cada
// cruce y mandaban set_html_overlay(null); 110ms después mostraba y
// Rust recortaba el webview otra vez (clip/restaura en ráfaga).
// Fix en main.ts initTooltips: delay 450ms, gracia 180ms, mismo
// objetivo/hijos ignorados, tooltip dentro de la franja reservada
// (v0.15 toolbar una fila 40 / topbar 46 / sidebar) sin clip y sin tapar mensaje ni input.
//   node scripts/simulate-hover-toolbar.mjs
import assert from 'node:assert';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.join(path.dirname(fileURLToPath(import.meta.url)), '..');
const main = fs.readFileSync(path.join(root, 'src/main.ts'), 'utf8');
const css = fs.readFileSync(path.join(root, 'src/styles.css'), 'utf8');

// --- El código real trae la máquina de estados y la franja
assert.match(main, /const TIP_SHOW_DELAY_MS = 450;/);
assert.match(main, /const TIP_HIDE_GRACE_MS = 180;/);
assert.match(main, /if \(to && el\.contains\(to\)\) return;/);
assert.match(main, /closest<HTMLElement>\('\.tab-header,\.control-bar,\.hub-sidebar,\.hub-drawer/);
assert.match(main, /sendOverlay\(band \? null : \[left, top, tr\.width, tr\.height\]\);/);
assert.doesNotMatch(main, /setTimeout\(\(\) => show\(el\), 110\)/);
assert.match(css, /#hub-tooltip\.in-band\{/);
console.log('OK código: delay/gracia/hijos/franja en main.ts + in-band en styles.css');

// --- Espejo de la máquina de estados (reloj manual)
const SHOW = 450, GRACE = 180;
function makeTip() {
  let now = 0, timers = [], current = null, visible = null, overlay = [];
  const later = (ms, fn) => { const t = { at: now + ms, fn, dead: false }; timers.push(t); return t; };
  let showT = null, hideT = null;
  let overlaySent = false;
  const sendOverlay = (r) => { if (!r && !overlaySent) return; overlaySent = !!r; overlay.push(r); };
  const hideNow = () => { if (showT) showT.dead = true; if (hideT) hideT.dead = true; current = null; visible = null; sendOverlay(null); };
  const scheduleHide = () => { if (showT) showT.dead = true; if (hideT) hideT.dead = true; hideT = later(GRACE, hideNow); };
  const arm = (el, delay = SHOW) => {
    if (current === el) { if (hideT) hideT.dead = true; return; }
    current = el;
    if (showT) showT.dead = true; if (hideT) hideT.dead = true;
    visible = null; // cambio de objetivo sin overlay intermedio
    showT = later(delay, () => { if (current === el) { visible = el; sendOverlay(el.band ? null : [0, 0, 10, 10]); } });
  };
  return {
    over: (el) => { if (el) arm(el); },              // pointerover (null = zona sin tip)
    out: (el, insideSame) => { if (!el || el !== current || insideSame) return; scheduleHide(); },
    tick: (ms) => { now += ms; for (const t of timers.filter(t => !t.dead && t.at <= now)) { t.dead = true; t.fn(); } },
    get visible() { return visible?.id ?? null; },
    overlay,
  };
}
const btn = (id) => ({ id, band: true });

// 1) Pasar el mouse cruzando la toolbar rápido: nada aparece, cero overlay
{
  const t = makeTip();
  for (const b of ['back', 'fwd', 'reload', 'url', 'zoom'].map(btn)) { t.over(b); t.tick(60); t.out(b, false); }
  t.tick(1000);
  assert.equal(t.visible, null);
  assert.deepEqual(t.overlay, []);
  console.log('OK pasada rápida por la toolbar: sin tooltip, sin clip, sin flicker');
}
// 2) Detenerse en un botón: aparece una vez, tras el delay, sin clip (franja)
{
  const t = makeTip(); const b = btn('reload');
  t.over(b); t.tick(449); assert.equal(t.visible, null);
  t.tick(1); assert.equal(t.visible, 'reload');
  assert.deepEqual(t.overlay, []); // en franja: nunca recorta webview
  console.log('OK dwell 450ms: tooltip una vez, dentro de franja, webview intacto');
}
// 3) Cruzar hijos del mismo botón: no esconde ni re-dispara
{
  const t = makeTip(); const b = btn('zoom');
  t.over(b); t.tick(450); assert.equal(t.visible, 'zoom');
  t.out(b, true); t.over(b); t.out(b, true); t.tick(1000);
  assert.equal(t.visible, 'zoom');
  assert.equal(t.overlay.length, 0);
  console.log('OK hijos del mismo botón: estable, cero toggles');
}
// 4) Salir y volver dentro de la gracia: no parpadea
{
  const t = makeTip(); const b = btn('tabs');
  t.over(b); t.tick(450);
  t.out(b, false); t.tick(100); t.over(b); t.tick(1000);
  assert.equal(t.visible, 'tabs');
  assert.equal(t.overlay.length, 0);
  console.log('OK salir/volver <180ms: sin parpadeo');
}
// 5) Salir de verdad: esconde tras la gracia, un solo overlay null extra
{
  const t = makeTip(); const b = btn('close');
  t.over(b); t.tick(450); t.out(b, false); t.tick(179);
  assert.equal(t.visible, 'close');
  t.tick(1); assert.equal(t.visible, null);
  console.log('OK salida real: esconde tras gracia');
}
// 6) Botón a botón con tooltip visible: cambia una vez, sin overlay intermedio
{
  const t = makeTip(); const a = btn('a'), b = btn('b');
  t.over(a); t.tick(450); assert.equal(t.visible, 'a');
  t.out(a, false); t.over(b); t.tick(450);
  assert.equal(t.visible, 'b');
  assert.deepEqual(t.overlay, []); // sin clip/restaura entre botones
  console.log('OK botón→botón: un cambio, sin clip intermedio');
}
// 7) Geometría: tooltip en franja nunca toca chat (bajo header) ni input (sobre footer)
{
  const place = (bandTop, bandH, tipH) =>
    Math.max(bandTop + 2, Math.min(bandTop + bandH - tipH - 2, bandTop + (bandH - tipH) / 2));
  for (const [name, top, h, tipH] of [['toolbar 40', 100, 40, 36], ['toolbar tip alto', 100, 40, 90], ['topbar 46', 6, 46, 42], ['sidebar', 52, 900, 60]]) {
    const y = place(top, h, Math.min(tipH, h - 4)); // maxHeight = franja-4 en main.ts
    assert.ok(y >= top + 2 && y + Math.min(tipH, h - 4) <= top + h - 2, `${name} fuera de franja`);
  }
  console.log('OK geometría: toolbar/topbar/sidebar contienen el tooltip, chat libre');
}
console.log('simulate-hover-toolbar: TODO OK');
