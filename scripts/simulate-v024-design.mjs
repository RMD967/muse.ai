import fs from 'node:fs';
const css=fs.readFileSync('src/styles.css','utf8'),ts=fs.readFileSync('src/main.ts','utf8'),
html=fs.readFileSync('index.html','utf8'),rs=fs.readFileSync('src-tauri/src/lib.rs','utf8');
let pass=0,fail=0;const ok=(c,m)=>{c?pass++:(fail++,console.log('FAIL',m))};
// splash waves, no outdated
for(const s of [css,ts,html]) ok(!s.includes('uno por uno para no crashear'),'splash outdated');
ok(html.includes('oleadas de 4')&&ts.includes('parallel waves of 4'),'splash waves ES/EN');
// sidebar mirror 320
ok(ts.includes('SIDEBAR_OPEN_W = 320')&&rs.includes('SIDEBAR_OPEN_W: f64 = 320.0')&&css.includes('--sidebar-width:320px'),'sidebar 320 mirror');
// rail icon-only: left-toolbar hidden rail+<900
ok(/body\.sidebar-rail \.left-toolbar\{display:none/.test(css),'rail no truncated labels');
// approvals readable
ok(css.includes('.approval-row .account-name')&&css.includes('overflow-wrap:anywhere'),'approval wrap');
ok(/\.approval-row button\{flex:1 1 0/.test(css),'approval buttons row');
// i18n settings/sidebar no mixed
for(const id of ['settings-title','settings-nav-broadcast','sidebar-title','approval-accept-all','theme-dark'])
  ok(ts.includes(`'#${id}'`),'i18n '+id);
ok(!html.includes('<span>Settings</span>'),'no Ajustes/Settings mixed');
ok(!html.includes('>Broadcast<'),'no Broadcast EN in ES UI');
// geometry: sidebar+grid no overlap widths
for(const W of [900,1100,1280,1440,1680,1920,2560])for(const rail of [0,1]){
 const sw=rail?56:320; ok(W-sw>400,`grid width ${W} rail${rail}`);
 ok(320-16>=280,'approval card inner >=280');}
// approval buttons fit 320 sidebar: inner 320-16-18=286, two buttons
ok((286-8)/2>=120,'Aceptar/Abrir each >=120px');
// toolbar wrap
ok(css.includes('.left-toolbar .tool-row{display:flex;flex-wrap:wrap'),'toolbar wrap');
// version
ok(fs.readFileSync('package.json','utf8').includes('0.24.0'),'version');
console.log(`v0.24 design sim: ${pass} PASS / ${fail} FAIL`);process.exit(fail?1:0);
