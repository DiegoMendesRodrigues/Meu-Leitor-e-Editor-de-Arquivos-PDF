// SPDX-License-Identifier: GPL-3.0-or-later
// Desfaz a edição anterior, fecha o painel lateral, aproxima a página 2 e centraliza a linha.
const desfazer = $$("button").find((b) => b.title.startsWith(tr("Desfazer")));
if (desfazer && !desfazer.disabled) desfazer.click();
await espera(1500);
const fechar = $(".painel-topo button");
if (fechar && !$(".painel").hidden) fechar.click();
await espera(500);
valor($("select[aria-label=Zoom]"), "125");
await espera(1500);
const o = $(`.objeto.texto[title^="${window.__linha ?? "Nossas atividades"}"]`);
o.scrollIntoView({ block: "center", inline: "center" });
await espera(400);
for (const el of $$("*")) if (el.scrollWidth > el.clientWidth + 5 && getComputedStyle(el).overflowX !== "visible") el.scrollLeft = (el.scrollWidth - el.clientWidth) / 2;
await espera(1200);
return o.title;
