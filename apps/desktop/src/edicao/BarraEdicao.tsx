// SPDX-License-Identifier: GPL-3.0-or-later
// Barra de ferramentas de marcação e edição, com rótulos.
import {
  BadgeCheck,
  Circle,
  Crop,
  FileArchive,
  FileKey,
  Highlighter,
  Image,
  ImagePlus,
  Info,
  Link,
  MessageSquare,
  MousePointer2,
  PanelTop,
  Pencil,
  RotateCw,
  Shapes,
  Signature,
  Square,
  SquarePlus,
  Stamp,
  Strikethrough,
  TextCursorInput,
  Type,
  Underline,
} from "lucide-react";
import type { DocumentInfo, TipoAnotacao } from "../api";
import { t, type Chave } from "../i18n";
import Menu from "../componentes/Menu";
import type { Ferramenta } from "./CamadaDesenho";

export type Dialogo = "organizar" | "corte" | "compactar" | "proteger" | "cabecalho" | "marca" | "assinatura" | "exportar" | "ocr" | "pdfa" | "higienizar" | "certificado" | "validar" | "comparar" | "sensiveis" | "acessibilidade" | "padroes";

/** O que a tela inicial pede ao abrir um documento. */
export type Acao = Dialogo | "objetos" | "ia";

interface Props {
  doc: DocumentInfo;
  ferramenta: Ferramenta | null;
  cor: string;
  aoCor: (cor: string) => void;
  aoFerramenta: (f: Ferramenta | null) => void;
  aoMarcar: (tipo: TipoAnotacao) => void;
  aoGirar: () => void;
  aoDialogo: (d: Dialogo) => void;
  aoPropriedades: () => void;
}

export default function BarraEdicao(p: Props) {
  const bloqueado = p.doc.protected;
  const botao = (rotulo: Chave, Icone: typeof Type, acao: () => void, ligado?: boolean, desabilitado = bloqueado, dica?: Chave) => (
    <button
      type="button"
      className={ligado ? "acao ligado" : "acao"}
      // Não desfaz a seleção de texto antes de marcar.
      onMouseDown={(e) => e.preventDefault()}
      onClick={acao}
      disabled={desabilitado}
      aria-pressed={ligado}
      title={dica && t(dica)}
    >
      <Icone size={18} aria-hidden />
      {t(rotulo)}
    </button>
  );
  const soIcone = (rotulo: Chave, Icone: typeof Type, acao: () => void, ligado?: boolean, desabilitado = bloqueado) => (
    <button
      type="button"
      className={ligado ? "acao ligado" : "acao"}
      onMouseDown={(e) => e.preventDefault()}
      onClick={acao}
      disabled={desabilitado}
      aria-pressed={ligado}
      aria-label={t(rotulo)}
      title={t(rotulo)}
    >
      <Icone size={18} aria-hidden />
    </button>
  );
  const ferramenta = (id: Ferramenta, rotulo: Chave, Icone: typeof Type) =>
    botao(rotulo, Icone, () => p.aoFerramenta(p.ferramenta === id ? null : id), p.ferramenta === id);
  const item = (rotulo: Chave, Icone: typeof Type, acao: () => void) => ({
    rotulo: t(rotulo),
    icone: <Icone size={17} aria-hidden />,
    acao,
    desabilitado: bloqueado,
  });
  const usar = (f: Ferramenta) => () => p.aoFerramenta(f);
  const abrir = (d: Dialogo) => () => p.aoDialogo(d);

  return (
    <div className="barra-edicao" role="toolbar" aria-label={t("barra.edicao")}>
      {soIcone("ferr.selecionar", MousePointer2, () => p.aoFerramenta(null), p.ferramenta === null, false)}
      {soIcone("ferr.texto", TextCursorInput, () => p.aoFerramenta(p.ferramenta === "objetos" ? null : "objetos"), p.ferramenta === "objetos")}
      {soIcone("ferr.adicionarTexto", Type, () => p.aoFerramenta(p.ferramenta === "texto" ? null : "texto"), p.ferramenta === "texto")}
      {soIcone("ferr.desenhar", Pencil, () => p.aoFerramenta(p.ferramenta === "desenho" ? null : "desenho"), p.ferramenta === "desenho")}
      {botao("ferr.realcar", Highlighter, () => p.aoMarcar("highlight"))}
      <input type="color" value={p.cor} onChange={(e) => p.aoCor(e.target.value)} aria-label={t("barra.cor")} title={t("barra.cor")} />
      {soIcone("ferr.sublinhar", Underline, () => p.aoMarcar("underline"))}
      {soIcone("ferr.tachar", Strikethrough, () => p.aoMarcar("strikeOut"))}
      <span className="separador" />
      {ferramenta("nota", "ferr.comentario", MessageSquare)}
      <Menu
        rotulo={t("ferr.forma")}
        titulo={t("ferr.forma")}
        icone={<Shapes size={18} aria-hidden />}
        ligado={p.ferramenta === "retangulo" || p.ferramenta === "elipse"}
        itens={[item("anot.Square", Square, usar("retangulo")), item("anot.Circle", Circle, usar("elipse"))]}
      />
      <Menu
        rotulo={t("ferr.inserir")}
        titulo={t("ferr.inserir")}
        icone={<ImagePlus size={18} aria-hidden />}
        ligado={p.ferramenta === "imagem" || p.ferramenta === "link" || p.ferramenta === "campo"}
        itens={[
          item("barra.imagem", Image, usar("imagem")),
          item("link.titulo", Link, usar("link")),
          item("campo.titulo", SquarePlus, usar("campo")),
          item("cabecalho.titulo", PanelTop, abrir("cabecalho")),
          item("marca.titulo", Stamp, abrir("marca")),
        ]}
      />
      <Menu
        rotulo={t("ferr.assinar")}
        titulo={t("ferr.assinar")}
        icone={<Signature size={18} aria-hidden />}
        ligado={p.ferramenta === "assinar"}
        itens={[
          item("assinatura.titulo", Signature, abrir("assinatura")),
          item("certificado.titulo", FileKey, abrir("certificado")),
          item("validar.titulo", BadgeCheck, abrir("validar")),
        ]}
      />
      <span className="separador" />
      {soIcone("barra.girar", RotateCw, p.aoGirar)}
      {botao("ferr.cortar", Crop, abrir("corte"), undefined, bloqueado, "corte.titulo")}
      {botao("compactar.titulo", FileArchive, abrir("compactar"))}
      {soIcone("barra.propriedades", Info, p.aoPropriedades, undefined, false)}
      {bloqueado && <span className="dica">{t("barra.protegido")}</span>}
    </div>
  );
}
