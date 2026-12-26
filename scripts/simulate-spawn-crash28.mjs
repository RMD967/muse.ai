// Simulación arranque conservador reanudable (2026-12-26): crash
// SOLO abriendo 28 contenedores, sin broadcast ni resize.
// Replica el formato spawn-checkpoint-<ventana>.json y las
// transiciones de lib.rs (checkpoint in_flight ANTES de abrir,
// next_index DESPUÉS de confirmar carga+pausa, sospechoso en
// cuarentena dormido, continúa en el siguiente, backfill de los
// confirmados en orden original, cola global de 1, espera de
// carga o timeout, pausa larga con compuerta tomada, last-op con
// el contenedor abriendo) para correr sin cargo/Tauri:
//   node scripts/simulate-spawn-crash28.mjs
// Tiempos escalados x0.01 (pausa real 3000ms -> 30ms, carga
// simulada 20ms, timeout real 10000ms -> 100ms). Los tests de
// producción viven en lib.rs y corren en CI Mac/Windows.
import assert from 'node:assert';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'musehub-spawn-'));
const ckPath = path.join(dir, 'spawn-checkpoint-main.json');
const lastOpPath = path.join(dir, 'last-op.txt');
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const PAUSE = 30; // real: spawn_pause_ms(28) = 3000
const DORMANT_PAUSE = 10; // real: 1000
const LOAD_TIMEOUT = 100; // real: 10000

function save(ck) { // atómico tmp+fsync+rename, igual que Rust
  const tmp = ckPath.replace(/\.json$/, '.json.tmp');
  const fd = fs.openSync(tmp, 'w');
  fs.writeSync(fd, JSON.stringify(ck, null, 2));
  fs.fsyncSync(fd);
  fs.closeSync(fd);
  fs.renameSync(tmp, ckPath);
}
const load = () => JSON.parse(fs.readFileSync(ckPath, 'utf8'));
const logLastOp = (op, label) =>
  fs.writeFileSync(lastOpPath, `${Date.now()} op=${op} contenedor=${label}\n`);

const tabs = Array.from({ length: 28 }, (_, i) => ({
  label: `tab-${i + 1}`, slot: i + 1, position: i + 1,
  profile: `perfil-1-${i + 1}`, // sesión estable ventana+slot
}));
const gridOrder = tabs.map((t) => t.label);

function newCheckpoint() {
  return {
    version: 1, id: 's-sim', window_label: 'main', window_index: 1,
    jobs: tabs.map(({ label, slot, position }) => ({ label, slot, position })),
    next_index: 0, in_flight: null, suspect: [], phase: 'opening',
    backfill: [], backfill_next: 0, opened: 0,
    started_at: 1, updated_at: 1, status: 'running',
  };
}
const matches = (ck, list) =>
  ck.window_label === 'main' && ck.jobs.length === list.length &&
  ck.jobs.every((j, i) => j.label === list[i].label && j.slot === list[i].slot);
// Espejo de spawn_plan() en lib.rs
function spawnPlan(ck) {
  if (!ck || ck.status === 'finished' || !ck.jobs.length)
    return { resume_index: 0, suspect_index: null, backfill: [], suspect_labels: [] };
  const suspect_labels = [...ck.suspect];
  const suspect_index = ck.in_flight != null && ck.in_flight < ck.jobs.length
    ? ck.in_flight : null;
  if (suspect_index != null && !suspect_labels.includes(ck.jobs[suspect_index].label))
    suspect_labels.push(ck.jobs[suspect_index].label);
  if (ck.phase === 'backfill') {
    return {
      resume_index: ck.jobs.length, suspect_index, suspect_labels,
      backfill: ck.jobs.map((_, i) => i)
        .filter((i) => !suspect_labels.includes(ck.jobs[i].label)),
    };
  }
  const resume_index = Math.min(ck.jobs.length,
    ck.in_flight == null ? ck.next_index : Math.max(ck.next_index, ck.in_flight + 1));
  return {
    resume_index, suspect_index, suspect_labels,
    backfill: Array.from({ length: Math.min(ck.next_index, ck.jobs.length) }, (_, i) => i)
      .filter((i) => !suspect_labels.includes(ck.jobs[i].label)),
  };
}

// Cola global: 1 operación pesada a la vez, pausa con compuerta tomada.
let active = 0, maxConcurrent = 0;
const events = [];
async function queued(op, tab, { dormant = false, loadMs = 20 } = {}) {
  active++; maxConcurrent = Math.max(maxConcurrent, active);
  logLastOp(op, tab.label);
  const t0 = Date.now();
  events.push({ op, label: tab.label, phase: 'start', t: t0 });
  // Espera carga terminada o timeout, sin mostrar/activar antes.
  await sleep(Math.min(loadMs, LOAD_TIMEOUT));
  const loaded = loadMs <= LOAD_TIMEOUT;
  await sleep(dormant ? DORMANT_PAUSE : PAUSE); // pausa larga, compuerta tomada
  events.push({ op, label: tab.label, phase: 'end', t: Date.now(), loaded });
  active--;
  return loaded;
}

// Apertura completa según plan; crashAt = índice donde "muere" el
// proceso abriendo (checkpoint in_flight ya en disco, sin confirmar).
async function boot({ crashAt = null, crashBackfillAt = null } = {}) {
  const existing = fs.existsSync(ckPath) ? load() : null;
  const plan = spawnPlan(existing && matches(existing, tabs) ? existing : null);
  const ck = existing && matches(existing, tabs) ? existing : newCheckpoint();
  ck.suspect = plan.suspect_labels; ck.phase = 'opening';
  ck.backfill = plan.backfill; ck.backfill_next = 0; ck.status = 'running';
  save(ck);
  const loadedNow = [], dormantNow = [];
  for (let i = 0; i < tabs.length; i++) {
    const dormant = i < plan.resume_index || plan.suspect_index === i;
    if (!dormant) { ck.in_flight = i; save(ck); } // checkpoint ANTES
    if (crashAt === i) { logLastOp('spawn', tabs[i].label); return { crashed: true, plan, loadedNow, dormantNow }; } // last-op antes de crear, como acquire_heavy
    await queued(dormant ? 'spawn-dormido' : 'spawn', tabs[i], { dormant });
    (dormant ? dormantNow : loadedNow).push(tabs[i].label);
    if (!dormant) { ck.next_index = i + 1; ck.in_flight = null; ck.opened++; save(ck); }
  }
  if (plan.backfill.length) {
    ck.phase = 'backfill'; ck.in_flight = null; save(ck);
    for (const [pos, i] of plan.backfill.entries()) {
      ck.in_flight = i; ck.backfill_next = pos; save(ck);
      if (crashBackfillAt === i) return { crashed: true, plan, loadedNow, dormantNow };
      await queued('spawn-backfill', tabs[i]);
      loadedNow.push(tabs[i].label);
      ck.in_flight = null; ck.backfill_next = pos + 1; ck.opened++; save(ck);
    }
  }
  fs.rmSync(ckPath, { force: true }); // tanda completa: checkpoint fuera
  return { crashed: false, plan, loadedNow, dormantNow };
}

// --- Caso Damian: crash abriendo el 14 de 28, reabrir continúa en 15
{
  events.length = 0; maxConcurrent = 0;
  const first = await boot({ crashAt: 13 });
  assert.equal(first.crashed, true);
  assert.deepEqual(first.loadedNow, gridOrder.slice(0, 13), '1-13 confirmados');
  const onDisk = load(); // solo disco sobrevive al crash
  assert.equal(onDisk.next_index, 13);
  assert.equal(onDisk.in_flight, 13, 'el 14 quedó abriendo sin confirmar');
  assert.match(fs.readFileSync(lastOpPath, 'utf8'), /op=spawn contenedor=tab-14/,
    'last-op dice el contenedor exacto abriendo');
  assert.ok(!fs.existsSync(ckPath.replace(/\.json$/, '.json.tmp')), 'sin tmp huérfano');

  const second = await boot();
  assert.equal(second.crashed, false);
  assert.equal(second.plan.resume_index, 14, 'continúa en el contenedor 15');
  assert.equal(second.plan.suspect_index, 13, 'el 14 en cuarentena dormido');
  assert.deepEqual(second.plan.backfill, [...Array(13).keys()], 'backfill 1-13 en orden');
  assert.deepEqual(second.dormantNow, gridOrder.slice(0, 14), '1-14 nacen dormidos');
  // Cargados en la reanudación: 15-28 y luego backfill 1-13, sin el 14,
  // cada uno exactamente una vez, orden de cuadrícula y perfiles intactos.
  assert.deepEqual(second.loadedNow, [...gridOrder.slice(14), ...gridOrder.slice(0, 13)]);
  assert.equal(new Set(second.loadedNow).size, 27);
  assert.ok(!second.loadedNow.includes('tab-14'), 'sospechoso no se carga este arranque');
  assert.deepEqual(tabs.map((t) => t.label), gridOrder, 'orden intacto');
  assert.deepEqual(tabs.map((t) => t.profile),
    tabs.map((_, i) => `perfil-1-${i + 1}`), 'sesiones/perfiles intactos');
  assert.ok(!fs.existsSync(ckPath), 'checkpoint borrado al completar');
  assert.equal(maxConcurrent, 1, 'cola global: nunca dos webviews a la vez');
  // Pausa real entre contenedores: fin de uno -> inicio del siguiente
  // incluye espera de carga + pausa (eventos start/end serializados).
  const starts = events.filter((e) => e.phase === 'start');
  for (let i = 1; i < starts.length; i++) {
    const prevEnd = events.filter((e) => e.phase === 'end')[i - 1];
    assert.ok(starts[i].t >= prevEnd.t, 'siguiente no empieza antes de que anterior terminó');
  }
  const spawnDur = events.filter((e) => e.op === 'spawn' && e.phase === 'end')
    .map((e, i) => e.t - events.filter((x) => x.op === 'spawn' && x.phase === 'start')[i].t);
  assert.ok(spawnDur.every((d) => d >= PAUSE), 'pausa larga tras carga en cada spawn');
  console.log('OK crash abriendo 14/28 -> reanuda 15, 14 cuarentena, backfill 1-13, orden/sesiones intactos');
}

// --- Crash en backfill despertando el 5: sospechosos se acumulan
{
  let ck = newCheckpoint();
  ck.phase = 'backfill'; ck.next_index = 28; ck.suspect = ['tab-14'];
  ck.backfill = [...Array(13).keys()]; ck.in_flight = 4; save(ck);
  const plan = spawnPlan(load());
  assert.equal(plan.resume_index, 28);
  assert.deepEqual(plan.suspect_labels, ['tab-14', 'tab-5']);
  assert.equal(plan.backfill.length, 26);
  assert.ok(!plan.backfill.includes(4) && !plan.backfill.includes(13));
  console.log('OK crash en backfill -> sospechosos 14+5, backfill 26 en orden');
}

// --- Tanda cambiada (reordenada) no reanuda: arranque fresco
{
  const ck = newCheckpoint(); ck.next_index = 13; ck.in_flight = 13; save(ck);
  const reordered = [...tabs]; [reordered[0], reordered[1]] = [reordered[1], reordered[0]];
  assert.equal(matches(load(), reordered), false);
  assert.equal(spawnPlan(null).resume_index, 0);
  console.log('OK tanda reordenada -> sin reanudación, arranque fresco');
}

// --- Timeout de carga: se sigue tras el timeout, no se traba
{
  const t0 = Date.now();
  const loaded = await queued('spawn', tabs[0], { loadMs: 10_000 });
  assert.equal(loaded, false);
  assert.ok(Date.now() - t0 < LOAD_TIMEOUT + PAUSE + 200, 'timeout acota la espera');
  console.log('OK timeout de carga -> continúa sin trabar la cola');
}

fs.rmSync(dir, { recursive: true, force: true });
console.log('SIMULACIÓN SPAWN 28 OK');
