// v0.23 sin columna de en medio: enfocado + panel Tarjetas 320
// colapsable. Geometria espejo Rust/TS/CSS.
import fs from 'node:fs';
let pass=0,fail=0; const ok=(c,m)=>{c?pass++:(fail++,console.log('FAIL',m))};
const panelW=(w,open)=>open?Math.min(320,w*0.42):0;
const rects=(n,f,w,h,open)=>{const big=Math.max(0,w-panelW(w,open));
  return Array.from({length:n},(_,i)=>i===f?{x:0,y:0,w:big,h}:{x:big,y:0,w:0,h:0})};
for(const w of [390,760,1024,1180,1366,1440,1800,1920,2560])
 for(const n of [2,7,21,28,29,50])
  for(const open of [true,false]){
   const r=rects(n,0,w,900,open),pw=panelW(w,open);
   ok(r[0].w+pw===w,`sin hueco w=${w} n=${n} open=${open}`);
   ok(r.slice(1).every(c=>c.w===0&&c.h===0),`sin tira en medio w=${w} n=${n}`);
   ok(!open||pw<=320,`panel<=320 w=${w}`);
   ok(open?r[0].w>=w*0.58:r[0].w===w,`enfocado ancho w=${w} open=${open}`);
   ok(r[0].x===0&&r[0].h===900,'enfocado alto completo');
  }
// antes 72% en 1920=1382; ahora 1600 abierto, 1920 colapsado
ok(rects(29,0,1920,900,true)[0].w===1600,'1920 abierto 1600');
ok(rects(29,0,1920,900,false)[0].w===1920,'1920 colapsado todo');
ok(rects(29,0,1440,900,true)[0].w===1120,'1440 abierto 1120');
// fuentes sincronizadas
const ts=fs.readFileSync('src/main.ts','utf8'),rs=fs.readFileSync('src-tauri/src/lib.rs','utf8'),
 css=fs.readFileSync('src/styles.css','utf8'),html=fs.readFileSync('index.html','utf8');
for(const [s,need,name] of [
 [ts,'Math.min(320, width * 0.42)','TS panel'],[rs,'CARDS_PANEL_W: f64 = 320.0','Rust panel'],
 [css,'width:min(320px,42%)','CSS panel'],[ts,'!focusedSide && headerTop','headers ocultos'],
 [ts,"set_cards_panel",'comando TS'],[rs,'async fn set_cards_panel','comando Rust'],
 [html,'id="cards-collapse"','boton colapsar'],[html,'id="cards-reopen"','boton reabrir'],
 [html,'data-view-switch="list"','toggle Lista sigue'],[html,'data-view-switch="cards"','toggle Tarjetas sigue'],
]) ok(s.includes(need),name);
ok(!ts.includes('width * 0.72')&&!rs.includes('width * 0.72'),'sin 72% viejo');
ok(!css.includes('#cards-overlay.side{left:72%'),'sin left72 CSS');
console.log(`v0.23 no-middle: ${pass} PASS / ${fail} FAIL`);
process.exit(fail?1:0);
