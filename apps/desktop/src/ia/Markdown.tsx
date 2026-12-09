// SPDX-License-Identifier: GPL-3.0-or-later
// Exibe a resposta da IA formatada: títulos, negrito, itálico, listas e citações
// de página clicáveis. Só o Markdown simples que o assistente é instruído a usar;
// nada é interpretado como HTML.
import type { ReactNode } from "react";

export type AoCitar = (paginas: number[], trecho: string, contexto: string) => void;

/** Citações de relatório, "[T3]": rótulo e dica de cada trecho, e o clique. */
export interface Trechos {
  rotulos: Map<string, { rotulo: string; dica: string }>;
  aoAbrir: (id: string) => void;
}

/** Citações "[p. 3]", "[p. 3, 5]", "[p. 3-5]" e "[p. 3: "trecho"]". */
const CITACAO = /\[p\.\s*\d+(?:\s*[,–-]\s*\d+)*(?:\s*:[^\]\n]*)?\]/g;
const PARTES_CITACAO = /^\[p\.\s*([\d\s,–-]+?)\s*(?::\s*(.*))?\]$/;

/** Citação, negrito, código e itálico, nesta ordem de preferência. */
const INLINE =
  /(\[p\.\s*\d+(?:\s*[,–-]\s*\d+)*(?:\s*:[^\]\n]*)?\])|\[(T\d+)\]|\*\*(.+?)\*\*|__(.+?)__|`([^`\n]+)`|\*(?![\s*])([^*\n]+?)\*|(?<![\p{L}\d_])_(?![\s_])([^_\n]+?)_(?![\p{L}\d_])/gu;

/** Páginas citadas, em base 0. */
function paginasCitadas(lista: string): number[] {
  const paginas: number[] = [];
  for (const parte of lista.split(",")) {
    const [ini, fim = ini] = parte.split(/[–-]/).map((n) => Number(n.trim()));
    for (let p = ini; p <= Math.min(fim, ini + 50); p++) paginas.push(p - 1);
  }
  return paginas;
}

/**
 * Para cada citação da linha, o texto que a antecede desde a citação anterior:
 * é por ele que se acha o trecho quando a IA não o copiou. Citações seguidas
 * compartilham o mesmo texto.
 */
function contextos(linha: string): string[] {
  const saida: string[] = [];
  let ultimo = 0;
  let anterior = "";
  for (const m of linha.matchAll(CITACAO)) {
    const antes = linha.slice(ultimo, m.index);
    if (/[\p{L}\d]/u.test(antes)) anterior = antes;
    saida.push(anterior);
    ultimo = m.index + m[0].length;
  }
  return saida;
}

class Linha {
  private n = 0;
  private readonly ctx: string[];
  constructor(
    texto: string,
    private readonly aoCitar: AoCitar,
    private readonly trechos?: Trechos,
  ) {
    this.ctx = contextos(texto);
  }

  citacao(bruto: string, key: string): ReactNode {
    const contexto = this.ctx[this.n++] ?? "";
    const m = PARTES_CITACAO.exec(bruto);
    if (!m) return bruto;
    const paginas = paginasCitadas(m[1]);
    const trecho = (m[2] ?? "").replace(/^["“”']+|["“”']+$/g, "").trim();
    return (
      <button
        key={key}
        type="button"
        className="ia-pagina"
        title={trecho || undefined}
        onClick={() => this.aoCitar(paginas, trecho, contexto)}
      >
        p. {m[1].trim()}
      </button>
    );
  }

  inline(texto: string, chave: string): ReactNode[] {
    const saida: ReactNode[] = [];
    let pos = 0;
    let i = 0;
    for (const m of texto.matchAll(INLINE)) {
      if (m.index > pos) saida.push(texto.slice(pos, m.index));
      const key = `${chave}.${i++}`;
      const [, citacao, trecho, negrito, negrito2, codigo, italico, italico2] = m;
      if (citacao) saida.push(this.citacao(citacao, key));
      else if (trecho) {
        const info = this.trechos?.rotulos.get(trecho);
        saida.push(
          info ? (
            <button key={key} type="button" className="ia-pagina" title={info.dica} onClick={() => this.trechos?.aoAbrir(trecho)}>
              {info.rotulo}
            </button>
          ) : (
            `[${trecho}]`
          ),
        );
      }
      else if (negrito ?? negrito2) saida.push(<strong key={key}>{this.inline(negrito ?? negrito2, key)}</strong>);
      else if (codigo) saida.push(<code key={key}>{codigo}</code>);
      else saida.push(<em key={key}>{this.inline(italico ?? italico2, key)}</em>);
      pos = m.index + m[0].length;
    }
    if (pos < texto.length) saida.push(texto.slice(pos));
    return saida;
  }
}

type Bloco =
  | { tipo: "titulo"; nivel: number; texto: string }
  | { tipo: "paragrafo" | "citacao"; linhas: string[] }
  | { tipo: "lista"; numerada: boolean; inicio: number; itens: { texto: string; recuo: number }[] }
  | { tipo: "regra" }
  | { tipo: "linha" };

function blocos(texto: string): Bloco[] {
  const saida: Bloco[] = [];
  const ultimo = () => saida.at(-1);
  for (const bruta of texto.replace(/\r/g, "").split("\n")) {
    const linha = bruta.trimEnd();
    let m: RegExpExecArray | null;
    if (!linha.trim()) {
      saida.push({ tipo: "linha" });
    } else if ((m = /^\s{0,3}(#{1,6})\s+(.+?)\s*#*$/.exec(linha))) {
      saida.push({ tipo: "titulo", nivel: m[1].length, texto: m[2] });
    } else if (/^\s{0,3}([-*_])(\s*\1){2,}\s*$/.test(linha)) {
      saida.push({ tipo: "regra" });
    } else if ((m = /^(\s*)(?:[-*+•]|(\d+)[.)])\s+(.*)$/.exec(linha))) {
      const numerada = m[2] !== undefined;
      const recuo = Math.min(3, Math.floor(m[1].replace(/\t/g, "  ").length / 2));
      const b = ultimo();
      const item = { texto: m[3], recuo };
      if (b?.tipo === "lista" && (b.numerada === numerada || recuo > 0)) b.itens.push(item);
      else saida.push({ tipo: "lista", numerada, inicio: numerada ? Number(m[2]) : 1, itens: [item] });
    } else if ((m = /^\s*>\s?(.*)$/.exec(linha))) {
      const b = ultimo();
      if (b?.tipo === "citacao") b.linhas.push(m[1]);
      else saida.push({ tipo: "citacao", linhas: [m[1]] });
    } else {
      const b = ultimo();
      // Linha seguinte de um item de lista (continuação do mesmo item).
      if (b?.tipo === "lista" && /^\s{2,}/.test(bruta)) b.itens[b.itens.length - 1].texto += " " + linha.trim();
      else if (b?.tipo === "paragrafo") b.linhas.push(linha);
      else saida.push({ tipo: "paragrafo", linhas: [linha] });
    }
  }
  return saida.filter((b) => b.tipo !== "linha");
}

function comQuebras(linhas: string[], aoCitar: AoCitar, chave: string, trechos?: Trechos): ReactNode[] {
  return linhas.flatMap((l, i) => {
    const conteudo = new Linha(l, aoCitar, trechos).inline(l, `${chave}.${i}`);
    return i ? [<br key={`${chave}.br${i}`} />, ...conteudo] : conteudo;
  });
}

export default function Markdown({ texto, aoCitar, trechos }: { texto: string; aoCitar: AoCitar; trechos?: Trechos }) {
  return (
    <div className="ia-markdown">
      {blocos(texto).map((b, i) => {
        const k = String(i);
        switch (b.tipo) {
          case "titulo":
            return b.nivel <= 2 ? (
              <h3 key={k}>{new Linha(b.texto, aoCitar, trechos).inline(b.texto, k)}</h3>
            ) : (
              <h4 key={k}>{new Linha(b.texto, aoCitar, trechos).inline(b.texto, k)}</h4>
            );
          case "lista": {
            const itens = b.itens.map((it, j) => (
              <li key={j} className={it.recuo ? `recuo-${it.recuo}` : undefined}>
                {new Linha(it.texto, aoCitar, trechos).inline(it.texto, `${k}.${j}`)}
              </li>
            ));
            return b.numerada ? (
              <ol key={k} start={b.inicio}>
                {itens}
              </ol>
            ) : (
              <ul key={k}>{itens}</ul>
            );
          }
          case "regra":
            return <hr key={k} />;
          case "citacao":
            return <blockquote key={k}>{comQuebras(b.linhas, aoCitar, k, trechos)}</blockquote>;
          default:
            return b.tipo === "paragrafo" ? <p key={k}>{comQuebras(b.linhas, aoCitar, k, trechos)}</p> : null;
        }
      })}
    </div>
  );
}
