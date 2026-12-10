// SPDX-License-Identifier: GPL-3.0-or-later
// Abre o Manual do usuário numa janela própria (ou traz a que já está aberta).
import { WebviewWindow } from "@tauri-apps/api/webviewWindow";
import { idioma, t, type Idioma } from "../i18n";

const ROTULO = "manual";

/** Arquivo do manual em cada idioma; pt-BR é o index.html. */
export function arquivoManual(id: Idioma): string {
  return id === "pt-BR" ? "index.html" : `index.${id}.html`;
}

/** `secao`: âncora do manual (por exemplo "assinar"), para abrir já no assunto. */
export async function abrirManual(secao?: string): Promise<void> {
  const url = `/manual/${arquivoManual(idioma())}${secao ? `#${secao}` : ""}`;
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
