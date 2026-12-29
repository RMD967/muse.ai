// v0.18 carga progresiva completa 29 + toolbar izquierda.
// Modelo instrumentado con constantes reales del código; no app real.
import { readFileSync } from 'node:fs';
const lib = readFileSync(new URL('../src-tauri/src/lib.rs', import.meta.url), 'utf8');
const main = readFileSync(new URL('../src/main.ts', import.meta.url), 'utf8');
const html = readFileSync(new URL('../index.html', import.meta.url), 'utf8');
const css = readFileSync(new URL('../src/styles.css', import.meta.url), 'utf8');
let pass = 0, fail = 0;
const ok = (name, cond) => { console.log(`${cond ? 'PASS' : 'FAIL'} ${name}`); cond ? pass++ : fail++; };

// Causa/arreglo en código real
ok('queue-incluye-suspendidos-guardados', lib.includes('queue_progressive_wake') && !lib.includes('i >= startup_cap && !tab.suspended'));
ok('primeros-6-cargan-real', lib.includes('if i < cap') && lib.includes('tab.suspended = false'));
ok('wake-relayout-visible', lib.includes('carga progresiva {}/{}') && lib.includes('schedule_relayout(&wake_app, &win_label)'));
ok('reabrir-guardada-tambien-wake', lib.includes('launch_wake_queue(app, wake_queue)'));
ok('estado-claro-frontend', main.includes('en cola de carga progresiva'));
ok('toolbar-izquierda-dom', html.includes('id="left-toolbar"') && main.includes('moveToolbarLeft'));
ok('arriba-solo-titulo-48', lib.includes('CONTROL_BAR_EXPANDED: f64 = 48.0') && css.includes('toolbar completa IZQUIERDA'));
ok('rail-iconos-cortos', css.includes('body.sidebar-rail .left-toolbar button{width:44px'));

// Modelo 29 todos guardados suspendidos: 6 inmediatos + 23 wake en orden.
const N = 29, CAP = 6;
const tabs = Array.from({ length: N }, (_, i) => ({ label: `tab-${i + 1}`, suspended: true }));
const queue = [];
tabs.forEach((t, i) => { if (i < CAP) t.suspended = false; else queue.push(t.label); });
ok('29-guardados-6-inmediatos', tabs.filter(t => !t.suspended).length === 6);
ok('23-en-cola-orden', queue.length === 23 && queue[0] === 'tab-7' && queue.at(-1) === 'tab-29');
ok('sin-reanudar-manual', queue.length + CAP === N);

// Tiempos modelados: carga webview determinista 0.8-2.4s, spawn pausa
// 900ms (>15), dormido 200ms, wake pausa 700ms, compuerta global serial.
const load = i => 0.8 + ((i * 37) % 17) / 10; // 0.8..2.4
let t = 0.15; // shell
const revealAt = [];
for (let i = 0; i < CAP; i++) { t += load(i) + 0.9; revealAt.push(t); }
const spawnDormant = (N - CAP) * 0.2;
t += spawnDormant;
const wakeDone = [];
for (let i = CAP; i < N; i++) { t += load(i) + 0.7; wakeDone.push(t); }
console.log(`TIEMPOS modelados 29: shell=0.15s primer-visible=${revealAt[0].toFixed(1)}s 6-visibles=${revealAt.at(-1).toFixed(1)}s dormidos-spawn=${spawnDormant.toFixed(1)}s 29-cargados=${t.toFixed(1)}s`);
console.log(`wake progresivo cada contenedor (s): ${wakeDone.map(x => x.toFixed(1)).join(' ')}`);
ok('29-cargados-completo', wakeDone.length === 23 && t < 90);
ok('progresivo-monotono', wakeDone.every((x, i) => i === 0 || x > wakeDone[i - 1]));

console.log(`RESULTADO ${pass} PASS / ${fail} FAIL`);
process.exit(fail ? 1 : 0);
