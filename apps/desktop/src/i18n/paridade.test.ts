// SPDX-License-Identifier: GPL-3.0-or-later
// Todos os idiomas têm as mesmas chaves e os mesmos parâmetros do pt-BR.
import { describe, expect, it } from "vitest";
import ptBR from "./pt-BR.json";
import ptPT from "./pt-PT.json";
import en from "./en.json";
import es from "./es.json";
import fr from "./fr.json";
import de from "./de.json";

const parametros = (s: string) => [...s.matchAll(/\{(\w+)\}/g)].map((m) => m[1]).sort();
const outros: Record<string, Record<string, string>> = { "pt-PT": ptPT, en, es, fr, de };

describe.each(Object.entries(outros))("textos em %s", (_, textos) => {
  it("tem exatamente as chaves do pt-BR", () => {
    expect(Object.keys(textos).sort()).toEqual(Object.keys(ptBR).sort());
  });

  it("mantém os parâmetros e não tem textos vazios", () => {
    for (const [chave, original] of Object.entries(ptBR)) {
      const traduzido = textos[chave] ?? "";
      expect(traduzido.trim(), chave).not.toBe("");
      expect(parametros(traduzido), chave).toEqual(parametros(original));
    }
  });
});
