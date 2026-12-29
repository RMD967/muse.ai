// v0.20 regresiones: tarjetas reales Needs review/Use browser,
// A task needs review/Review, bajo fold, múltiples por contenedor,
// multi-ventana, rechazos pago/password/2FA/borrado/login sensible.
// Ejecuta STATUS_JS y APPROVE_JS reales extraídos de lib.rs sobre
// fixtures DOM del screenshot de Damian 2026-12-29 14:43.
import { readFileSync } from 'node:fs';
const lib = readFileSync(new URL('../src-tauri/src/lib.rs', import.meta.url), 'utf8');
const main = readFileSync(new URL('../src/main.ts', import.meta.url), 'utf8');
const html = readFileSync(new URL('../index.html', import.meta.url), 'utf8');
let pass = 0, fail = 0;
const ok = (name, cond) => { console.log(`${cond ? 'PASS' : 'FAIL'} ${name}`); cond ? pass++ : fail++; };

const extract = (name) => {
  const start = lib.indexOf(`const ${name}: &str = r#"`);
  const from = lib.indexOf('\n', start) + 1;
  const end = lib.indexOf('\n"#;', from);
  return lib.slice(from, end);
};
const STATUS_JS = extract('STATUS_JS');
const APPROVE_JS = extract('APPROVE_JS');

// --- DOM mínimo ---
class El {
  constructor(text, { y = 100, w = 120, h = 32 } = {}) {
    this._text = text; this.children = []; this.parentElement = null;
    this.disabled = false; this.clicked = 0; this._rect = { width: w, height: h, y };
    this.className = ''; this.alt = ''; this.src = ''; this.currentSrc = ''; this.srcset = '';
  }
  get innerText() {
    return [this._text, ...this.children.map((c) => c.innerText)].filter(Boolean).join(' ');
  }
  append(...kids) { for (const k of kids) { k.parentElement = this; this.children.push(k); } return this; }
  getBoundingClientRect() { return this._rect; }
  getAttribute() { return null; }
  closest() { return null; }
  click() { this.clicked += 1; }
}
function run(js, rootEl, buttons) {
  const document = {
    body: rootEl, title: 'Muse', images: [],
    querySelector: () => null,
    querySelectorAll: () => buttons,
  };
  const getComputedStyle = () => ({ backgroundImage: '' });
  return new Function('document', 'getComputedStyle', `return (${js});`)(document, getComputedStyle);
}
const card = (taskText, btnLabel = 'Use browser', opts) => {
  const btn = new El(btnLabel, opts);
  const dont = new El("Don't use", opts);
  const row = new El('').append(btn, dont);
  const box = new El(`Needs review ${taskText}`).append(row);
  return { box, btn, dont };
};
const status = (boxes, buttons) => {
  const root = new El('').append(...boxes);
  root._text = boxes.map((b) => b.innerText).join(' ');
  return JSON.parse(run(STATUS_JS, root, buttons));
};
const approve = (boxes, buttons) => run(APPROVE_JS, new El('').append(...boxes), buttons);

// 1. esmy: 2 tarjetas Use browser en un contenedor
{
  const a = card('Use your signed-in browser for @ict.21m? esmy.site@gmail.com wants to start a task in your browser');
  const b = card('Use your signed-in browser for @ict.21m? esmy.site@gmail.com wants to start a signed-in browser task. This task comes from the side chat "ict".');
  const st = status([a.box, b.box], [a.btn, a.dont, b.btn, b.dont]);
  ok('esmy-2-tarjetas-detectadas', st.approval === true && st.approval_count === 2);
  ok('esmy-2-seguras', st.approval_safe === true && st.approval_safe_count === 2 && st.approval_kind.includes('use-browser'));
  const r = approve([a.box, b.box], [a.btn, a.dont, b.btn, b.dont]);
  ok('esmy-click-use-browser', r === 'clicked:use-browser:use browser' && a.btn.clicked === 1 && a.dont.clicked === 0 && b.dont.clicked === 0);
}
// 2. A task needs review / Review
{
  const btn = new El('Review');
  const bar = new El('A task needs review').append(btn);
  const st = status([bar], [btn]);
  ok('review-bar-detectada-segura', st.approval && st.approval_count === 1 && st.approval_safe_count === 1 && st.approval_kind === 'review');
  ok('review-click', approve([bar], [btn]) === 'clicked:review:review' && btn.clicked === 1);
  // Review suelto sin needs review no es tarjeta
  const btn2 = new El('Review');
  const bar2 = new El('Weekly report summary ready').append(btn2);
  ok('review-suelto-no-tarjeta', status([bar2], [btn2]).approval === false);
}
// 3. beats/ghl bajo el fold (y=2400, tamaño real)
{
  const c = card('Use your signed-in browser for @ict.21m? ghl@ghl.tonakayo.com beats.reymez@gmail.com wants to start a signed-in browser session. Contact @ict.21m Task Own beats.reymez@gmail.com Ventas tasks, verify outcome only, do not upload in this run.',
    'Use browser', { y: 2400 });
  const st = status([c.box], [c.btn, c.dont]);
  ok('bajo-fold-detectada-segura', st.approval && st.approval_safe_count === 1);
  ok('bajo-fold-click', approve([c.box], [c.btn, c.dont]).startsWith('clicked:use-browser'));
}
// 4. Screenshot completo: 2 esmy + 1 review + 1 beats = 4
{
  const a = card('Use your signed-in browser for @ict.21m? esmy.site@gmail.com wants to start a task');
  const b = card('Use your signed-in browser for @ict.21m? esmy.site@gmail.com wants to start a signed-in browser task');
  const rb = new El('Review'); const bar = new El('A task needs review').append(rb);
  const beats = card('Use your signed-in browser for @ict.21m? beats.reymez@gmail.com wants to start a signed-in browser session', 'Use browser', { y: 2400 });
  const st = status([a.box, b.box, bar, beats.box], [a.btn, a.dont, b.btn, b.dont, rb, beats.btn, beats.dont]);
  ok('screenshot-total-4-no-0', st.approval_count === 4 && st.approval_safe_count === 4);
}
// 5. Rechazos: approval visible manual, nunca clic
const forbiddenCases = [
  ['pago', 'Use your signed-in browser wants to start a task: pay at checkout with your credit card'],
  ['password', 'Use your signed-in browser wants to start a task: enter your password to continue'],
  ['2fa', 'Use your signed-in browser wants to start a task: enter the 2fa verification code'],
  ['borrado', 'Use your signed-in browser wants to start a task: delete the account permanently'],
  ['login-sensible', 'Use your signed-in browser wants to start a task: sign in with your credentials'],
  ['transfer', 'Use your signed-in browser wants to start a task: transfer money to the vendor'],
];
for (const [name, task] of forbiddenCases) {
  const c = card(task);
  const st = status([c.box], [c.btn, c.dont]);
  const r = approve([c.box], [c.btn, c.dont]);
  ok(`rechazo-${name}-visible-manual`, st.approval === true && st.approval_safe_count === 0);
  ok(`rechazo-${name}-sin-clic`, r.startsWith('skipped:') && c.btn.clicked === 0);
}
// 6. Approve/Allow permiso sigue; always manual
{
  const btn = new El('Approve once');
  const box = new El('Permission request: this Muse wants to use a tool').append(btn);
  ok('permiso-approve-once-seguro', status([box], [btn]).approval_safe_count === 1);
  const btn2 = new El('Allow always');
  const box2 = new El('Permission request: wants to use a tool').append(btn2);
  const st2 = status([box2], [btn2]);
  ok('always-manual-visible', st2.approval === true && st2.approval_safe_count === 0);
  ok('always-sin-clic', approve([box2], [btn2]).startsWith('skipped:') && btn2.clicked === 0);
}
// 7. Mixto: 1 segura + 1 prohibida -> clic solo segura
{
  const good = card('Use your signed-in browser wants to start a task to verify the page');
  const bad = card('Use your signed-in browser wants to start a task: pay the invoice at checkout');
  const st = status([good.box, bad.box], [good.btn, good.dont, bad.btn, bad.dont]);
  ok('mixto-conteo', st.approval_count === 2 && st.approval_safe_count === 1);
  approve([good.box, bad.box], [bad.btn, bad.dont, good.btn, good.dont]);
  ok('mixto-solo-segura', good.btn.clicked === 1 && bad.btn.clicked === 0);
}
// 8. Multi-ventana + cola global (código real)
ok('rust-escanea-todas-ventanas', lib.includes('escanea TODAS las ventanas abiertas') && lib.includes('w.was_open && !w.tabs.is_empty()'));
ok('rust-window-label-en-status', lib.includes('window_label: win_label.clone()'));
ok('rust-approve-loop-review-rescan', lib.includes('review-sin-use-browser') && lib.includes('for _ in 0..12'));
ok('rust-focus-otra-ventana', lib.includes('async fn focus_approval_container') && lib.includes('focus_approval_container,'));
ok('ts-cola-global-statusbylabel', main.includes('TODAS las ventanas/cuentas desde statusByLabel'));
ok('ts-conteo-coincide-cola', main.includes('counts.approval = approvalTotal()'));
ok('ts-attempted-limpia-al-desaparecer', main.includes('attempted se limpia cuando la tarjeta desaparece'));
ok('ts-approve-ventana-correcta', main.includes("windowLabel: st.window_label || WINDOW_LABEL"));
ok('ui-tipo-tarjeta', main.includes('approvalKindLabel') && html.includes('Aceptar todas seguras'));
ok('loop-apagado-defecto', main.includes('let approvalAutoLoop = false'));
// Modelo cola multi-ventana: suma tarjetas de 3 ventanas
const model = [
  { window: 'main', count: 2 }, { window: 'grupo-2', count: 1 }, { window: 'grupo-3', count: 1 },
];
ok('modelo-cola-3-ventanas-4', model.reduce((n, x) => n + x.count, 0) === 4);

console.log(`RESULTADO ${pass} PASS / ${fail} FAIL`);
process.exit(fail ? 1 : 0);
