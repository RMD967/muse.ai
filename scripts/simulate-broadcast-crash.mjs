// Simulación del checkpoint de envío masivo reanudable (2026-12-26).
// Replica el formato broadcast-checkpoint.json y las transiciones de
// lib.rs (in_flight antes de enviar, next_index tras confirmar,
// resume_index salta in_flight sin confirmar) para poder correr sin
// cargo/Tauri: node scripts/simulate-broadcast-crash.mjs
// Los tests de producción viven en lib.rs (broadcast_tests) y corren
// en CI Mac/Windows; esto verifica la máquina de estados y el formato.
import assert from 'node:assert';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'musehub-ck-'));
const ckPath = path.join(dir, 'broadcast-checkpoint.json');

function save(ck) { // atómico tmp+rename, igual que Rust
  const tmp = ckPath.replace(/\.json$/, '.json.tmp');
  const fd = fs.openSync(tmp, 'w');
  fs.writeSync(fd, JSON.stringify(ck, null, 2));
  fs.fsyncSync(fd);
  fs.closeSync(fd);
  fs.renameSync(tmp, ckPath);
}
const load = () => JSON.parse(fs.readFileSync(ckPath, 'utf8'));
const resumeIndex = (ck) =>
  Math.min(ck.jobs.length, ck.in_flight == null ? ck.next_index : Math.max(ck.next_index, ck.in_flight + 1));

function newCheckpoint(total, startAt = 1) {
  return {
    version: 1, id: 'b-sim', window_label: 'main',
    jobs: Array.from({ length: total }, (_, i) => ({
      label: `tab-${i + 1}`, slot: i + 1, name: `Bot ${i + 1}`, message: 'hola',
    })),
    next_index: startAt - 1, in_flight: null, sent: 0, details: [],
    started_at: 1, updated_at: 1, delay_ms: 5000, status: 'running',
  };
}

// --- Caso Damian: crash tras confirmar el 9 de 25, reanuda en el 10
{
  const sentTo = [];
  let ck = newCheckpoint(25);
  save(ck);
  for (let i = 0; i < 9; i++) {           // hilo gota a gota
    ck.in_flight = i; save(ck);           // checkpoint antes
    sentTo.push(ck.jobs[i].label);        // drip_one ok
    ck.sent++; ck.details.push(`Pestaña ${i + 1}: ok:enviado`);
    ck.next_index = i + 1; ck.in_flight = null; save(ck); // confirmado
  }
  ck = null;                              // 💥 crash: memoria perdida
  const loaded = load();                  // reapertura: solo disco
  assert.equal(resumeIndex(loaded), 9, 'reanuda en el contenedor 10');
  assert.equal(loaded.jobs[resumeIndex(loaded)].label, 'tab-10');
  assert.equal(loaded.sent, 9);
  for (let i = resumeIndex(loaded); i < 25; i++) sentTo.push(loaded.jobs[i].label);
  assert.equal(sentTo.length, 25);
  assert.equal(new Set(sentTo).size, 25, 'sin duplicados 1-25');
  assert.ok(!fs.existsSync(ckPath.replace(/\.json$/, '.json.tmp')), 'sin tmp huérfano');
  console.log('OK crash tras el 9 -> reanuda en el 10, 25/25 sin duplicar');
}

// --- Crash DURANTE el 9 (in_flight sin confirmar): se salta, no duplica
{
  const ck = newCheckpoint(25);
  ck.next_index = 8; ck.sent = 8; ck.in_flight = 8; save(ck);
  const loaded = load();
  assert.equal(resumeIndex(loaded), 9, 'salta el 9 sin confirmar');
  console.log('OK crash durante el 9 -> reanuda en el 10 (9 saltado, anotado)');
}

// --- Selector empezar desde N
{
  const ck = newCheckpoint(25, 10);
  save(ck);
  assert.equal(resumeIndex(load()), 9, 'desde el 10 = índice 9');
  console.log('OK selector desde N=10');
}

console.log('SIMULACIÓN BASE OK');

// --- Extendido 2026-12-26: pausa/cancelar/escalonado/validación
{
  // Pausar entre el 9 y el 10: no avanza ni duplica al reanudar
  const ck = newCheckpoint(25); ck.next_index = 9; ck.sent = 9; save(ck);
  assert.equal(resumeIndex(load()), 9, 'pausa tras 9 reanuda en 10');
  // Cancelar: status cancelled no es resumable automático (Rust resumable
  // exige status != finished; cancelar deja checkpoint para reanudar manual)
  ck.status = 'cancelled'; save(ck);
  assert.equal(load().status, 'cancelled');
  // Escalonado: delay mínimo 1s, clamp 500..60000 ms en Rust
  const clamp = (ms) => Math.min(60000, Math.max(500, ms));
  assert.equal(clamp(0), 500); assert.equal(clamp(5000), 5000);
  // Desde N fuera de rango: Rust rechaza start_at>total (lib.rs 5143)
  const startOk = (n, total) => n >= 1 && n <= total;
  assert.equal(startOk(29, 28), false); assert.equal(startOk(10, 25), true);
  // Checkpoint corrupto in_flight enorme: saturating_add no panica, clampa a total
  const bad = newCheckpoint(25); bad.in_flight = Number.MAX_SAFE_INTEGER; save(bad);
  assert.equal(resumeIndex(load()), 25, 'in_flight corrupto clampa al total');
  console.log('OK pausa/cancelar/escalonado/desde-N/in_flight-corrupto');
}

fs.rmSync(dir, { recursive: true, force: true });
console.log('SIMULACIÓN OK');
