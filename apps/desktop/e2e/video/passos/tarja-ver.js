// SPDX-License-Identifier: GPL-3.0-or-later
// Escolhe "Tarja preta" e rola até as marcas da página 4.
const sel = $$("select").filter(visivel).find((s) => [...s.options].some((o) => o.text.includes(tr("Tarja preta"))));
valor(sel, [...sel.options].find((o) => o.text.includes(tr("Tarja preta"))).value);
await espera(500);
const v = $$(".vista:not(.oculta)")[0];
const paginas = [...v.querySelectorAll("div.pagina")];
const p4 = paginas[3];
const area = v.querySelector(".area");
area.scrollTop = p4.offsetTop + (window.__desloc ?? 380);
await espera(1500);
return [paginas.length, p4.getAttribute("aria-label")];
