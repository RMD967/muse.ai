const GROUPS = [
  { id: "tonakayo", name: "Tonakayo", accounts: ["esmy.site","artekha.ghl","remeda96","manoamigafbl","prod.tonakayo","rmd.tonakayo","mx.tonakayo"] },
  { id: "radios", name: "Radios FBL", accounts: ["gruposradiofbl","directos.radiosfbl","radiosfbl@gmail.com","prod.radiosfbl","radiosfbl.live","ghl.radiosfbl"] },
  { id: "mellowd", name: "MellowD", accounts: ["ensamblecoral.fbl","ensambledecuerdasfbl","luisydamian1","cosfbl","mellowd.fbl","musica.mellowd"] },
  { id: "reymez", name: "Reymez", accounts: ["reyesmezadamian","reyesmezadamian1","soy.dante.ruiz","ghl@ghl.tonakayo.com","reyesmezadamian2","reymez.mellowd"] },
  { id: "soporte", name: "Soporte Tona", accounts: ["hola@tonakayo.com","rmd@tonakayo.com","ghl@tonakayo.com"] },
];
const $ = (s) => document.querySelector(s);
const store = {
  get(k, d) { try { return JSON.parse(localStorage.getItem(k)) ?? d; } catch { return d; } },
  set(k, v) { localStorage.setItem(k, JSON.stringify(v)); },
};
let active = store.get("hub.active", null);
let usage = store.get("hub.usage", {}); // id -> {pct, day}
let marked = new Set(store.get("hub.marked", []));
let queue = store.get("hub.queue", []);
let filter = "all";

const allAccounts = GROUPS.flatMap(g => g.accounts.map(a => ({ id: `${g.id}:${a}`, name: a, group: g.name, groupId: g.id })));

function chipText(id) {
  const u = usage[id];
  return u ? `${u.pct}% · ${u.day}/7` : "—% · —/7";
}
function chipOver(id) {
  const u = usage[id];
  return u && u.pct > (u.day / 7) * 100;
}

function renderFilters() {
  const nav = $("#groupFilters");
  nav.innerHTML = "";
  [{ id: "all", name: `Todos (${allAccounts.length})` }, ...GROUPS.map(g => ({ id: g.id, name: `${g.name} (${g.accounts.length})` }))].forEach(f => {
    const b = document.createElement("button");
    b.className = "chip-filter"; b.textContent = f.name;
    b.setAttribute("aria-pressed", String(filter === f.id));
    b.onclick = () => { filter = f.id; renderFilters(); renderList(); };
    nav.appendChild(b);
  });
}

function renderList() {
  const q = $("#searchInput").value.trim().toLowerCase();
  const main = $("#accountList");
  main.innerHTML = "";
  GROUPS.forEach(g => {
    if (filter !== "all" && filter !== g.id) return;
    const accounts = g.accounts.filter(a => !q || a.toLowerCase().includes(q) || g.name.toLowerCase().includes(q));
    if (!accounts.length) return;
    const section = document.createElement("section");
    section.className = "group";
    section.innerHTML = `<h2>${g.name} <span>${accounts.length}</span></h2>`;
    const cards = document.createElement("div"); cards.className = "cards";
    accounts.forEach(a => {
      const id = `${g.id}:${a}`;
      const card = document.createElement("article");
      card.className = "card" + (active === id ? " active" : "");
      card.innerHTML = `
        <div><div class="name"></div><div class="sub">${g.name} · muse.ai</div></div>
        <div class="card-actions">
          <button class="usage-chip${chipOver(id) ? " over" : ""}" title="Editar uso">${chipText(id)}</button>
          <label class="mark" title="Marcar para broadcast"><input type="checkbox" ${marked.has(id) ? "checked" : ""} aria-label="Marcar ${a}"></label>
          <button class="btn small primary open-btn">${active === id ? "Activo" : "Abrir"}</button>
        </div>`;
      card.querySelector(".name").textContent = a;
      card.querySelector(".open-btn").onclick = () => setActive(id);
      card.querySelector(".usage-chip").onclick = () => editUsage(id, a);
      card.querySelector("input").onchange = (e) => {
        e.target.checked ? marked.add(id) : marked.delete(id);
        store.set("hub.marked", [...marked]);
      };
      cards.appendChild(card);
    });
    section.appendChild(cards);
    main.appendChild(section);
  });
  if (!main.children.length) main.innerHTML = `<p class="muted">Sin resultados.</p>`;
}

function setActive(id) {
  active = id; store.set("hub.active", id);
  const acc = allAccounts.find(a => a.id === id);
  $("#activeLabel").textContent = acc ? `${acc.group} · ${acc.name}` : "Sin contenedor activo";
  $("#viewerTitle").textContent = acc ? acc.name : "Elige una cuenta";
  $("#tryEmbedBtn").disabled = !acc;
  const frame = $("#embedFrame");
  frame.hidden = true; frame.removeAttribute("src");
  $("#embedNote").hidden = false;
  renderList();
  window.scrollTo({ top: 0, behavior: "smooth" });
}

function editUsage(id, name) {
  const cur = usage[id] || { pct: 0, day: 1 };
  const pct = prompt(`Uso % para ${name}`, cur.pct);
  if (pct === null) return;
  const day = prompt(`Día de la semana (1-7) para ${name}`, cur.day);
  if (day === null) return;
  const p = Math.max(0, Math.min(100, Number(pct) || 0));
  const d = Math.max(1, Math.min(7, Number(day) || 1));
  usage[id] = { pct: p, day: d };
  store.set("hub.usage", usage);
  renderList();
}

function renderQueue() {
  $("#queueCount").textContent = queue.length ? `${queue.length} en cola` : "";
  const ol = $("#queueList"); ol.innerHTML = "";
  queue.forEach((item, i) => {
    const li = document.createElement("li");
    li.textContent = `${item.text} → ${item.targets.length} cuenta(s)`;
    const del = document.createElement("button");
    del.className = "btn small ghost"; del.textContent = "Quitar";
    del.onclick = () => { queue.splice(i, 1); store.set("hub.queue", queue); renderQueue(); };
    li.append(" ", del);
    ol.appendChild(li);
  });
}

$("#searchInput").addEventListener("input", renderList);
$("#tryEmbedBtn").onclick = () => {
  const frame = $("#embedFrame");
  frame.src = "https://muse.ai/";
  frame.hidden = false;
  $("#embedNote").hidden = false;
  $("#embedNote").textContent = "Intentando embed de muse.ai. Si queda en blanco o pide login fuera del marco, muse.ai está bloqueando el iframe: usa “Abrir en pestaña”.";
};
$("#queueBtn").onclick = () => {
  const text = $("#broadcastText").value.trim();
  if (!text) return alert("Escribe el mensaje primero.");
  if (!marked.size) return alert("Marca al menos una cuenta.");
  queue.push({ text, targets: [...marked], at: Date.now() });
  store.set("hub.queue", queue);
  $("#broadcastText").value = "";
  renderQueue();
};
$("#clearQueueBtn").onclick = () => { queue = []; store.set("hub.queue", queue); renderQueue(); };

let deferredInstall = null;
window.addEventListener("beforeinstallprompt", (e) => {
  e.preventDefault(); deferredInstall = e; $("#installBtn").hidden = false;
});
$("#installBtn").onclick = async () => {
  if (!deferredInstall) return;
  deferredInstall.prompt();
  await deferredInstall.userChoice;
  deferredInstall = null; $("#installBtn").hidden = true;
};

if ("serviceWorker" in navigator) {
  navigator.serviceWorker.register("sw.js").catch(() => {});
}
renderFilters();
renderList();
renderQueue();
if (active && allAccounts.some(a => a.id === active)) setActive(active);
