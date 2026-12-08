// SPDX-License-Identifier: GPL-3.0-or-later
// Ações de edição compartilhadas: salvar, mensagens de erro e coordenadas.
import { ask, message, save } from "@tauri-apps/plugin-dialog";
import { api, ehErroPdf, type DocumentInfo, type PageSize, type Rect } from "../api";
import { t, temChave } from "../i18n";

export const FILTRO_PDF = [{ name: "Documentos PDF", extensions: ["pdf"] }];

export const FILTRO_IMAGEM = [{ name: "Imagens", extensions: ["png", "jpg", "jpeg"] }];

export function mensagemErro(e: unknown): string {
  if (ehErroPdf(e)) {
    const chave = `erro.${e.code}`;
    return temChave(chave) ? t(chave, { detalhe: e.detail }) : `${t("erro.outro")} ${e.detail}`;
  }
  return `${t("erro.outro")} ${String(e)}`;
}

export async function mostrarErro(e: unknown): Promise<void> {
  await message(mensagemErro(e), { title: t("app.nome"), kind: "error" });
}

/** Salva no próprio arquivo ou pergunta onde. Devolve `null` se não salvou. */
export async function salvarDocumento(doc: DocumentInfo, comoNovo: boolean): Promise<DocumentInfo | null> {
  if (doc.signed) {
    const seguir = await ask(t("salvar.assinado"), { title: t("barra.salvar"), kind: "warning" });
    if (!seguir) return null;
  }
  let destino: string | null = null;
  if (comoNovo || doc.ignoredData !== null) {
    destino = await save({
      defaultPath: doc.path.replace(/\.(x?fdf)$/i, ".pdf"),
      filters: FILTRO_PDF,
      title: t("barra.salvarComo"),
    });
    if (!destino) return null;
  }
  try {
    return await api.salvar(doc.id, destino);
  } catch (e) {
    await mostrarErro(e);
    return null;
  }
}

/** Se houver alterações, pergunta se podem ser descartadas. */
export async function podeDescartar(doc: DocumentInfo | null | undefined): Promise<boolean> {
  if (!doc?.modified) return true;
  return ask(t("salvar.descartar", { arquivo: doc.fileName }), {
    title: t("app.nome"),
    kind: "warning",
    okLabel: t("salvar.descartarBotao"),
    cancelLabel: t("senha.cancelar"),
  });
}

/** Ponto da tela (relativo à página exibida, em pontos) no espaço sem rotação. */
export function paraPagina(u: number, v: number, p: PageSize): [number, number] {
  switch (p.rotation) {
    case 90:
      return [v, p.height - u];
    case 180:
      return [p.width - u, p.height - v];
    case 270:
      return [p.width - v, u];
    default:
      return [u, v];
  }
}

export function retangulo(a: [number, number], b: [number, number]): Rect {
  return [Math.min(a[0], b[0]), Math.min(a[1], b[1]), Math.abs(a[0] - b[0]), Math.abs(a[1] - b[1])];
}

/** Data atual no formato do PDF, no fuso de São Paulo (UTC−3). */
export function dataAtualPdf(): string {
  const d = new Date(Date.now() - 3 * 3600_000).toISOString().replace(/\D/g, "").slice(0, 14);
  return `D:${d}-03'00'`;
}

/** Retângulos do texto selecionado, agrupados por página. */
export function selecaoPorPagina(
  paginas: (HTMLElement | null)[],
  tamanhos: PageSize[],
  escala: number,
): Map<number, Rect[]> {
  const mapa = new Map<number, Rect[]>();
  const selecao = window.getSelection();
  if (!selecao || selecao.isCollapsed) return mapa;
  for (let i = 0; i < selecao.rangeCount; i++) {
    for (const r of selecao.getRangeAt(i).getClientRects()) {
      if (r.width < 2 || r.height < 2) continue;
      const x = r.left + r.width / 2;
      const y = r.top + r.height / 2;
      const indice = paginas.findIndex((el) => {
        const c = el?.isConnected ? el.getBoundingClientRect() : null;
        return !!c && x >= c.left && x <= c.right && y >= c.top && y <= c.bottom;
      });
      // Ignora o retângulo do contêiner inteiro da página.
      if (indice < 0 || r.height > paginas[indice]!.getBoundingClientRect().height / 2) continue;
      const c = paginas[indice]!.getBoundingClientRect();
      const ponto = (px: number, py: number) =>
        paraPagina((px - c.left) / escala, (py - c.top) / escala, tamanhos[indice]);
      const lista = mapa.get(indice) ?? [];
      const novo = retangulo(ponto(r.left, r.top), ponto(r.right, r.bottom));
      // O navegador devolve retângulos repetidos para o mesmo trecho.
      if (!lista.some((o) => o.every((v, k) => Math.abs(v - novo[k]) < 1))) lista.push(novo);
      mapa.set(indice, lista);
    }
  }
  return mapa;
}
