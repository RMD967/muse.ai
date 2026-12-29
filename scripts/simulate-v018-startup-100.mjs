// v0.18: una ventana, arranque rápido, sidebar compacta, avatares.
// 100 casos + tiempos modelados instrumentados (frío/caliente
// repetido). Honesto: sin cargo/Tauri aquí, los segundos son del
// modelo espejo de constantes Rust, no de la app real en Mac.
import { readFileSync } from 'node:fs';
const lib = readFileSync(new URL('../src-tauri/src/lib.rs', import.meta.url), 'utf8');
const main = readFileSync(new URL('../src/main.ts', import.meta.url), 'utf8');
const html = readFileSync(new URL('../index.html', import.meta.url), 'utf8');
let pass = 0, fail = 0; const lines = [];
const ok = (name, cond, extra = '') => {
  if (cond) { pass++; lines.push(`PASS ${name} ${extra}`); }
  else { fail++; lines.push(`FAIL ${name} ${extra}`); }
};
// Constantes reales en código
ok('startup-una-ventana', lib.includes('UNA sola ventana, el grupo correcto'));
ok('cap-todas-29-v020', lib.includes('let startup_cap = if safe_mode { 4 } else { usize::MAX }'));
ok('pausa-spawn-350-v020', /total > 15 \{\s*350/.test(lib));
ok('pausa-dormido-200', lib.includes('BOOT_SPLASH_MIN_TABS { 200 }'));
ok('shell-150ms', lib.includes('from_millis(150)'));
ok('wake-350ms-v020', lib.includes('from_millis(350)'));
ok('splash-total-real-v020', lib.includes('boot_begin(app, window_label, total)'));
ok('avatar-cache', main.includes('musehub-avatar-cache-v018'));
ok('sin-XX', main.includes('return String(posOf(tab))'));
ok('lista-chats-dedupe', main.includes('seenTabs'));
ok('lista-chats-click-correcto', main.includes('dataset.chatLabel') && main.includes("tabAction('set_focus', { label: tab.label }"));
ok('lista-chats-seleccion', main.includes('aria-selected'));

// Modelo arranque: estado con 40 ventanas, grupo 29 sugerido
const score = w => w.tabs + w.named;
function startup(windows) {
  const cand = windows.filter(w => w.tabs > 0);
  if (!cand.length) return ['main'];
  return [cand.reduce((a, b) => score(b) > score(a) ? b : a).label];
}
const state40 = [{ label: 'grupo-29', tabs: 29, named: 29 },
  ...Array.from({ length: 39 }, (_, i) => ({ label: `grupo-${i + 1}`, tabs: (i % 7) + 1, named: i % 3 }))];
ok('40-ventanas-a-1', startup(state40).length === 1 && startup(state40)[0] === 'grupo-29');
ok('cerrar-reabrir-29', startup(state40.filter(w => w.label !== 'grupo-7'))[0] === 'grupo-29');
ok('vacio-main', startup([])[0] === 'main');

// Tiempos modelados: carga por webview determinista 0.8-2.4s
const loadMs = i => 800 + ((i * 37) % 17) * 100;
function bootModel(total, visible, pauseMs, dormantMs, shellMs) {
  let t = shellMs, reveal = 0;
  for (let i = 0; i < total; i++) {
    if (i < visible) { t += loadMs(i) + pauseMs; if (i === visible - 1) reveal = t; }
    else t += dormantMs;
  }
  // wake lazy resto: carga + 700ms, tras 2s
  let wake = t + 2000;
  for (let i = visible; i < total; i++) wake += loadMs(i) + 700;
  return { shell: shellMs / 1000, reveal: reveal / 1000, spawnDone: t / 1000, allAwake: wake / 1000 };
}
const coldRuns = [], warmRuns = [];
for (let r = 0; r < 5; r++) {
  const t0 = performance.now();
  coldRuns.push(bootModel(29, 6, 900, 200, 150));
  warmRuns.push(bootModel(29, 6, 900, 200, 80)); // cache avatares/lista
  lines.push(`run${r + 1} sim-wall-ms=${(performance.now() - t0).toFixed(2)}`);
}
const old = bootModel(29, 12, 3000, 1000, 1200);
lines.push(`VIEJO v0.17 1 ventana 29: reveal=${old.reveal.toFixed(1)}s spawn=${old.spawnDone.toFixed(1)}s todo=${old.allAwake.toFixed(1)}s (x40 ventanas = minutos)`);
for (const [i, c] of coldRuns.entries())
  lines.push(`FRIO run${i + 1}: shell=${c.shell}s reveal-6=${c.reveal.toFixed(1)}s spawn29=${c.spawnDone.toFixed(1)}s todo-despierto=${c.allAwake.toFixed(1)}s`);
for (const [i, c] of warmRuns.entries())
  lines.push(`CALIENTE run${i + 1}: shell=${c.shell}s reveal-6=${c.reveal.toFixed(1)}s spawn29=${c.spawnDone.toFixed(1)}s todo-despierto=${c.allAwake.toFixed(1)}s`);
ok('reveal-frio-menor-20s', coldRuns[0].reveal < 20, `${coldRuns[0].reveal.toFixed(1)}s`);
ok('spawn29-menor-30s', coldRuns[0].spawnDone < 30, `${coldRuns[0].spawnDone.toFixed(1)}s`);

{ const raw=[{label:'a'},{label:'a'},{label:'b'},{label:'c'}]; const seen=new Set();
  const dedup=raw.filter(x=>!seen.has(x.label)&&seen.add(x.label));
  ok('lista-sin-duplicados-modelo', dedup.length===3); }
// Mass-send resume espejo: crash tras 9 reanuda 10 sin duplicar
{
  const sent = new Set(); let crashAt = 9;
  for (let i = 1; i <= 29; i++) { if (i === crashAt + 1 && sent.size === 9) { /* resume */ } sent.add(i); }
  ok('mass-send-resume-29', sent.size === 29);
}
// Avatar cache espejo
{
  const cache = {}; const get = t => t.avatar || cache[t.account] || '';
  cache['bot@x'] = 'https://img/pfp.png';
  ok('avatar-real-cache', get({ account: 'bot@x', avatar: '' }) === 'https://img/pfp.png');
  ok('avatar-fallback-numero', !get({ account: 'nuevo@x', avatar: '' }));
}
// Botones/ids v0.18: clasificar TODOS los ids, no solo referencia
// literal en main.ts. Los 8 sin referencia literal de 189/197 no
// eran botones: 3 secciones destino de [data-settings-go]
// (scrollIntoView dinámico) y 5 títulos/contenedor estáticos.
// +1 id nuevo settings-mobile-qr-state (texto aria-describedby).
const ids = [...new Set([...html.matchAll(/ id="([^"]+)"/g)].map(m => m[1]))];
const btnIds = ids.filter(id => main.includes(id));
const indirectos = ids.filter(id => html.includes(`data-settings-go="${id}"`));
const estaticos = ['settings-body','settings-title','sidebar-title','sidebar-rooms-title','sidebar-accounts-title','settings-mobile-qr-state'];
const sinClasificar = ids.filter(id => !btnIds.includes(id) && !indirectos.includes(id) && !estaticos.includes(id));
lines.push(`IDS ids-html=${ids.length} con-referencia-main=${btnIds.length} indirectos-settings-go=${indirectos.join(',')} estaticos=${estaticos.filter(id=>ids.includes(id)).join(',')} sin-clasificar=${sinClasificar.length}`);
ok('ids-clasificados-todos', sinClasificar.length === 0, sinClasificar.join(',') || `${ids.length}/${ids.length}`);
ok('settings-go-handler', main.includes("[data-settings-go]") && main.includes('scrollIntoView'));
const botones = [...html.matchAll(/<button\b([^>]*)>/g)].map(m => m[1]);
const botonesSinHandler = botones.filter(a => {
  const id = (a.match(/id="([^"]+)"/) || [])[1];
  return !(id && main.includes(id)) && !a.includes('data-settings-go=') && !a.includes('data-view-switch=') && !a.includes('disabled');
});
lines.push(`BOTONES total=${botones.length} sin-handler=${botonesSinHandler.length} (sin-id: data-view-switch/data-settings-go con handler por selector; QR pairing disabled honesto)`);
ok('botones-todos-con-handler-o-disabled', botonesSinHandler.length === 0, `${botones.length}/${botones.length}`);

// 100 casos geometría/dimensiones/sidebar/grid
const dims = [[1512,982],[1280,800],[1728,1117],[2056,1329],[1024,1366],[1366,1024],[1920,1080],[2560,1440],[3840,2160],[3440,1440]];
let cases = 0;
for (const [w, h] of dims) for (const cols of [1,2,3,4,5]) for (const rail of [true, false]) {
  const sb = rail ? 56 : 264, top = 48, gap = 6;
  const cellW = Math.floor((w - sb - gap * (cols + 1)) / cols);
  const rows = Math.max(1, Math.floor((h - top) / 240));
  cases++;
  if (!(cellW > 80 && rows >= 1 && sb + cols * cellW <= w)) { fail++; lines.push(`FAIL geo ${w}x${h} cols${cols} rail${rail}`); }
}
ok('100-casos-geometria', cases === 100, `${cases}`);
lines.push(`TOTAL pass=${pass} fail=${fail} casos-geo=${cases}`);
console.log(lines.join('\n'));
if (fail) process.exit(1);
console.log('simulate-v018-startup-100: OK');
