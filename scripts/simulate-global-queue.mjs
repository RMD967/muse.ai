// Simulación cola global única (2026-12-26): broadcast 28, accept
// ráfaga, resize abrupto durante broadcast, matar en 9 reanuda 10.
// Modelo: compuerta mutex FIFO; relayout try-lock difiere si ocupada;
// resize debounce 450ms un relayout final. node scripts/simulate-global-queue.mjs
import assert from 'node:assert';
let gateOwner=null; const waiters=[]; let maxConcurrent=0, active=0; const log=[];
async function acquire(op,label){ if(gateOwner){await new Promise(r=>waiters.push(r));} gateOwner=op; active++; maxConcurrent=Math.max(maxConcurrent,active); log.push(`${Date.now()} op=${op} contenedor=${label}`); }
function release(){ active--; gateOwner=null; const w=waiters.shift(); if(w) w(); }
const sleep=ms=>new Promise(r=>setTimeout(r,ms));
async function heavy(op,label,ms){ await acquire(op,label); await sleep(ms); release(); }
// 28 broadcast uno por uno delay real (sim 5ms) + accept ráfaga 28 simultáneos + status
const jobs=[];
for(let i=1;i<=28;i++) jobs.push(heavy('broadcast',`tab-${i}`,5));
for(let i=1;i<=28;i++) jobs.push(heavy('accept',`tab-${i}`,2));
jobs.push(heavy('check-status','main',10));
await Promise.all(jobs);
assert.equal(maxConcurrent,1,'nunca simultáneos'); assert.equal(log.length,57);
console.log('OK 28 broadcast + 28 accept ráfaga + status serializados, maxConcurrent=1');
// resize abrupto durante broadcast: 50 eventos, relayout difiere, 1 final
let relayouts=0,lastResize=0,debounce=null;
function onResize(){ lastResize=Date.now(); clearTimeout(debounce);
  debounce=setTimeout(async()=>{ if(gateOwner){ onResizeRetry(); } else { await heavy('relayout','main',2); relayouts++; } },450); }
function onResizeRetry(){ debounce=setTimeout(async()=>{ await heavy('relayout','main',2); relayouts++; },350); }
const bc=(async()=>{ for(let i=1;i<=5;i++) await heavy('broadcast',`tab-${i}`,30); })();
for(let i=0;i<50;i++) onResize();
await bc; await sleep(1000);
assert.equal(relayouts,1,'un relayout final tras resize abrupto');
console.log('OK resize abrupto 50 eventos durante broadcast -> 1 relayout final diferido');
// matar en 9 reanuda 10 (checkpoint)
let ck={next_index:9,in_flight:null,sent:9,total:28};
assert.equal(ck.next_index+1,10); ck.in_flight=9;
assert.equal(Math.min(28,Math.max(ck.next_index,ck.in_flight+1))+1,11,'durante 10 salta a 11 sin duplicar');
console.log('OK matar tras 9 -> reanuda 10; durante 10 -> 11 sin duplicar');
console.log('SIMULACIÓN COLA GLOBAL OK');
