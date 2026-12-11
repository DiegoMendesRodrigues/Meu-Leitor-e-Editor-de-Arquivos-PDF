// SPDX-License-Identifier: GPL-3.0-or-later
// Cena IA: assistente com o modelo local (Ollama, llama3.1) resumindo o relatório.
document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
await espera(500);
valor($$("select[aria-label=Zoom]").find(visivel), "pagina");
await espera(800);
const v = $$(".vista:not(.oculta)")[0];
v.querySelector(".area").scrollTop = [...v.querySelectorAll("div.pagina")][1].offsetTop - 10;
aba("ferramentas");
await espera(400);
bt("Assistente de IA");
await espera(1200);
const local = $$(".ia-provedor button").filter(visivel).pop();
local.click();
await espera(800);
const p = $$(".painel-ia").find(visivel);
return [p.innerText.slice(0, 600), [...p.querySelectorAll("button")].map((b) => b.textContent.trim())];
