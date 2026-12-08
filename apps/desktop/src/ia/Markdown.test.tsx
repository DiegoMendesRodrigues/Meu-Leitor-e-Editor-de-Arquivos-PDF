// SPDX-License-Identifier: GPL-3.0-or-later
import { describe, expect, it, vi } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import Markdown from "./Markdown";

const html = (texto: string) => renderToStaticMarkup(<Markdown texto={texto} aoCitar={vi.fn()} />);

describe("Markdown da IA", () => {
  it("formata negrito, itálico e código sem mostrar os asteriscos", () => {
    const saida = html("Texto **forte**, *leve*, _também_ e `código`.");
    expect(saida).toContain("<strong>forte</strong>");
    expect(saida).toContain("<em>leve</em>");
    expect(saida).toContain("<em>também</em>");
    expect(saida).toContain("<code>código</code>");
    expect(saida).not.toContain("*");
  });

  it("não confunde sublinhado no meio de palavras com itálico", () => {
    expect(html("arquivo_de_teste.pdf")).not.toContain("<em>");
  });

  it("monta títulos e listas", () => {
    const saida = html("## Resumo\n\n- um\n- dois\n\n1. primeiro\n2. segundo");
    expect(saida).toMatch(/<h\d[^>]*>Resumo<\/h\d>/);
    expect(saida.match(/<li/g)).toHaveLength(4);
    expect(saida).toContain("<ul");
    expect(saida).toContain("<ol");
  });

  it("não interpreta HTML", () => {
    const saida = html("<script>alert(1)</script>");
    expect(saida).not.toContain("<script>");
    expect(saida).toContain("&lt;script&gt;");
  });

  it("transforma citações de página em botões", () => {
    const saida = html('O prazo é de 30 dias [p. 3: "trinta dias"] e [p. 4-5].');
    expect(saida.match(/class="ia-pagina"/g)).toHaveLength(2);
    expect(saida).toContain("p. 3</button>");
    expect(saida).toContain("p. 4-5</button>");
    expect(saida).toContain('title="trinta dias"');
  });
});
