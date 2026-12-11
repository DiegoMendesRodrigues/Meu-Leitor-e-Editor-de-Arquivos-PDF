// SPDX-License-Identifier: GPL-3.0-or-later
valor($("select[aria-label=Zoom]"), "pagina");
await espera(800);
return $$(".trilho button").map((b) => b.title);
