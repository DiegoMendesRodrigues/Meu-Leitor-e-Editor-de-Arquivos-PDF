// SPDX-License-Identifier: GPL-3.0-or-later
import { describe, expect, it } from "vitest";
import textos from "./pt-BR.json";
import { dataPdf, formatarTamanho, idiomaDoSistema, mudarIdioma, t } from "./index";

mudarIdioma("pt-BR");

describe("textos em português", () => {
  it("não tem textos vazios", () => {
    for (const [chave, valor] of Object.entries(textos)) expect(valor.trim(), chave).not.toBe("");
  });

  it("substitui os parâmetros", () => {
    expect(t("app.versao", { versao: "1.0.0" })).toBe("Versão 1.0.0");
  });

  it("formata tamanhos de arquivo", () => {
    expect(formatarTamanho(512)).toBe("512 B");
    expect(formatarTamanho(1536)).toBe("1,5 KB");
    expect(formatarTamanho(5 * 1024 ** 2)).toBe("5 MB");
  });

  it("lê datas no formato do PDF", () => {
    expect(dataPdf("D:20261207153000-03'00'")?.toISOString()).toBe("2026-12-07T18:30:00.000Z");
    expect(dataPdf("D:2026")?.getUTCFullYear()).toBe(2026);
    expect(dataPdf("lixo")).toBeNull();
  });
});

describe("idioma do sistema", () => {
  it("escolhe entre os seis idiomas e cai no inglês", () => {
    expect(idiomaDoSistema(["pt-BR"])).toBe("pt-BR");
    expect(idiomaDoSistema(["pt"])).toBe("pt-BR");
    expect(idiomaDoSistema(["pt-PT", "en"])).toBe("pt-PT");
    expect(idiomaDoSistema(["de-AT"])).toBe("de");
    expect(idiomaDoSistema(["fr_CA"])).toBe("fr");
    expect(idiomaDoSistema(["ja-JP", "es-MX"])).toBe("es");
    expect(idiomaDoSistema(["ja-JP", "zh-CN"])).toBe("en");
  });
});
