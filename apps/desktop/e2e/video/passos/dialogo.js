// SPDX-License-Identifier: GPL-3.0-or-later
// Fecha diálogos abertos e abre outro: window.__aba / window.__botao definidos antes.
for (const b of $$(".organizar-barra button")) if (b.textContent.includes(tr("Cancelar"))) b.click();
document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
await espera(600);
aba(window.__aba);
await espera(500);
bt(window.__botao);
await espera(1500);
return $$('[role="dialog"]').map((d) => d.getAttribute("aria-label") || d.querySelector("h2")?.textContent);
