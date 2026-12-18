"use strict";

function cleanText(el) {
  try {
    return String(el.innerText || el.textContent || "").replace(/\s+/g, " ").trim();
  } catch (e) {
    return "";
  }
}

function classText(el) {
  if (!el || !el.getAttribute) return "";
  return el.getAttribute("class") || "";
}

function isVisible(el) {
  if (!el || !el.getClientRects || el.getClientRects().length === 0) return false;
  var style;
  try { style = el.ownerDocument.defaultView.getComputedStyle(el); } catch (e) { return false; }
  if (!style || style.display === "none" || style.visibility === "hidden") return false;
  if (style.opacity === "0" || style.pointerEvents === "none") return false;
  var rect = el.getBoundingClientRect();
  if (rect.width < 2 || rect.height < 2) return false;
  var view = el.ownerDocument.defaultView || window;
  var height = view.innerHeight || 800;
  var width = view.innerWidth || 800;
  if (rect.bottom <= 0 || rect.right <= 0 || rect.top >= height || rect.left >= width) return false;
  return true;
}

function documents() {
  var docs = [document];
  function add(doc, depth) {
    if (depth > 4 || docs.length > 8) return;
    var frames;
    try { frames = doc.querySelectorAll("iframe, frame"); } catch (e) { return; }
    for (var i = 0; i < frames.length; i++) {
      try {
        var child = frames[i].contentDocument;
        if (child && docs.indexOf(child) === -1) {
          docs.push(child);
          add(child, depth + 1);
        }
      } catch (e2) {}
    }
  }
  add(document, 0);
  return docs;
}

function queryAllDeep(root, selector) {
  var out = [];
  function walk(node) {
    if (!node || !node.querySelectorAll) return;
    var found;
    try { found = node.querySelectorAll(selector); } catch (e) { found = []; }
    for (var i = 0; i < found.length; i++) out.push(found[i]);
    var all;
    try { all = node.querySelectorAll("*"); } catch (e2) { all = []; }
    for (var j = 0; j < all.length; j++) {
      if (all[j].shadowRoot) walk(all[j].shadowRoot);
    }
  }
  walk(root);
  return out;
}

function every(selector) {
  var out = [];
  var docs = documents();
  for (var i = 0; i < docs.length; i++) {
    var found = queryAllDeep(docs[i], selector);
    for (var j = 0; j < found.length; j++) out.push(found[j]);
  }
  return out;
}

function controlText(el) {
  var text = "";
  try { text = String(el.innerText || "").replace(/\s+/g, " ").trim(); } catch (e) {}
  if (!text && el.getAttribute) {
    text = String(el.getAttribute("aria-label") || el.getAttribute("title") || "").replace(/\s+/g, " ").trim();
  }
  if (text.length > 180) text = text.slice(0, 180);
  return text;
}

function clip(text, max) {
  text = String(text || "");
  if (text.length <= max) return text;
  return text.slice(0, max);
}

var IDLE_WORDS = { idle: 1, inactivo: 1, inactive: 1 };
var BUSY_WORDS = {
  busy: 1, running: 1, working: 1, thinking: 1, generating: 1, typing: 1, streaming: 1,
  ocupado: 1, trabajando: 1, pensando: 1, escribiendo: 1, generando: 1
};

function statusKind(text) {
  var key = String(text || "").replace(/\s+/g, " ").trim().toLowerCase();
  if (IDLE_WORDS[key]) return "idle";
  if (BUSY_WORDS[key]) return "busy";
  return null;
}

function findAccount() {
  var emailRe = /[A-Z0-9._%+-]+@[A-Z0-9.-]+\.[A-Z]{2,}/i;
  var nodes = every("header, span, div, p, a, strong, h1, h2, h3");
  var best = null;
  for (var i = 0; i < nodes.length; i++) {
    var el = nodes[i];
    if (!isVisible(el)) continue;
    var rect = el.getBoundingClientRect();
    if (rect.top > 240 || rect.height > 96) continue;
    var text = cleanText(el);
    if (!text || text.length > 160) continue;
    var match = text.match(emailRe);
    if (!match) continue;
    if (!best || rect.top < best.top || (rect.top === best.top && text.length < best.text.length)) {
      best = { top: rect.top, email: match[0], text: text, el: el };
    }
  }
  if (!best) return { account: null, header: topStrip() };
  return { account: best.email, header: headerContext(best.el) || best.text };
}

function headerContext(el) {
  var node = el;
  var best = cleanText(el);
  for (var i = 0; i < 5 && node && node.parentElement; i++) {
    node = node.parentElement;
    var rect;
    try { rect = node.getBoundingClientRect(); } catch (e) { break; }
    if (rect.top > 260) break;
    var text = cleanText(node);
    if (!text || text.length > 320) break;
    best = text;
  }
  return clip(best, 320);
}

function topStrip() {
  var nodes = every("header, [class*='header']");
  for (var i = 0; i < nodes.length; i++) {
    if (!isVisible(nodes[i])) continue;
    var text = cleanText(nodes[i]);
    if (text && text.length <= 320) return text;
  }
  return null;
}

function findStatus() {
  var nodes = every("span, div, p, strong, button");
  var best = null;
  for (var i = 0; i < nodes.length; i++) {
    var el = nodes[i];
    if (!isVisible(el)) continue;
    var text = cleanText(el);
    var kind = statusKind(text);
    if (!kind) continue;
    var rect = el.getBoundingClientRect();
    if (rect.height > 48 || rect.width > 200) continue;
    if (rect.top > 280 && !best) {
      best = { status: kind, status_text: text, top: rect.top };
      continue;
    }
    if (rect.top > 280) continue;
    if (!best || rect.top < best.top) best = { status: kind, status_text: text, top: rect.top };
  }
  if (!best) return { status: "unknown", status_text: null };
  return { status: best.status, status_text: best.status_text };
}

function looksLikeOptionCard(el) {
  if (!el || !el.tagName) return false;
  var tag = el.tagName;
  if (tag !== "DIV" && tag !== "LI" && tag !== "P") return false;
  if (el.closest && el.closest("button, [role='button'], a, textarea, input")) return false;
  if (!isVisible(el)) return false;
  var rect = el.getBoundingClientRect();
  if (rect.height < 28 || rect.height > 120 || rect.width < 72) return false;
  var style;
  try { style = el.ownerDocument.defaultView.getComputedStyle(el); } catch (e) { return false; }
  if (!style || style.cursor !== "pointer") return false;
  var text = controlText(el);
  if (text.length < 2) return false;
  if (el.querySelector && el.querySelector("button, input, textarea, [contenteditable='true']")) return false;
  if (el.children && el.children.length > 8) return false;
  return true;
}

function collectActions() {
  var selector = "button, [role='button'], [role='option'], input[type='button'], input[type='submit']";
  var nodes = every(selector);
  var cards = every("div, li");
  var seen = 0;
  for (var i = 0; i < cards.length && seen < 2500; i++) {
    seen++;
    if (looksLikeOptionCard(cards[i])) nodes.push(cards[i]);
  }
  var raw = [];
  for (var j = 0; j < nodes.length; j++) {
    var el = nodes[j];
    if (!isVisible(el)) continue;
    if (el.disabled || (el.getAttribute && el.getAttribute("aria-disabled") === "true")) continue;
    var text = controlText(el);
    if (!text) continue;
    raw.push(el);
  }
  var outer = [];
  for (var a = 0; a < raw.length; a++) {
    var inside = false;
    for (var b = 0; b < raw.length; b++) {
      if (a !== b && raw[b].contains && raw[b].contains(raw[a])) { inside = true; break; }
    }
    if (!inside) outer.push(raw[a]);
  }
  var actions = [];
  for (var k = 0; k < outer.length && actions.length < 40; k++) {
    actions.push({ index: actions.length, text: controlText(outer[k]), el: outer[k] });
  }
  return actions;
}

function guessRole(el) {
  var blob = classText(el) + " " + ((el.getAttribute && (el.getAttribute("data-role") || el.getAttribute("data-message-author-role") || el.getAttribute("data-author") || el.getAttribute("aria-label"))) || "");
  var value = blob.toLowerCase();
  if (/assistant|agent|\bbot\b|\bmodel\b/.test(value)) return "assistant";
  if (/\buser\b|\bhuman\b|\busuario\b/.test(value)) return "user";
  return "unknown";
}

function collectMessages() {
  var selector = "[data-message-id], [data-testid*='message'], [class*='message'], article, [role='article'], [role='listitem']";
  var nodes = every(selector).filter(isVisible);
  nodes = nodes.filter(function (node) {
    return !nodes.some(function (other) { return other !== node && node.contains && node.contains(other); });
  });
  if (nodes.length === 0) {
    nodes = every("p, li, pre, article").filter(function (el) {
      if (!isVisible(el)) return false;
      if (el.closest && el.closest("button, [role='button'], textarea, input")) return false;
      var rect = el.getBoundingClientRect();
      if (rect.top < 72) return false;
      var text = cleanText(el);
      return text.length >= 2 && text.length <= 2000;
    });
    nodes = nodes.filter(function (node) {
      return !nodes.some(function (other) { return other !== node && node.contains && node.contains(other); });
    });
  }
  var actionText = {};
  var actions = collectActions();
  for (var i = 0; i < actions.length; i++) actionText[actions[i].text] = 1;
  var messages = [];
  var start = Math.max(0, nodes.length - 20);
  for (var n = start; n < nodes.length; n++) {
    var text = clip(cleanText(nodes[n]), 2000);
    if (!text || actionText[text]) continue;
    if (nodes[n].getBoundingClientRect().top < 64 && text.length < 80) continue;
    messages.push({ text: text, role: guessRole(nodes[n]) });
  }
  return messages.slice(-20);
}

function composerKind(el) {
  if (!el || !el.tagName) return "input";
  if (el.tagName === "TEXTAREA") return "textarea";
  var editable = el.getAttribute && (el.getAttribute("contenteditable") === "true" || el.getAttribute("contenteditable") === "plaintext-only" || el.isContentEditable);
  if (editable && el.tagName !== "INPUT") return "contenteditable";
  return "input";
}

function findComposer() {
  var nodes = every("textarea, input, [contenteditable='true'], [contenteditable='plaintext-only']");
  var best = null;
  var bestScore = -1;
  for (var i = 0; i < nodes.length; i++) {
    var el = nodes[i];
    if (!isVisible(el) || el.disabled || el.readOnly) continue;
    var type = (el.getAttribute && (el.getAttribute("type") || "")) || "";
    type = type.toLowerCase();
    if (type === "password" || type === "hidden" || type === "checkbox" || type === "radio" || type === "file" || type === "submit" || type === "button") continue;
    var placeholder = "";
    try {
      placeholder = String(el.getAttribute("placeholder") || el.getAttribute("aria-label") || el.getAttribute("name") || "");
    } catch (e) {}
    var hint = placeholder.toLowerCase();
    var kind = composerKind(el);
    var score = 0;
    if (kind === "textarea") score += 50;
    if (kind === "contenteditable") score += 45;
    if (/message|mensaje|chat|escribir|reply|responder|ask/.test(hint)) score += 30;
    var rect = el.getBoundingClientRect();
    var view = el.ownerDocument.defaultView || window;
    if (rect.top > (view.innerHeight || 800) * 0.4) score += 20;
    if (type === "email" || type === "search" || type === "url" || /search|buscar|email|correo/.test(hint)) score -= 80;
    if (kind === "input" && score < 30) continue;
    if (score > bestScore) {
      bestScore = score;
      best = { el: el, kind: kind, placeholder: placeholder, ready: true };
    }
  }
  if (!best || bestScore < 40) return null;
  return best;
}

function isOpener(text) {
  var value = String(text || "").replace(/^\+\s*/, "").replace(/\s+/g, " ").trim().toLowerCase();
  return value === "message" || value === "mensaje" || value === "new message" || value === "nuevo mensaje";
}

function findOpener() {
  var actions = collectActions();
  for (var i = 0; i < actions.length; i++) {
    if (isOpener(actions[i].text)) return actions[i].el;
  }
  return null;
}

function sleep(ms) {
  return new Promise(function (resolve) { setTimeout(resolve, ms); });
}

function setReactValue(el, value) {
  try { el.focus(); } catch (e) {}
  var kind = composerKind(el);
  if (kind === "contenteditable") {
    try {
      var doc = el.ownerDocument;
      var sel = doc.getSelection();
      var range = doc.createRange();
      range.selectNodeContents(el);
      sel.removeAllRanges();
      sel.addRange(range);
    } catch (e2) {}
    var inserted = false;
    try { inserted = el.ownerDocument.execCommand("insertText", false, value); } catch (e3) {}
    var current = cleanText(el);
    if (!inserted || current !== String(value).replace(/\s+/g, " ").trim()) {
      el.textContent = value;
      try {
        el.dispatchEvent(new InputEvent("input", { bubbles: true, cancelable: true, data: value, inputType: "insertText" }));
      } catch (e4) {
        el.dispatchEvent(new Event("input", { bubbles: true }));
      }
    }
    return;
  }
  var proto = el.tagName === "TEXTAREA" ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
  var desc = Object.getOwnPropertyDescriptor(proto, "value");
  if (desc && desc.set) desc.set.call(el, value);
  else el.value = value;
  el.dispatchEvent(new Event("input", { bubbles: true }));
  el.dispatchEvent(new Event("change", { bubbles: true }));
  try {
    el.dispatchEvent(new InputEvent("input", { bubbles: true, data: value, inputType: "insertText" }));
  } catch (e5) {}
}

function pressEnter(el) {
  var opts = { key: "Enter", code: "Enter", keyCode: 13, which: 13, bubbles: true, cancelable: true };
  el.dispatchEvent(new KeyboardEvent("keydown", opts));
  el.dispatchEvent(new KeyboardEvent("keypress", opts));
  el.dispatchEvent(new KeyboardEvent("keyup", opts));
}

function submitComposer(el) {
  var scope = el;
  for (var up = 0; up < 5 && scope; up++) {
    var buttons = [];
    try { buttons = scope.querySelectorAll ? scope.querySelectorAll("button, [role='button']") : []; } catch (e) {}
    for (var i = 0; i < buttons.length; i++) {
      var button = buttons[i];
      if (button.disabled) continue;
      var label = controlText(button);
      if (isOpener(label)) continue;
      if (/\b(send|enviar|submit)\b/i.test(label)) {
        button.click();
        return "send-button";
      }
    }
    scope = scope.parentElement;
  }
  var form = el.closest ? el.closest("form") : null;
  if (form && typeof form.requestSubmit === "function") {
    try { form.requestSubmit(); return "form"; } catch (e2) {}
  }
  pressEnter(el);
  return "enter";
}

function readState() {
  var account = { account: null, header: null };
  var status = { status: "unknown", status_text: null };
  var messages = [];
  var actions = [];
  var composer = null;
  try { account = findAccount(); } catch (e) {}
  try { status = findStatus(); } catch (e2) {}
  try { actions = collectActions(); } catch (e3) {}
  try { composer = findComposer(); } catch (e4) {}
  try { messages = collectMessages(); } catch (e5) {}
  return {
    account: account.account || null,
    header: account.header || null,
    status: status.status || "unknown",
    status_text: status.status_text || null,
    messages: messages,
    actions: actions.map(function (action) { return { index: action.index, text: action.text }; }),
    input_ready: !!(composer && composer.ready),
    composer: composer ? { kind: composer.kind, placeholder: composer.placeholder || "" } : null
  };
}

function preview(actions) {
  var names = [];
  for (var i = 0; i < actions.length && i < 12; i++) names.push(actions[i].index + ":" + actions[i].text);
  var text = names.join(" | ");
  if (text.length > 500) text = text.slice(0, 500);
  return text || "(ninguno)";
}

async function sendText(text) {
  if (typeof text !== "string" || !text.length) throw new Error("El texto está vacío.");
  var composer = findComposer();
  var opened = false;
  if (!composer) {
    var opener = findOpener();
    if (opener) {
      opener.click();
      opened = true;
      for (var i = 0; i < 24; i++) {
        await sleep(80);
        composer = findComposer();
        if (composer) break;
      }
    }
  }
  if (!composer) throw new Error("No se encontró el campo de mensaje. Si ves «+ Message», la página no lo expuso como botón.");
  setReactValue(composer.el, text);
  await sleep(40);
  var via = submitComposer(composer.el);
  return { submitted: true, via: via, opened_composer: opened };
}

function clickAction(spec) {
  var actions = collectActions();
  var target = null;
  var index = -1;
  var text = spec && typeof spec.text === "string" ? spec.text.trim() : "";
  if (text) {
    var folded = text.toLowerCase();
    for (var i = 0; i < actions.length; i++) {
      if (actions[i].text === text) { target = actions[i]; index = i; break; }
    }
    if (!target) {
      for (var j = 0; j < actions.length; j++) {
        if (actions[j].text.toLowerCase() === folded) { target = actions[j]; index = j; break; }
      }
    }
    if (!target && folded.length >= 4) {
      for (var k = 0; k < actions.length; k++) {
        if (actions[k].text.toLowerCase().indexOf(folded) === -1) continue;
        if (!target || actions[k].text.length < target.text.length) { target = actions[k]; index = k; }
      }
    }
  } else if (spec && typeof spec.index === "number") {
    index = spec.index;
    for (var n = 0; n < actions.length; n++) {
      if (actions[n].index === index) { target = actions[n]; break; }
    }
  } else {
    throw new Error("Indica text o index.");
  }
  if (!target) throw new Error("No se encontró ese botón. Visibles: " + preview(actions));
  target.el.click();
  return { clicked: target.text, index: target.index };
}

return {
  readState: readState,
  sendText: sendText,
  clickAction: clickAction
};
