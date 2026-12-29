//! PWA móvil servida por el propio servidor de pairing.
//! Alcance: pedir pairing, esperar aprobación y ver estado/ping.
//! Sin datos de cuentas ni contenido de contenedores.

pub const INDEX_HTML: &str = r##"<!doctype html>
<html lang="es"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1,viewport-fit=cover">
<meta name="theme-color" content="#191830">
<title>Muse Hub · Pairing</title>
<link rel="manifest" href="/manifest.webmanifest">
<link rel="icon" href="/icon.svg" type="image/svg+xml">
<link rel="stylesheet" href="/app.css">
</head><body>
<main>
  <div class="logo">Muse Hub</div>
  <h1 id="title">Conectar este teléfono</h1>
  <p id="msg">Preparando…</p>
  <label id="name-wrap" hidden>Nombre del dispositivo
    <input id="device-name" maxlength="64" autocomplete="off" placeholder="iPhone de Damian">
  </label>
  <button id="pair-btn" hidden>Pedir conexión</button>
  <section id="status-card" hidden>
    <div class="row"><span>Estado del Hub</span><strong id="hub-status">—</strong></div>
    <div class="row"><span>Dispositivo</span><strong id="dev-name">—</strong></div>
    <div class="row"><span>Ping</span><strong id="ping">—</strong></div>
    <button id="refresh-btn">Actualizar estado</button>
    <button id="forget-btn" class="ghost">Olvidar esta sesión</button>
  </section>
  <p class="note">Solo estado del Hub. Sin cuentas ni contenido hasta auditar.<br>
  Tip: Compartir → Agregar a pantalla de inicio.</p>
</main>
<script src="/app.js"></script>
</body></html>"##;

pub const APP_CSS: &str = r##"*{box-sizing:border-box}body{margin:0;font-family:-apple-system,system-ui,sans-serif;background:#191830;color:#fff;min-height:100dvh;display:flex;justify-content:center}
main{width:min(440px,100%);padding:32px 22px;display:flex;flex-direction:column;gap:16px}
.logo{font-weight:900;letter-spacing:.04em;color:#c9a4ff}h1{margin:0;font-size:30px;line-height:1.1}
p{color:#d8d3f5;line-height:1.45}label{display:flex;flex-direction:column;gap:8px;font-weight:700}
input{padding:14px;border-radius:12px;border:1px solid #4a4480;background:#221e42;color:#fff;font-size:17px}
button{padding:15px;border:0;border-radius:14px;background:#a259ff;color:#fff;font-size:17px;font-weight:800}
button.ghost{background:transparent;border:1px solid #4a4480;color:#d8d3f5}
#status-card{background:#221e42;border:1px solid #37316b;border-radius:18px;padding:18px;display:flex;flex-direction:column;gap:14px}
.row{display:flex;justify-content:space-between;gap:16px}.row span{color:#b9b2e8}
.note{font-size:13px;color:#9d96cf}"##;

pub const APP_JS: &str = r#"'use strict';
const $=id=>document.getElementById(id);
const msg=t=>{$('msg').textContent=t};
const session=()=>localStorage.getItem('hub_session');
async function api(path,opts={}){
  const r=await fetch(path,{headers:{'Content-Type':'application/json',...(session()?{Authorization:'Bearer '+session()}:{})},...opts});
  const data=await r.json().catch(()=>({}));
  if(!r.ok)throw new Error(data.error||('HTTP '+r.status));
  return data;
}
async function showStatus(){
  $('pair-btn').hidden=true;$('name-wrap').hidden=true;
  try{
    const t0=performance.now();
    const s=await api('/api/status');
    $('title').textContent='Conectado';
    msg('Este teléfono está pareado con tu Muse Hub.');
    $('status-card').hidden=false;
    $('hub-status').textContent=s.status==='ok'?'En línea':'—';
    $('dev-name').textContent=s.device.device_name;
    $('ping').textContent=Math.round(performance.now()-t0)+' ms';
  }catch(e){
    localStorage.removeItem('hub_session');
    $('status-card').hidden=true;
    $('title').textContent='Sesión no válida';
    msg('La sesión fue revocada o expiró. Escanea un QR nuevo desde el Hub.');
  }
}
async function poll(requestId,claim){
  for(let i=0;i<100;i++){
    const s=await api('/api/pair/status?request_id='+encodeURIComponent(requestId)+'&claim='+encodeURIComponent(claim));
    if(s.status==='approved'){
      localStorage.setItem('hub_session',s.session_token);
      history.replaceState(null,'','/pair');
      return showStatus();
    }
    if(s.status==='rejected'){msg('El Hub rechazó la conexión. Genera un QR nuevo si quieres reintentar.');return}
    await new Promise(r=>setTimeout(r,3000));
  }
  msg('La solicitud expiró. Genera un QR nuevo en el Hub.');
}
async function start(){
  if('serviceWorker' in navigator)navigator.serviceWorker.register('/sw.js').catch(()=>{});
  const token=new URLSearchParams(location.hash.slice(1)).get('t');
  if(session()&&!token)return showStatus();
  if(!token){msg('Escanea el QR de pairing desde Muse Hub (Ajustes → Mobile PWA).');return}
  $('name-wrap').hidden=false;$('pair-btn').hidden=false;
  $('device-name').value=/iPhone/.test(navigator.userAgent)?'iPhone':/Android/.test(navigator.userAgent)?'Android':'Teléfono';
  msg('Confirma el nombre y pide conexión. Tendrás que aprobarla en el Hub.');
  $('pair-btn').onclick=async()=>{
    $('pair-btn').disabled=true;msg('Enviando solicitud…');
    try{
      const r=await api('/api/pair/request',{method:'POST',body:JSON.stringify({token,device_name:$('device-name').value})});
      history.replaceState(null,'','/pair');
      msg('Esperando aprobación en Muse Hub…');
      await poll(r.request_id,r.claim);
    }catch(e){
      msg('No se pudo: '+e.message+'. El código es de un solo uso y dura 3 minutos; genera uno nuevo en el Hub.');
      $('pair-btn').disabled=false;
    }
  };
}
$('refresh-btn').onclick=showStatus;
$('forget-btn').onclick=()=>{localStorage.removeItem('hub_session');location.reload()};
start();
"#;

pub const MANIFEST: &str = r##"{"name":"Muse Hub","short_name":"Muse Hub","start_url":"/pair","display":"standalone","background_color":"#191830","theme_color":"#191830","icons":[{"src":"/icon.svg","sizes":"any","type":"image/svg+xml"}]}"##;

pub const SW_JS: &str = r#"self.addEventListener('install',e=>{e.waitUntil(caches.open('hub-pair-v1').then(c=>c.addAll(['/pair','/app.css','/app.js','/manifest.webmanifest','/icon.svg'])))});
self.addEventListener('fetch',e=>{const u=new URL(e.request.url);if(u.pathname.startsWith('/api/'))return;e.respondWith(fetch(e.request).catch(()=>caches.match(e.request)))});"#;

pub const ICON_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512"><rect width="512" height="512" rx="110" fill="#191830"/><circle cx="256" cy="256" r="120" fill="none" stroke="#a259ff" stroke-width="42"/><circle cx="256" cy="256" r="34" fill="#a259ff"/></svg>"##;
