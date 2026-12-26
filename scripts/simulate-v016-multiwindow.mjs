// Simulación bug v0.16 (2026-12-26): abrir múltiples ventanas y
// cerrar fuera de orden dejaba la última separada (7) tapando al
// grupo de 28/29: la última enfocada/cerrada pisaba la sesión
// (restore_last_window_only + mark_last_window en Focused).
// Fix: estado independiente por ventana/grupo (was_open propio),
// cerrar una solo apaga SU was_open (la última = salida, sesión
// preservada), restore merge de todas las was_open, recovery
// sugiere el grupo correcto por puntaje (tabs+nombrados) con
// conteo real total. Espejo de lib.rs:
// window_score / suggested_window_label / startup_window_labels /
// close_window_in_state / build_startup_recovery.
//   node scripts/simulate-v016-multiwindow.mjs
import assert from 'node:assert';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.join(path.dirname(fileURLToPath(import.meta.url)), '..');
const lib = fs.readFileSync(path.join(root, 'src-tauri/src/lib.rs'), 'utf8');
const main = fs.readFileSync(path.join(root, 'src/main.ts'), 'utf8');
const html = fs.readFileSync(path.join(root, 'index.html'), 'utf8');

// --- El código real trae el fix
assert.match(lib, /was_open: bool/, 'estado independiente por ventana');
assert.match(lib, /#\[serde\(default = "default_true"\)\]\s*\n\s*was_open/, 'estado viejo sin was_open = merge');
assert.match(lib, /fn close_window_in_state/, 'cierre por ventana independiente');
assert.match(lib, /WindowEvent::CloseRequested \{ \.\. \} => \{\s*\n\s*note_window_closed/, 'CloseRequested apaga solo su ventana');
assert.match(lib, /fn suggested_window_label/, 'recovery elige grupo correcto');
assert.match(lib, /win\.tabs\.len\(\) \+ win\.tabs\.iter\(\)\.filter\(\|t\| tab_is_named\(t\)\)\.count\(\)/, 'puntaje tabs+nombrados');
assert.match(lib, /total_tabs/, 'conteo real total en recovery');
assert.ok(!lib.includes('vec![state.last_window_label.clone()]'), 'restore ya no es solo la última');
assert.ok(!html.includes('restore-last-window'), 'sin ajuste solo-última-ventana');
assert.match(main, /Restaurar las \$\{openCount\} ventanas que estaban abiertas/, 'botón merge en recovery');
console.log('OK código: was_open por ventana, cierre independiente, merge, sin solo-última');

// --- Modelo espejo de lib.rs
const score = (w) => w.tabs + w.named;
const suggested = (state) =>
  state.windows.filter((w) => w.tabs > 0)
    .sort((a, b) => score(a) - score(b) || a.tabs - b.tabs || a.index - b.index)
    .at(-1)?.label ?? null;
function startupLabels(state) {
  let open = state.windows.filter((w) => w.was_open && w.tabs > 0);
  if (!open.length) open = state.windows.filter((w) => w.tabs > 0);
  if (!open.length) return ['main'];
  return [...open]
    .sort((a, b) => score(a) - score(b) || a.tabs - b.tabs || a.index - b.index)
    .map((w) => w.label); // última = sugerida/enfocada
}
function closeWindow(state, label, otherOpen) {
  if (/^(panel|popup|solo)-/.test(label)) return false;
  const others = otherOpen.filter((l) => l !== label && !/^(panel|popup|solo)-/.test(l));
  if (!others.length) return false; // última abierta = salir, sesión intacta
  const win = state.windows.find((w) => w.label === label);
  let changed = false;
  if (win?.was_open) { win.was_open = false; changed = true; }
  if (changed && state.last_window_label === label) {
    state.last_window_label = state.windows
      .filter((w) => w.was_open && w.tabs > 0)
      .sort((a, b) => score(a) - score(b) || a.tabs - b.tabs || a.index - b.index)
      .at(-1)?.label ?? '';
  }
  return changed;
}
const recovery = (state, restored) => ({
  suggested_label: suggested(state),
  total_tabs: state.windows.filter((w) => w.tabs > 0 || w.label === 'main')
    .reduce((n, w) => n + w.tabs, 0),
  windows: state.windows.map((w) => ({ label: w.label, tabs: w.tabs, was_open: w.was_open })),
  restored_label: restored,
});
const fresh = () => ({
  last_window_label: 'grupo-7', // la separada quedó enfocada al final
  windows: [
    { label: 'grupo-28', index: 28, tabs: 28, named: 28, was_open: true },
    { label: 'grupo-7', index: 7, tabs: 7, named: 7, was_open: true },
    { label: 'grupo-3', index: 3, tabs: 3, named: 0, was_open: true },
  ],
});

// Caso Damian sin cerrar nada (crash/salida): merge de las 3,
// enfoca A28, nunca muestra solo 7.
{
  const state = fresh();
  const labels = startupLabels(state);
  assert.deepEqual([...labels].sort(), ['grupo-28', 'grupo-3', 'grupo-7'], 'merge todas');
  assert.equal(labels.at(-1), 'grupo-28', 'enfocada la de 28, no la separada de 7');
  const rec = recovery(state, labels.at(-1));
  assert.equal(rec.suggested_label, 'grupo-28');
  assert.equal(rec.total_tabs, 38, 'conteo real total');
  console.log('OK merge A28+B7+C3: reabren las 3, enfoca 28, total real 38');
}

// 29 también gana; 25 nombrados ganan a 26 sin nombre (2026-12-23).
{
  const state = fresh();
  state.windows[0].tabs = 29; state.windows[0].named = 29;
  assert.equal(suggested(state), 'grupo-28');
  assert.equal(startupLabels(state).at(-1), 'grupo-28');
  const old = { last_window_label: 'grupo-13', windows: [
    { label: 'grupo-13', index: 13, tabs: 26, named: 0, was_open: true },
    { label: 'grupo-10', index: 10, tabs: 25, named: 25, was_open: true },
  ] };
  assert.equal(suggested(old), 'grupo-10', 'bots nombrados sobre soporte sin nombre');
  console.log('OK recovery: 29 > 7 separada; 25 nombrados > 26 sin nombre');
}

// Cerrar B, C, A (distinto orden al de apertura): reabre A, 28 intactos.
{
  const state = fresh();
  assert.equal(closeWindow(state, 'grupo-7', ['grupo-28', 'grupo-3']), true);
  assert.deepEqual(state.windows.map((w) => w.tabs), [28, 7, 3], 'cerrar B no pisa A/C');
  assert.equal(closeWindow(state, 'grupo-3', ['grupo-28']), true);
  assert.deepEqual(state.windows.map((w) => w.tabs), [28, 7, 3], 'cerrar C no pisa A/B');
  assert.equal(closeWindow(state, 'grupo-28', []), false, 'última = salida, sesión preservada');
  assert.deepEqual(startupLabels(state), ['grupo-28'], 'reabre A, no muestra 7');
  assert.equal(state.windows[0].tabs, 28, '28 intactos');
  console.log('OK cerrar B7 -> C3 -> A28: reabre A con 28 intactos');
}

// Las 6 permutaciones de cierre: ninguna pierde tabs; recovery
// siempre sugiere A28 con total 38; la sesión reabierta es la
// última que quedaba, intacta.
{
  const perms = [
    ['grupo-7', 'grupo-3', 'grupo-28'], ['grupo-7', 'grupo-28', 'grupo-3'],
    ['grupo-3', 'grupo-7', 'grupo-28'], ['grupo-3', 'grupo-28', 'grupo-7'],
    ['grupo-28', 'grupo-7', 'grupo-3'], ['grupo-28', 'grupo-3', 'grupo-7'],
  ];
  for (const order of perms) {
    const state = fresh();
    let open = ['grupo-28', 'grupo-7', 'grupo-3'];
    for (const label of order) {
      closeWindow(state, label, open.filter((l) => l !== label));
      open = open.filter((l) => l !== label);
      assert.deepEqual(state.windows.map((w) => w.tabs), [28, 7, 3],
        `orden ${order} cerrando ${label}: nadie se pisa/borra`);
    }
    const labels = startupLabels(state);
    assert.deepEqual(labels, [order[2]], `orden ${order}: sesión = última que quedaba`);
    const rec = recovery(state, labels[0]);
    assert.equal(rec.suggested_label, 'grupo-28', `orden ${order}: recovery sugiere 28`);
    assert.equal(rec.total_tabs, 38);
    assert.equal(rec.windows.find((w) => w.label === 'grupo-28').tabs, 28, '28 intactos en recovery');
  }
  console.log('OK 6 permutaciones de cierre: tabs intactos, recovery sugiere 28, total 38');
}
console.log('SIMULACIÓN V0.16 MULTIVENTANA OK');
