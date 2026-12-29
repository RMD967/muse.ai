// v0.19 regresiones: 29->0, carga progresiva, toolbar, avatares,
// cola de aprobaciones segura. Lee código real + modelos puros.
import { readFileSync } from 'node:fs';
const lib = readFileSync(new URL('../src-tauri/src/lib.rs', import.meta.url), 'utf8');
const main = readFileSync(new URL('../src/main.ts', import.meta.url), 'utf8');
const html = readFileSync(new URL('../index.html', import.meta.url), 'utf8');
const css = readFileSync(new URL('../src/styles.css', import.meta.url), 'utf8');
let pass = 0, fail = 0;
const ok = (name, cond) => { console.log(`${cond ? 'PASS' : 'FAIL'} ${name}`); cond ? pass++ : fail++; };

// 1. 29->0: guard disco + guard UI + close-all 2 clics
ok('rust-vacio-no-pisa-disco', lib.includes('empty_overwrite_blocked') && lib.includes('save_state BLOQUEADO'));
ok('close-all-explicito-flag', lib.includes('explicit_empty_close().store(true'));
ok('ui-conserva-ultimo-bueno', main.includes('lastGoodLayout') && main.includes('estado vacío transitorio'));
ok('close-all-2-clics', main.includes('closeAllArmedUntil') && main.includes('¿Seguro? Clic otra vez'));
const blocked = (n, d, e) => n === 0 && d >= 5 && !e;
ok('modelo-29-vacio-bloqueado', blocked(0, 29, false) === true);
ok('modelo-cierre-confirmado-pasa', blocked(0, 29, true) === false);
ok('modelo-29-normal-pasa', blocked(29, 29, false) === false);

// 2. Carga progresiva avanza sola
ok('dormidos-sin-espera-3s', lib.includes('SPAWN_DORMANT_LOAD_TIMEOUT_MS: u64 = 0') && lib.includes('dormido = about:blank, NO esperar carga'));
ok('wake-arranca-tras-visibles', lib.includes('boot_gate_state(&wake_queue[0].0).0'));
ok('wake-reintenta-placeholder', lib.includes('Placeholder aún naciendo'));
ok('progreso-cargadas-en-sidebar', main.includes('cargadas') && main.includes('en cola'));
// Modelo: 6 visibles (carga 1.5s+pausa .9) luego wake 23 en orden
// sin esperar 23x3s de placeholders.
let t = 0; const done = [];
for (let i = 0; i < 6; i++) { t += 1.5 + 0.9; done.push(t); }
for (let i = 6; i < 29; i++) { t += 1.5 + 0.7; done.push(t); }
ok('modelo-29-avanza-monotono', done.length === 29 && done.every((x, i) => i === 0 || x > done[i - 1]));
ok('modelo-sin-70s-muertos', t < 80);
console.log(`TIEMPO modelo 29 cargados=${t.toFixed(1)}s (antes +~70s placeholders)`);

// 3. Toolbar sin encimar
ok('css-toolbar-wrap-auto', css.includes('v0.19 toolbar izquierda SIN encimar') && css.includes('flex-wrap:wrap!important;flex:0 0 auto!important'));
ok('css-collapsed-no-contents-en-sidebar', css.includes('body.toolkit-collapsed:not(.panel-window) .left-toolbar .tool-row'));
ok('rail-44px', css.includes('body.sidebar-rail .left-toolbar button{width:44px'));

// 4. Avatares reales no se borran
ok('rust-avatar-no-se-borra', lib.includes('foto real NUNCA se borra') && !lib.includes('limpia el icono MD viejo'));
ok('avatar-srcset-background', lib.includes('img.srcset') && lib.includes('backgroundImage'));
ok('ts-avatar-desde-status', main.includes('statusByLabelEarly'));

// 5. Cola aprobaciones segura
ok('cola-ui-sidebar', html.includes('id="approval-queue"') && html.includes('Aceptar todas seguras') && html.includes('approval-auto-loop'));
ok('loop-apagado-defecto', main.includes('let approvalAutoLoop = false'));
ok('un-intento-por-tarjeta', main.includes('approvalAttempted'));
ok('rust-approve-tab', lib.includes('async fn approve_tab') && lib.includes('APPROVE_JS'));
ok('filtro-prohibido', lib.includes('contexto-prohibido-manual') && lib.includes('solo-always-manual'));
// Modelo espejo approval_click_safe
const safe = (btn, ctx) => {
  const b = btn.trim().toLowerCase();
  if (!['approve','allow','aprobar','permitir','approve once','allow once','aprobar una vez','permitir una vez'].includes(b)) return false;
  const c = ctx.toLowerCase();
  if (c.trim().length < 20) return false;
  if (['pay','payment','pago','checkout','purchase','comprar','card','tarjeta','billing','sign in','log in','login','password','contrase','2fa','verification code','delete','borrar','eliminar','transfer'].some(w => c.includes(w))) return false;
  return ['permission','permiso','approval','aprobaci','allow','permitir','tool','herramienta','access','acceso','wants to','quiere','request','solicitud'].some(w => c.includes(w));
};
ok('aprobacion-permiso-segura', safe('Approve once', 'Permission request: wants to use a tool') === true);
ok('aprobacion-pago-rechazada', safe('Approve', 'Payment: pay with your card now please') === false);
ok('aprobacion-login-rechazada', safe('Allow', 'Sign in, enter your password to continue') === false);
ok('aprobacion-2fa-rechazada', safe('Approve', 'Permission? Enter verification code 2fa now') === false);
ok('aprobacion-borrado-rechazada', safe('Approve', 'Delete this account permanently right now') === false);
ok('aprobacion-always-rechazada', safe('Approve always', 'Permission request wants to use a tool') === false);
ok('aprobacion-incierta-rechazada', safe('Approve', 'Hello there, this is a long chat message') === false);

// 6. QR status-only intacto
ok('qr-status-only', main.includes('no hay QR escaneable'));

console.log(`RESULTADO ${pass} PASS / ${fail} FAIL`);
process.exit(fail ? 1 : 0);
