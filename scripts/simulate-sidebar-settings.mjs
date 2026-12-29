// Simulación sidebar + settings estilo BotArk (patrones MIT,
// reimplementado): drawer overlay con recorte set_html_overlay /
// avoid_overlay de lib.rs, un panel a la vez, estados
// idle/trabajando/aprobación/suspendido, tema claro sand/oscuro,
// Mobile PWA QR honesto (sin pairing falso) y aprobación solo
// detectada (sin allow-all, nunca pagos/logins).
//   node scripts/simulate-sidebar-settings.mjs
import assert from 'node:assert';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = path.join(path.dirname(fileURLToPath(import.meta.url)), '..');
const main = fs.readFileSync(path.join(root, 'src/main.ts'), 'utf8');
const css = fs.readFileSync(path.join(root, 'src/styles.css'), 'utf8');
const html = fs.readFileSync(path.join(root, 'index.html'), 'utf8');
const lib = fs.readFileSync(path.join(root, 'src-tauri/src/lib.rs'), 'utf8');

// --- Código real: drawers, recorte, un panel a la vez
assert.match(html, /id="hub-sidebar"/);
assert.match(html, /id="hub-settings"/);
assert.match(html, /id="quick-sidebar"/);
assert.match(html, /id="quick-settings"/);
for (const section of ['Cuentas', 'Apariencia', 'Broadcast', 'Mobile', 'Acerca']) {
  assert.ok(html.includes(section), `sección Settings ${section}`);
}
assert.match(main, /invoke\('set_html_overlay', \{\s*windowLabel: WINDOW_LABEL,\s*rect: \[r\.left, r\.top, r\.width, r\.height\]/);
assert.match(main, /sb\.hidden = false; \/\/ v0\.17 siempre pegada/); assert.match(main, /st\.hidden = !settingsOpen/);
assert.match(main, /let sidebarMode: 'open' \| 'rail'/); // v0.15 sidebar visible por defecto
assert.match(main, /musehub-sidebar-mode/);
assert.match(main, /syncDrawer\(\); \/\/ v0\.15 sidebar visible/);
assert.match(main, /if \(band\) syncDrawerOverlay\(\);/); // tooltip no borra el recorte
assert.match(main, /sendOverlay\(null\); syncDrawerOverlay\(\);/);
assert.match(css, /\.hub-sidebar\{left:0\}/);
assert.match(css, /\.hub-settings\{right:0/);
assert.match(css, /body\.hub-light\{background:#f3ead9/); // claro sand
assert.match(css, /#a259ff/i);
console.log('OK código: sidebar/settings overlay, recorte, sand + #A259FF');

// --- PWA QR honesto v0.18: SIN placeholder decorativo ni QR falso.
// Pairing no existe: no se muestra código y el botón queda
// deshabilitado con la explicación exacta enlazada.
assert.match(html, /pairing todavía no existe en esta base/);
assert.match(html, /no se muestra ningún QR: no hay código escaneable ni se empareja ningún teléfono/);
assert.doesNotMatch(html, /pwa-qr-placeholder/);
assert.doesNotMatch(css, /pwa-qr-placeholder/);
assert.doesNotMatch(html, /<span>QR<\/span>/);
assert.match(html, /<button type="button" disabled aria-describedby="settings-mobile-qr-state"[^>]*>Generar QR de pairing \(no disponible\)<\/button>/);
assert.match(html, /id="settings-mobile-ping"/, 'QR status-only: botón ping');
assert.match(html, /Status-only: sin servidor de pairing/, 'QR status-only: estado sin cuentas');
assert.match(main, /settings-mobile-ping/, 'QR status-only: handler ping');
assert.doesNotMatch(main, /settings-mobile-ping[\s\S]{0,400}tabs\.length/, 'ping sin cuentas');
assert.match(html, /Agregar a pantalla de inicio/);
assert.match(html, /sin caducidad hasta revocarlo/);
assert.match(html, /BotArk \(licencia MIT\)/); // crédito
assert.match(html, /sin copiar su código/);
console.log('OK PWA v0.18: sin placeholder/QR falso, botón deshabilitado honesto + crédito MIT BotArk');

// --- Espejo avoid_overlay (lib.rs): el drawer recorta, no tapa
function avoidOverlay(rect, overlay) {
  const [x, y, w, h] = rect;
  if (!overlay) return rect;
  const [ox, oy, ow, oh] = overlay;
  const [r, b, orr, ob] = [x + w, y + h, ox + ow, oy + oh];
  if (orr <= x || ox >= r || ob <= y || oy >= b) return rect;
  const candidates = [
    [x, y, w, oy - y], [x, ob, w, b - ob],
    [x, y, ox - x, h], [orr, y, r - orr, h],
  ].filter((c) => c[2] >= 8 && c[3] >= 8);
  return candidates.sort((a, c) => c[2] * c[3] - a[2] * a[3])[0] ?? null;
}
const intersects = (a, b) => a && b && a[0] < b[0] + b[2] && b[0] < a[0] + a[2] && a[1] < b[1] + b[3] && b[1] < a[1] + a[3];
// Ventana 1600x1000, barra 92, grid 3 columnas de ~525
const cells = [0, 1, 2].map((i) => [267 + i * 444, 51, 438, 600]);
const sidebar = [0, 0, 264, 1000];
const settings = [1180, 48, 420, 952];
for (const cell of cells) {
  const clipped = avoidOverlay(cell, sidebar);
  assert.ok(!intersects(clipped, sidebar), 'sidebar nunca tapada ni tapando chat');
  const clippedR = avoidOverlay(cell, settings);
  assert.ok(!intersects(clippedR, settings), 'settings nunca tapado ni tapando chat');
  assert.deepEqual(avoidOverlay(cell, null), cell, 'sin overlay rect exacto');
}
// Columna lejana intacta; la intersectada se recorta, no desaparece
assert.deepEqual(avoidOverlay(cells[2], sidebar), cells[2]);
assert.deepEqual(avoidOverlay(cells[0], sidebar), cells[0], 'v0.17 primera columna pegada, sin recorte');
console.log('OK geometría: recorte sidebar/settings sin tapar chat, cierre restaura');

// --- Un panel a la vez + tooltip re-afirma recorte (orden de invokes)
let drawerOpen = null;
const invokes = [];
const setDrawer = (kind) => {
  drawerOpen = kind;
  invokes.push(kind ? `overlay:${kind}` : 'overlay:null');
};
setDrawer('sidebar'); setDrawer('settings');
assert.equal(drawerOpen, 'settings');
const tooltipHide = () => { invokes.push('overlay:null'); if (drawerOpen) invokes.push(`overlay:${drawerOpen}`); };
tooltipHide();
assert.deepEqual(invokes.slice(-2), ['overlay:null', 'overlay:settings'],
  'tooltip en franja no deja el drawer tapado');
setDrawer(null);
assert.equal(invokes.at(-1), 'overlay:null');
console.log('OK estado: un drawer a la vez, tooltip no borra el recorte');

// --- Estados sidebar: idle/trabajando/aprobación/suspendido
function sidebarStatus(st) {
  if (st.suspended) return 'suspended';
  if (st.approval) return 'approval';
  if (st.busy) return 'working';
  if (st.expired) return 'expired';
  if (st.seen) return 'idle';
  return 'unknown';
}
assert.equal(sidebarStatus({ seen: true }), 'idle');
assert.equal(sidebarStatus({ seen: true, busy: true }), 'working');
assert.equal(sidebarStatus({ seen: true, approval: true, busy: true }), 'approval');
assert.equal(sidebarStatus({ suspended: true, approval: true }), 'suspended');
assert.match(main, /if \(st\?\.approval\) return \{ key: 'approval'/);
console.log('OK estados: idle/trabajando/aprobación/suspendido con prioridad');

// --- Detección aprobación (STATUS_JS): solo botones aprobar/permitir
assert.match(lib, /approval: bool/);
assert.match(lib, /st\.approval = v\.get\("approval"\)/);
const approvalLabel = (label) =>
  /^(approve|allow|aprobar|permitir)(\s+(once|always|una vez|siempre))?$/.test(label.trim().toLowerCase());
for (const yes of ['Approve', 'Allow once', 'Aprobar', 'Permitir siempre']) assert.ok(approvalLabel(yes), yes);
for (const no of ['Pay now', 'Sign in', 'Pagar', 'Iniciar sesión', 'Approve payment', 'Allow cookies']) {
  assert.ok(!approvalLabel(no), `nunca aprobación automática: ${no}`);
}
assert.ok(!/allow-all|allow_all/.test(main.replace(/sin allow-all|Sin allow-all/g, '')),
  'sin allow-all en el código');
console.log('OK aprobación: detección acotada, sin allow-all, fuera pagos/logins');

// --- Tema claro sand / oscuro persistido
const store = new Map();
const applyTheme = (t) => store.set('musehub-theme', t);
applyTheme('light'); assert.equal(store.get('musehub-theme'), 'light');
applyTheme('dark'); assert.equal(store.get('musehub-theme'), 'dark');
assert.match(main, /localStorage\.setItem\('musehub-theme', theme\)/);
assert.match(main, /classList\.toggle\('hub-light', theme === 'light'\)/);
console.log('OK tema: claro sand/oscuro guardado en esta Mac');
console.log('OK simulate-sidebar-settings completo');
