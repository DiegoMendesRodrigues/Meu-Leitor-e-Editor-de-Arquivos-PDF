// SPDX-License-Identifier: GPL-3.0-or-later
// Cena "Organizar páginas": abre o organizador e marca a página 5.
valor($("select[aria-label=Zoom]"), "pagina");
aba("paginas");
await espera(400);
bt("Organizar páginas");
await espera(2500);
const folhas = $$(".organizar-grade > li");
return [folhas.length, $$(".organizar-barra button").map((b) => b.textContent.trim() || b.title)];
