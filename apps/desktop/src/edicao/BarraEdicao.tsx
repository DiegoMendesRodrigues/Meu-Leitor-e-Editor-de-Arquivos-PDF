// SPDX-License-Identifier: GPL-3.0-or-later
import {
  Circle,
  Crop,
  Download,
  FileArchive,
  FileOutput,
  Archive,
  ScanText,
  FormInput,
  Image,
  Link,
  MousePointerClick,
  PanelTop,
  Signature,
  SquarePlus,
  Stamp,
  Type,
  Highlighter,
  LayoutGrid,
  Lock,
  Pencil,
  Redo2,
  RotateCw,
  Save,
  SaveAll,
  Square,
  StickyNote,
  Strikethrough,
  Underline,
  Undo2,
  BadgeCheck,
  Eraser,
  FileKey,
  GitCompare,
  RectangleHorizontal,
} from "lucide-react";
import type { DocumentInfo, TipoAnotacao } from "../api";
import { t, type Chave } from "../i18n";
import type { Ferramenta } from "./CamadaDesenho";

export type Dialogo = "organizar" | "corte" | "compactar" | "proteger" | "cabecalho" | "marca" | "assinatura" | "exportar" | "ocr" | "pdfa" | "higienizar" | "certificado" | "validar" | "comparar";

interface Props {
  doc: DocumentInfo;
  ferramenta: Ferramenta | null;
  cor: string;
  aoCor: (cor: string) => void;
  aoFerramenta: (f: Ferramenta | null) => void;
  aoMarcar: (tipo: TipoAnotacao) => void;
  aoSalvar: (comoNovo: boolean) => void;
  aoHistorico: (refazer: boolean) => void;
  aoGirar: () => void;
  aoDialogo: (d: Dialogo) => void;
  aoExportarDados: () => void;
}

export default function BarraEdicao(p: Props) {
  const bloqueado = p.doc.protected;
  const botao = (rotulo: Chave, Icone: typeof Save, acao: () => void, desabilitado = false, ligado?: boolean) => (
    <button
      type="button"
      className={ligado ? "icone ligado" : "icone"}
      // Não desfaz a seleção de texto antes de marcar.
      onMouseDown={(e) => e.preventDefault()}
      onClick={acao}
      disabled={desabilitado}
      title={t(rotulo)}
      aria-label={t(rotulo)}
      aria-pressed={ligado}
    >
      <Icone size={18} />
    </button>
  );
  const ferramenta = (id: Ferramenta, rotulo: Chave, Icone: typeof Save) =>
    botao(rotulo, Icone, () => p.aoFerramenta(p.ferramenta === id ? null : id), bloqueado, p.ferramenta === id);

  return (
    <div className="barra-edicao" role="toolbar" aria-label={t("barra.edicao")}>
      {botao("barra.salvar", Save, () => p.aoSalvar(false), !p.doc.modified)}
      {botao("barra.salvarComo", SaveAll, () => p.aoSalvar(true), bloqueado)}
      {botao("barra.desfazer", Undo2, () => p.aoHistorico(false), !p.doc.canUndo)}
      {botao("barra.refazer", Redo2, () => p.aoHistorico(true), !p.doc.canRedo)}
      <span className="separador" />
      {botao("anot.Highlight", Highlighter, () => p.aoMarcar("highlight"), bloqueado)}
      {botao("anot.Underline", Underline, () => p.aoMarcar("underline"), bloqueado)}
      {botao("anot.Strikeout", Strikethrough, () => p.aoMarcar("strikeOut"), bloqueado)}
      {ferramenta("nota", "anot.Text", StickyNote)}
      {ferramenta("desenho", "anot.Ink", Pencil)}
      {ferramenta("retangulo", "anot.Square", Square)}
      {ferramenta("elipse", "anot.Circle", Circle)}
      <input type="color" value={p.cor} onChange={(e) => p.aoCor(e.target.value)} aria-label={t("barra.cor")} title={t("barra.cor")} />
      <span className="separador" />
      {ferramenta("objetos", "barra.editarObjetos", MousePointerClick)}
      {ferramenta("texto", "texto.novo", Type)}
      {ferramenta("imagem", "barra.imagem", Image)}
      {ferramenta("link", "link.titulo", Link)}
      {botao("assinatura.titulo", Signature, () => p.aoDialogo("assinatura"), bloqueado, p.ferramenta === "assinar")}
      {botao("cabecalho.titulo", PanelTop, () => p.aoDialogo("cabecalho"), bloqueado)}
      {botao("marca.titulo", Stamp, () => p.aoDialogo("marca"), bloqueado)}
      <span className="separador" />
      {ferramenta("formulario", "barra.preencher", FormInput)}
      {ferramenta("campo", "campo.titulo", SquarePlus)}
      {botao("barra.exportarDados", Download, p.aoExportarDados, bloqueado)}
      <span className="separador" />
      {botao("barra.organizar", LayoutGrid, () => p.aoDialogo("organizar"), bloqueado)}
      {botao("barra.girar", RotateCw, p.aoGirar, bloqueado)}
      {botao("corte.titulo", Crop, () => p.aoDialogo("corte"), bloqueado)}
      {botao("exportar.titulo", FileOutput, () => p.aoDialogo("exportar"), bloqueado)}
      {botao("ocr.titulo", ScanText, () => p.aoDialogo("ocr"), bloqueado)}
      {botao("pdfa.titulo", Archive, () => p.aoDialogo("pdfa"), bloqueado)}
      {botao("compactar.titulo", FileArchive, () => p.aoDialogo("compactar"), bloqueado)}
      <span className="separador" />
      {ferramenta("tarja", "tarja.titulo", RectangleHorizontal)}
      {botao("higiene.titulo", Eraser, () => p.aoDialogo("higienizar"), bloqueado)}
      {botao("certificado.titulo", FileKey, () => p.aoDialogo("certificado"), bloqueado)}
      {botao("validar.titulo", BadgeCheck, () => p.aoDialogo("validar"), bloqueado)}
      {botao("comparar.titulo", GitCompare, () => p.aoDialogo("comparar"), bloqueado)}
      {botao(bloqueado ? "proteger.removerTitulo" : "proteger.titulo", Lock, () => p.aoDialogo("proteger"))}
      {bloqueado && <span className="dica">{t("barra.protegido")}</span>}
    </div>
  );
}
