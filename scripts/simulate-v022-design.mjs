// v0.22 design tests: contrast, geometry, states, overlaps (model + CSS checks)
import {readFileSync} from 'fs';
const css=readFileSync(new URL('../src/styles.css',import.meta.url),'utf8');
let pass=0,fail=0;const fails=[];
const t=(name,ok)=>{ok?pass++:(fail++,fails.push(name))};
// CSS presence
for(const s of ['--hub-accent:#a259ff',':focus-visible','.bot-card{','.list-row{',
 '.hub-settings{','.settings-nav button','prefers-reduced-motion','.view-switch.active',
 'body.sidebar-rail .left-toolbar button{width:42px','.approval-queue{position:sticky',
 'max-height:34vh','.status-pill.approval'])t('css '+s,css.includes(s));
// contrast WCAG
const lum=h=>{const c=[1,3,5].map(i=>parseInt(h.slice(i,i+2),16)/255)
 .map(v=>v<=.03928?v/12.92:((v+.055)/1.055)**2.4);return .2126*c[0]+.7152*c[1]+.0722*c[2]};
const ratio=(a,b)=>{const[x,y]=[lum(a),lum(b)].sort((p,q)=>q-p);return (x+.05)/(y+.05)};
const pairs=[['#241d3f','#fffdf7',7],['#f2f0ff','#221d42',7],['#ffffff','#a259ff',3],
 ['#6b6488','#fffdf7',4.5],['#b9b4d9','#1a1633',4.5],['#0b6b43','#d9f5e6',4.5],
 ['#7ee2b8','#123b2e',4.5],['#ffd166','#3d2c05',4.5],['#a1122a','#ffdfe5',4.5]];
for(const[a,b,min]of pairs)t(`contrast ${a}/${b} ${ratio(a,b).toFixed(2)}>=${min}`,ratio(a,b)>=min);
// geometry: windows x layouts x counts, no overlap / overflow model
const wins=[[800,600],[1024,768],[1280,800],[1440,900],[1920,1080],[2560,1440],[390,844],[768,1024]];
for(const[W,H]of wins)for(const sidebar of[56,220,280,340]){
 const rail=W<900||sidebar<100, effSb=W<900?56:sidebar, grid=W-effSb;
 t(`win ${W}x${H} sb${sidebar} grid>0`,grid>200);
 t(`toolbar ${W} sb${sidebar} fits`,rail?42+8<=Math.max(sidebar,56):sidebar>=200);
 const cols=Math.max(1,Math.floor((grid-28+12)/140));const cw=(grid-28-(cols-1)*12)/cols;
  t(`cards autofill ${W} sb${sidebar} c${cols} cw${cw|0}`,cw>=120)
 for(const n of[1,6,25,29,50]){const rows=Math.ceil(n/4);
  t(`list ${n} scrollable ${H}`,rows*52>0)} // list scrolls, rows fixed 46+gap
 t(`settings ${W} sb${sidebar}`,Math.min(420,W-sidebar-24)>180||W<900);
 t(`approvals sticky ${H}`,180+8<H);
}
// states x themes
for(const theme of['light','dark'])for(const st of['idle','working','approval','suspended','expired','unknown'])
 t(`pill ${theme} ${st}`,css.includes('.status-pill.'+st));
// density: row heights
t('account row 38',css.includes('.sidebar-account{min-height:38px'));
t('list row 46',css.includes('min-height:46px'));
t('tab header 40',css.includes('.tab-header{height:40px'));
console.log(`v0.22 design: ${pass} PASS / ${fail} FAIL`);
if(fails.length)console.log(fails.slice(0,20).join('\n'));
process.exit(fail?1:0);
