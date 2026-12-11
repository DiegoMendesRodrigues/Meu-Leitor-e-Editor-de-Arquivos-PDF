// SPDX-License-Identifier: GPL-3.0-or-later
// Cena OCR: documento digitalizado aberto e o diálogo de reconhecimento.
await espera(1000);
valor($("select[aria-label=Zoom]"), "pagina");
await espera(1200);
aba("converter");
await espera(500);
return $$(".faixa-painel button").map((b) => b.title);
