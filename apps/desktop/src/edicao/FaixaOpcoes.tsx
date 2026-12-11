// SPDX-License-Identifier: GPL-3.0-or-later
// Faixa de Opções: abas no alto e, embaixo, os botões da aba escolhida em grupos.
import { useState, type ReactNode } from "react";
import {
  Accessibility,
  Archive,
  BadgeCheck,
  BookmarkPlus,
  ChevronDown,
  ChevronUp,
  Circle,
  CircleQuestionMark,
  Crop,
  Download,
  Eraser,
  FileArchive,
  CloudDownload,
  CloudUpload,
  FileChartColumn,
  Languages,
  FileKey,
  FileOutput,
  FilePlus,
  FolderOpen,
  FormInput,
  GitCompare,
  Highlighter,
  Image,
  Info,
  LayoutGrid,
  Link,
  Lock,
  MessageSquare,
  MessagesSquare,
  MousePointer2,
  Palette,
  PanelTop,
  Pencil,
  Printer,
  Redo2,
  RotateCcw,
  RotateCw,
  Save,
  SaveAll,
  ScanEye,
  ScanText,
  Search,
  Signature,
  SprayCan,
  Sparkles,
  Square,
  SquarePlus,
  Stamp,
  Strikethrough,
  TextCursorInput,
  Trash,
  Type,
  Underline,
  Undo2,
  Volume2,
} from "lucide-react";
import { NOME_NIVEL, type DocumentInfo, type NivelPdfa, type TipoAnotacao } from "../api";
import { t, type Chave } from "../i18n";
import type { Ferramenta } from "./CamadaDesenho";

export type Dialogo = "organizar" | "corte" | "compactar" | "proteger" | "cabecalho" | "marca" | "assinatura" | "exportar" | "ocr" | "pdfa" | "higienizar" | "certificado" | "validar" | "comparar" | "sensiveis" | "acessibilidade" | "padroes" | "traducao" | "nuvem";

/** O que a tela inicial pede ao abrir um documento. */
export type Acao = Dialogo | "objetos" | "ia";

export type AbaFaixa = "inicio" | "comentar" | "editar" | "paginas" | "converter" | "proteger" | "ferramentas";

const ABAS_FAIXA: AbaFaixa[] = ["inicio", "comentar", "editar", "paginas", "converter", "proteger", "ferramentas"];

const PREFERENCIA_ABA = "faixa-aba";
const PREFERENCIA_RECOLHIDA = "faixa-recolhida";

interface Props {
  doc: DocumentInfo;
  ferramenta: Ferramenta | null;
  cor: string;
  pendentes: boolean;
  pesquisaAberta: boolean;
  aoCor: (cor: string) => void;
  aoFerramenta: (f: Ferramenta | null) => void;
  aoMarcar: (tipo: TipoAnotacao) => void;
  aoDialogo: (d: Dialogo) => void;
  aoPadrao: (nivel: NivelPdfa) => void;
  aoMarcador: () => void;
  aoRelatorios: () => void;
  aoAbrir: () => void;
  aoAbrirNuvem: () => void;
  aoSalvar: (comoNovo: boolean) => void;
  aoImprimir: () => void;
  aoExportarDados: () => void;
  aoHistorico: (refazer: boolean) => void;
  aoPesquisar: () => void;
  aoPropriedades: () => void;
  aoGirar: (graus: number) => void;
  aoExcluirPagina: () => void;
  aoComentarios: () => void;
  aoIA: () => void;
  aoVoz: () => void;
  aoCriar: () => void;
  aoManual: () => void;
}

type Icone = typeof Type;

/** Cores mais usadas para realçar, sublinhar e tachar. */
const CORES: [string, Chave][] = [
  ["#ffd500", "cor.amarelo"],
  ["#7ed957", "cor.verde"],
  ["#4da6ff", "cor.azul"],
  ["#ff66c4", "cor.rosa"],
  ["#ff9800", "cor.laranja"],
  ["#e53935", "cor.vermelho"],
  ["#8e44ad", "cor.roxo"],
  ["#000000", "cor.preto"],
];

export default function FaixaOpcoes(p: Props) {
  const [aba, setAba] = useState<AbaFaixa>(() => {
    const salva = localStorage.getItem(PREFERENCIA_ABA) as AbaFaixa | null;
    return salva && ABAS_FAIXA.includes(salva) ? salva : "inicio";
  });
  const [recolhida, setRecolhida] = useState(() => localStorage.getItem(PREFERENCIA_RECOLHIDA) === "sim");
  const bloqueado = p.doc.protected;

  const escolherAba = (nova: AbaFaixa) => {
    localStorage.setItem(PREFERENCIA_ABA, nova);
    setAba(nova);
    if (recolhida) alternarRecolhida();
  };
  function alternarRecolhida() {
    localStorage.setItem(PREFERENCIA_RECOLHIDA, recolhida ? "nao" : "sim");
    setRecolhida(!recolhida);
  }

  /** Botão grande: ícone em cima, rótulo embaixo. `dica` aparece ao passar o mouse. */
  const botao = (
    rotulo: Chave,
    Icone: Icone,
    acao: () => void,
    opcoes: { ligado?: boolean; desabilitado?: boolean; dica?: Chave } = {},
  ) => (
    <button
      key={rotulo}
      type="button"
      className={opcoes.ligado ? "faixa-botao ligado" : "faixa-botao"}
      // Não desfaz a seleção de texto antes de marcar.
      onMouseDown={(e) => e.preventDefault()}
      onClick={acao}
      disabled={opcoes.desabilitado ?? bloqueado}
      aria-pressed={opcoes.ligado}
      title={t(opcoes.dica ?? rotulo)}
    >
      <Icone size={22} strokeWidth={1.6} aria-hidden />
      <span>{t(rotulo)}</span>
    </button>
  );
  const livre = { desabilitado: false };
  const ferramenta = (id: Ferramenta, rotulo: Chave, Icone: Icone, dica?: Chave) =>
    botao(rotulo, Icone, () => p.aoFerramenta(p.ferramenta === id ? null : id), { ligado: p.ferramenta === id, dica });
  const dialogo = (d: Dialogo, rotulo: Chave, Icone: Icone, dica?: Chave, semBloqueio = false) =>
    botao(rotulo, Icone, () => p.aoDialogo(d), { dica, desabilitado: semBloqueio ? false : bloqueado });
  const grupo = (titulo: Chave, ...filhos: ReactNode[]) => (
    <div className="faixa-grupo" role="group" aria-label={t(titulo)} key={titulo}>
      <div className="faixa-grupo-botoes">{filhos}</div>
      <span className="faixa-grupo-titulo">{t(titulo)}</span>
    </div>
  );
  const cor = (
    <div key="cor" className="faixa-cores" role="radiogroup" aria-label={t("barra.cor")}>
      <div className="faixa-amostras">
        {CORES.map(([valor, nome]) => (
          <button
            key={valor}
            type="button"
            role="radio"
            aria-checked={p.cor.toLowerCase() === valor}
            className="amostra"
            style={{ background: valor }}
            title={t(nome)}
            aria-label={t(nome)}
            onMouseDown={(e) => e.preventDefault()}
            onClick={() => p.aoCor(valor)}
          />
        ))}
      </div>
      <label className="faixa-mais-cores" title={t("faixa.maisCores")}>
        <input type="color" value={p.cor} onChange={(e) => p.aoCor(e.target.value)} aria-label={t("faixa.maisCores")} />
        <span>{t("faixa.maisCores")}</span>
      </label>
    </div>
  );

  const conteudo: Record<AbaFaixa, ReactNode[]> = {
    inicio: [
      grupo(
        "faixa.g.arquivo",
        botao("ferr.abrir", FolderOpen, p.aoAbrir, { ...livre, dica: "barra.abrir" }),
        botao("nuvem.abrirTitulo", CloudDownload, p.aoAbrirNuvem, livre),
        botao("ferr.salvar", Save, () => p.aoSalvar(false), { desabilitado: !p.doc.modified && !p.pendentes, dica: "barra.salvar" }),
        botao("faixa.salvarComo", SaveAll, () => p.aoSalvar(true), { dica: "barra.salvarComo" }),
        dialogo("nuvem", "faixa.nuvem", CloudUpload, "nuvem.enviarTitulo"),
        botao("ferr.imprimir", Printer, p.aoImprimir, { ...livre, dica: "barra.imprimir" }),
      ),
      grupo(
        "faixa.g.historico",
        botao("faixa.desfazer", Undo2, () => p.aoHistorico(false), { desabilitado: !p.doc.canUndo, dica: "barra.desfazer" }),
        botao("faixa.refazer", Redo2, () => p.aoHistorico(true), { desabilitado: !p.doc.canRedo, dica: "barra.refazer" }),
      ),
      grupo(
        "faixa.g.ferramentas",
        botao("faixa.selecionar", MousePointer2, () => p.aoFerramenta(null), { ...livre, ligado: p.ferramenta === null, dica: "ferr.selecionar" }),
        ferramenta("objetos", "faixa.editarTexto", TextCursorInput),
        ferramenta("desenho", "faixa.desenhar", Pencil, "ferr.desenhar"),
      ),
      grupo(
        "faixa.g.documento",
        botao("faixa.propriedades", Info, p.aoPropriedades, { ...livre, dica: "barra.propriedades" }),
        botao("faixa.pesquisar", Search, p.aoPesquisar, { ...livre, ligado: p.pesquisaAberta, dica: "barra.pesquisar" }),
      ),
    ],
    comentar: [
      grupo(
        "faixa.g.marcacao",
        botao("ferr.realcar", Highlighter, () => p.aoMarcar("highlight")),
        botao("ferr.sublinhar", Underline, () => p.aoMarcar("underline")),
        botao("ferr.tachar", Strikethrough, () => p.aoMarcar("strikeOut")),
        cor,
      ),
      grupo(
        "faixa.g.notas",
        ferramenta("nota", "ferr.comentario", MessageSquare),
        botao("faixa.listaComentarios", MessagesSquare, p.aoComentarios, { ...livre, dica: "painel.comentarios" }),
      ),
      grupo(
        "faixa.g.desenho",
        ferramenta("desenho", "faixa.desenhar", Pencil, "ferr.desenhar"),
        ferramenta("retangulo", "anot.Square", Square),
        ferramenta("elipse", "anot.Circle", Circle),
      ),
    ],
    editar: [
      grupo(
        "faixa.g.texto",
        ferramenta("objetos", "faixa.editarTexto", TextCursorInput),
        ferramenta("texto", "faixa.adicionarTexto", Type, "ferr.adicionarTexto"),
      ),
      grupo(
        "faixa.g.inserir",
        ferramenta("imagem", "faixa.imagem", Image, "barra.imagem"),
        ferramenta("link", "faixa.link", Link, "link.titulo"),
        dialogo("cabecalho", "faixa.cabecalho", PanelTop, "cabecalho.titulo"),
        dialogo("marca", "marca.titulo", Stamp),
      ),
      grupo("faixa.g.navegacao", botao("faixa.marcador", BookmarkPlus, p.aoMarcador, { dica: "marcador.adicionarDica" })),
      grupo(
        "faixa.g.formularios",
        ferramenta("campo", "faixa.criarCampo", SquarePlus, "campo.titulo"),
        botao("faixa.preencher", FormInput, () => p.aoFerramenta(p.ferramenta === "formulario" ? null : "formulario"), {
          ligado: p.ferramenta === "formulario",
          dica: "barra.preencher",
        }),
        botao("faixa.exportarDados", Download, p.aoExportarDados, { dica: "barra.exportarDados" }),
      ),
    ],
    paginas: [
      grupo(
        "faixa.g.girar",
        botao("faixa.girarEsquerda", RotateCcw, () => p.aoGirar(270), { dica: "organizar.esquerda" }),
        botao("faixa.girarDireita", RotateCw, () => p.aoGirar(90), { dica: "barra.girar" }),
      ),
      grupo(
        "faixa.g.paginas",
        dialogo("organizar", "faixa.organizar", LayoutGrid, "barra.organizar"),
        dialogo("corte", "ferr.cortar", Crop, "corte.titulo"),
        botao("faixa.excluirPagina", Trash, p.aoExcluirPagina, { desabilitado: bloqueado || p.doc.pages.length < 2 }),
      ),
    ],
    converter: [
      grupo(
        "faixa.g.converter",
        dialogo("exportar", "faixa.exportar", FileOutput, "exportar.titulo"),
        dialogo("ocr", "faixa.ocr", ScanText, "ferramentas.ocr"),
      ),
      grupo(
        "faixa.g.padroes",
        ...(["x4", "x1a", "a1b", "a2b", "a3b"] as NivelPdfa[]).map((n) => (
          <button
            key={n}
            type="button"
            className="faixa-botao"
            onClick={() => p.aoPadrao(n)}
            disabled={bloqueado}
            title={t("pdfa.titulo", { padrao: NOME_NIVEL[n] })}
          >
            {n.startsWith("x") ? <Palette size={22} strokeWidth={1.6} aria-hidden /> : <Archive size={22} strokeWidth={1.6} aria-hidden />}
            <span>{NOME_NIVEL[n]}</span>
          </button>
        )),
      ),
      grupo(
        "faixa.g.arquivo",
        dialogo("compactar", "compactar.titulo", FileArchive),
        botao("rapida.criar", FilePlus, p.aoCriar, { ...livre, dica: "criar.titulo" }),
      ),
    ],
    proteger: [
      grupo(
        "faixa.g.seguranca",
        dialogo("proteger", "faixa.senha", Lock, "proteger.titulo", true),
        ferramenta("tarja", "faixa.tarja", Eraser, "tarja.titulo"),
        dialogo("higienizar", "faixa.higienizar", SprayCan, "higiene.titulo"),
        dialogo("sensiveis", "faixa.sensiveis", ScanEye, "sensiveis.titulo"),
      ),
      grupo(
        "faixa.g.assinatura",
        dialogo("assinatura", "faixa.assinar", Signature, "assinatura.titulo"),
        dialogo("certificado", "faixa.certificado", FileKey, "certificado.titulo"),
        dialogo("validar", "faixa.validar", BadgeCheck, "validar.titulo"),
      ),
      grupo("faixa.g.analise", dialogo("comparar", "faixa.comparar", GitCompare, "ferramentas.comparar")),
    ],
    ferramentas: [
      grupo(
        "faixa.g.ia",
        botao("faixa.assistente", Sparkles, p.aoIA, { ...livre, dica: "ia.titulo" }),
        botao("faixa.relatorios", FileChartColumn, p.aoRelatorios, { ...livre, dica: "rel.titulo" }),
        dialogo("traducao", "faixa.traduzir", Languages, "trad.titulo"),
        botao("faixa.lerVoz", Volume2, p.aoVoz, { ...livre, dica: "voz.titulo" }),
      ),
      grupo(
        "faixa.g.acessibilidade",
        dialogo("acessibilidade", "faixa.acessibilidade", Accessibility, "acess.titulo"),
        dialogo("padroes", "faixa.padroes", BadgeCheck, "padroes.titulo"),
      ),
    ],
  };

  return (
    <div className={recolhida ? "faixa recolhida" : "faixa"}>
      <div className="faixa-topo">
        <div className="faixa-rapido" role="toolbar" aria-label={t("faixa.acessoRapido")}>
          <button type="button" className="icone" onClick={() => p.aoSalvar(false)} disabled={!p.doc.modified && !p.pendentes} title={t("barra.salvar")} aria-label={t("barra.salvar")}>
            <Save size={16} />
          </button>
          <button type="button" className="icone" onClick={() => p.aoHistorico(false)} disabled={!p.doc.canUndo} title={t("barra.desfazer")} aria-label={t("barra.desfazer")}>
            <Undo2 size={16} />
          </button>
          <button type="button" className="icone" onClick={() => p.aoHistorico(true)} disabled={!p.doc.canRedo} title={t("barra.refazer")} aria-label={t("barra.refazer")}>
            <Redo2 size={16} />
          </button>
        </div>
        <div className="faixa-abas" role="tablist" aria-label={t("faixa.titulo")}>
          {ABAS_FAIXA.map((a) => (
            <button
              key={a}
              type="button"
              role="tab"
              id={`faixa-aba-${a}`}
              aria-selected={aba === a && !recolhida}
              aria-controls="faixa-painel"
              className={aba === a ? "faixa-aba ligado" : "faixa-aba"}
              onClick={() => escolherAba(a)}
              onDoubleClick={alternarRecolhida}
            >
              {t(`faixa.aba.${a}` as Chave)}
            </button>
          ))}
        </div>
        <div className="faixa-direita">
          {p.doc.pdfa && <span className="selo">{p.doc.pdfa}</span>}
          {bloqueado && <span className="dica">{t("barra.protegido")}</span>}
          <button
            type="button"
            className="icone"
            onClick={alternarRecolhida}
            title={t(recolhida ? "faixa.expandir" : "faixa.recolher")}
            aria-label={t(recolhida ? "faixa.expandir" : "faixa.recolher")}
          >
            {recolhida ? <ChevronDown size={18} /> : <ChevronUp size={18} />}
          </button>
          <button type="button" className="icone faixa-manual" onClick={p.aoManual} title={t("manual.abrir")} aria-label={t("manual.abrir")}>
            <CircleQuestionMark size={20} />
          </button>
        </div>
      </div>
      {!recolhida && (
        <div className="faixa-painel" id="faixa-painel" role="tabpanel" aria-labelledby={`faixa-aba-${aba}`}>
          {conteudo[aba]}
        </div>
      )}
    </div>
  );
}
