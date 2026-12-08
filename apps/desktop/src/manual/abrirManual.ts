// SPDX-License-Identifier: GPL-3.0-or-later
// Abre o Manual do usuário numa janela própria (ou traz a que já está aberta).
import { WebviewWindow } from "@tauri-apps/api/webviewWindow";
import { t } from "../i18n";

const ROTULO = "manual";

/** `secao`: âncora do manual (por exemplo "assinar"), para abrir já no assunto. */
export async function abrirManual(secao?: string): Promise<void> {
  const url = `/manual/index.html${secao ? `#${secao}` : ""}`;
  const aberta = await WebviewWindow.getByLabel(ROTULO);
  if (aberta) {
    await aberta.unminimize();
    await aberta.setFocus();
    return;
  }
  new WebviewWindow(ROTULO, {
    url,
    title: t("manual.titulo"),
    width: 1100,
    height: 780,
    minWidth: 640,
    minHeight: 480,
    center: true,
  });
}
