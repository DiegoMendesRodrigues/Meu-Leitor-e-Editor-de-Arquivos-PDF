// SPDX-License-Identifier: GPL-3.0-or-later
porTexto("button", "Marcar").click();
await espera(1200);
const c = $$("input").filter(visivel).find((i) => (i.placeholder || "").startsWith(tr("Marcar todas")));
valor(c, "");
await espera(300);
return 1;
