// SPDX-License-Identifier: GPL-3.0-or-later
// Assinatura simples digitada (nunca usa modelos salvos do usuário).
bt("Editar texto e imagens");
await espera(800);
bt("Preencher");
await espera(1000);
const termo = $$('input[aria-label=termo]').find(visivel);
if (termo && !termo.checked) termo.click();
await espera(500);
aba("proteger");
await espera(400);
bt("Assinar (assinatura simples)");
await espera(1200);
const d = $$("[role=dialog]").filter(visivel)[0];
// Esconde a lista de modelos guardados (só na tela; nada é apagado).
for (const li of d.querySelectorAll("li")) li.style.visibility = "hidden";
porTexto("[role=dialog] label", "Digitar").click();
await espera(500);
return [...d.querySelectorAll("button")].map((b) => b.textContent.trim());
