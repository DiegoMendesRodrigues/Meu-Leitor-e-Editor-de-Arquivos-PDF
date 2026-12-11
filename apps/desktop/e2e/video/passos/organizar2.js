// SPDX-License-Identifier: GPL-3.0-or-later
// Move a página 5 para antes da 4 e gira a página 3, deixando-a marcada.
const folhas = () => $$(".organizar-grade > li");
folhas()[4].querySelector('button[aria-label]').click();
await espera(800);
const alvo = folhas()[2];
alvo.querySelector(".miniatura").dispatchEvent(new PointerEvent("pointerdown", { bubbles: true }));
alvo.querySelector(".miniatura").dispatchEvent(new PointerEvent("pointerup", { bubbles: true }));
alvo.querySelector(".miniatura").click();
await espera(500);
porTexto(".organizar-barra button", "Girar à direita").click();
await espera(1500);
return folhas().map((l) => l.className + ":" + l.querySelector(".miniatura").className);
