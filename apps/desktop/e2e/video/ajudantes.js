// SPDX-License-Identifier: GPL-3.0-or-later
// Funções usadas pelos comandos "js" de wd.py (capturas do vídeo).
const $ = (s) => document.querySelector(s);
const $$ = (s) => [...document.querySelectorAll(s)];
const espera = (ms) => new Promise((r) => setTimeout(r, ms));
const valor = (el, v) => {
  const p = el instanceof HTMLSelectElement ? HTMLSelectElement.prototype : el instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
  Object.getOwnPropertyDescriptor(p, "value").set.call(el, v);
  el.dispatchEvent(new Event(el instanceof HTMLSelectElement ? "change" : "input", { bubbles: true }));
};
// Texto da interface em pt-BR -> idioma atual (TR vem de wd.py). Sem valor exato,
// usa o texto mais curto que começa com ele (rótulos com atalho ou reticências).
const tr = (s) => {
  if (s in TR) return TR[s];
  const k = Object.keys(TR).filter((x) => x.startsWith(s)).sort((a, b) => a.length - b.length)[0];
  return k ? TR[k] : s;
};
const visivel = (e) => e.offsetParent !== null && !e.closest(".vista.oculta");
const aba = (id) => $$("#faixa-aba-" + id).find(visivel).click();
// Botão da faixa pela dica (title) ou pelo rótulo visível, no idioma atual.
const achar = (t) => {
  t = tr(t);
  const bs = $$(".faixa-painel button").filter(visivel);
  return bs.find((b) => b.title === t || b.title.startsWith(t)) ?? bs.find((b) => b.textContent.trim() === t);
};
const bt = (t) => {
  const b = achar(t);
  if (!b) throw new Error("sem botão " + tr(t));
  b.click();
  return true;
};
const porTexto = (sel, txt) => $$(sel).find((e) => e.textContent.trim().includes(tr(txt)));
