// Simulación crash recovery 29 (2026-12-26): el modal "La app se
// cerró sin guardar" salía pero atrás ya cargaron 29 contenedores
// encimados. Replica la compuerta de lib.rs/main.ts/styles.css:
// selector ANTES de spawn, splash oculto, fondo sólido, modal
// centrado, nada carga mientras elige; elegir restaura staggered
// one by one con checkpoint existente; elegir otra ventana no
// carga la retenida; doble resolución no duplica.
//   node scripts/simulate-recovery29.mjs
import assert from 'node:assert';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.join(path.dirname(fileURLToPath(import.meta.url)), '..');
const lib = fs.readFileSync(path.join(root, 'src-tauri/src/lib.rs'), 'utf8');
const main = fs.readFileSync(path.join(root, 'src/main.ts'), 'utf8');
const css = fs.readFileSync(path.join(root, 'src/styles.css'), 'utf8');

// --- El código real trae la compuerta antes del spawn de arranque
const gateAt = lib.indexOf('let recovery_gate = recovery_gate_needed(&recovery);');
const spawnAt = lib.indexOf('spawn_tabs_staggered(app.handle(), &win.label, &win.tabs, win.index);', gateAt);
assert.ok(gateAt > 0 && spawnAt > gateAt, 'gate se decide antes del spawn de arranque');
assert.match(lib, /if recovery_gate \{\s*held\.push/, 'con gate el spawn queda retenido, no corre');
assert.match(lib, /let pending = pending_startup\(\)[\s\S]{0,300}?\.take\(\);/, 'pending se toma una sola vez');
assert.match(lib, /resolve_startup_recovery/, 'comando resolve registrado');
assert.ok(!main.includes("Esperar a que el splash termine"), 'frontend ya no espera al boot para el modal');
assert.match(main, /invoke\('resolve_startup_recovery', \{ choiceLabel \}\)/, 'elegir libera el spawn retenido');
assert.match(main, /if \(recoveryOpen\) \{ splash\.hidden = true/, 'splash oculto con selector abierto');
assert.match(css, /#recovery-dialog \{\s*z-index: 300; background: #191830;/, 'fondo sólido, sin cuadrícula atrás');
assert.match(css, /body\.recovery-open \.boot-splash \{ display: none !important; \}/, 'splash oculto CSS');
assert.match(css, /align-items: center; justify-content: center; padding: 16px;/, 'modal centrado');
console.log('OK código: gate antes de spawn, splash oculto, fondo sólido, modal centrado');

// --- Modelo de la compuerta (espejo recovery_gate_needed /
// recovery_choice_spawns_held / pending take / spawn checkpoint)
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const tabs29 = Array.from({ length: 29 }, (_, i) => `tab-${i + 1}`);

function makeHub({ unclean = true, warning = null } = {}) {
  const hub = {
    spawned: [], active: 0, maxConcurrent: 0, splashVisible: false,
    modalOpen: false, checkpoint: null, pending: null,
  };
  const recovery = { unclean_exit: unclean, warning, windows: [{ label: 'grupo-29', tabs: 29 }] };
  const gate = (recovery.unclean_exit || recovery.warning) && recovery.windows.length > 0;
  // setup: ventana de control nace, webviews NO si hay gate
  if (gate) {
    hub.pending = { restored_label: 'grupo-29', held: tabs29, wake_queue: tabs29.slice(12) };
    hub.modalOpen = true; hub.splashVisible = false; // fondo sólido, splash oculto
  } else {
    hub.spawnStaggered = () => spawnStaggered(hub, tabs29);
  }
  async function spawnStaggered(h, tabs) {
    h.splashVisible = true; // splash recién al restaurar
    h.checkpoint = { next_index: 0, in_flight: null, status: 'running' };
    for (const [i, label] of tabs.entries()) {
      h.checkpoint.in_flight = i; // checkpoint ANTES
      h.active++; h.maxConcurrent = Math.max(h.maxConcurrent, h.active);
      await sleep(2); // carga uno por uno
      h.spawned.push(label); h.active--;
      h.checkpoint.next_index = i + 1; h.checkpoint.in_flight = null; // DESPUÉS
      await sleep(1); // pausa staggered
    }
    h.checkpoint = null; h.splashVisible = false;
  }
  hub.resolve = async (choice) => {
    const pending = hub.pending; hub.pending = null; // take(): una vez
    hub.modalOpen = false;
    if (!pending) return 'ya-resuelto';
    const spawnsHeld = choice == null || choice === pending.restored_label;
    if (spawnsHeld) { await spawnStaggered(hub, pending.held); return pending.restored_label; }
    await spawnStaggered(hub, ['otra-1', 'otra-2']); // la elegida, no los 29
    return choice;
  };
  return hub;
}

// Caso Damian: crash, modal abierto, CERO cargados atrás mientras elige
{
  const hub = makeHub();
  await sleep(30); // tiempo eligiendo
  assert.equal(hub.modalOpen, true);
  assert.equal(hub.splashVisible, false, 'splash oculto mientras elige');
  assert.deepEqual(hub.spawned, [], 'ningún contenedor cargó atrás del modal');
  const r = await hub.resolve(null); // quedarse
  assert.equal(r, 'grupo-29');
  assert.deepEqual(hub.spawned, tabs29, '29 restaurados en orden, una vez cada uno');
  assert.equal(hub.maxConcurrent, 1, 'staggered one by one');
  assert.equal(hub.checkpoint, null, 'checkpoint borrado al completar');
  assert.equal(await hub.resolve(null), 'ya-resuelto', 'doble resolución no duplica');
  assert.equal(hub.spawned.length, 29);
  console.log('OK crash 29: 0 atrás eligiendo -> quedarse restaura 29 staggered con checkpoint');
}
// Elegir otra ventana: los 29 retenidos nunca cargan
{
  const hub = makeHub();
  assert.deepEqual(hub.spawned, []);
  assert.equal(await hub.resolve('grupo-10'), 'grupo-10');
  assert.deepEqual(hub.spawned, ['otra-1', 'otra-2'], 'solo la elegida; retenida dormida');
  console.log('OK elegir otra: retenida de 29 no carga');
}
// Arranque limpio sin aviso: sin compuerta ni modal
{
  const hub = makeHub({ unclean: false });
  assert.equal(hub.modalOpen, false);
  assert.equal(hub.pending, null);
  console.log('OK arranque limpio: sin gate, spawn normal');
}
console.log('SIMULACIÓN RECOVERY 29 OK');
