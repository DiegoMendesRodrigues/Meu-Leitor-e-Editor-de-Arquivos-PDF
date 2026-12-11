// SPDX-License-Identifier: GPL-3.0-or-later
// Cena Segurança: relatório na página 4, ferramenta Tarjar.
document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
await espera(500);
$$(".abas .aba-doc")[0].querySelector("button").click();
await espera(1200);
valor($$("select[aria-label=Zoom]").find(visivel), "125");
await espera(1200);
const pag = $$(`input[aria-label="${tr("Página")}"]`).find(visivel);
valor(pag, "4");
pag.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
await espera(1500);
aba("proteger");
await espera(300);
bt("Apagar ou tarjar");
await espera(1200);
const campo = $$("input").filter(visivel).find((i) => (i.placeholder || "").startsWith(tr("Marcar todas")));
campo.id = "marcar-v";
return [campo.placeholder, $$(`input[aria-label="${tr("Página")}"]`).find(visivel).value];
