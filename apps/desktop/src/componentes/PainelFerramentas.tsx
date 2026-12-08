// SPDX-License-Identifier: GPL-3.0-or-later
// Lista de ferramentas à direita do documento, com busca.
import { useState } from "react";
import {
  ChevronLeft,
  ChevronRight,
  Accessibility,
  BadgeCheck,
  Sparkles,
  Volume2,
  FileArchive,
  FileKey,
  FileOutput,
  FilePlus,
  FormInput,
  GitCompare,
  LayoutGrid,
  MessageSquare,
  PenLine,
  ScanText,
  Search,
  ShieldCheck,
  Signature,
} from "lucide-react";
import { t, type Chave } from "../i18n";
import type { Dialogo } from "../edicao/BarraEdicao";
import type { Ferramenta } from "../edicao/CamadaDesenho";

interface Props {
  bloqueado: boolean;
  aoCriar: () => void;
  aoFerramenta: (f: Ferramenta) => void;
  aoDialogo: (d: Dialogo) => void;
  aoComentarios: () => void;
  aoIA: () => void;
  aoVoz: () => void;
}

interface Item {
  rotulo: Chave;
  acao?: () => void;
  /** Vale mesmo em documento protegido. */
  livre?: boolean;
  filhos?: { rotulo: Chave; acao: () => void; livre?: boolean }[];
}

const semAcento = (s: string) => s.normalize("NFD").replace(/\p{Diacritic}/gu, "").toLowerCase();

export default function PainelFerramentas(p: Props) {
  const [aberto, setAberto] = useState(() => localStorage.getItem("painel-ferramentas") !== "fechado");
  const [busca, setBusca] = useState("");
  const [grupo, setGrupo] = useState<Chave | null>(null);

  const alternar = () => {
    localStorage.setItem("painel-ferramentas", aberto ? "fechado" : "aberto");
    setAberto(!aberto);
  };
  const dialogo = (d: Dialogo) => () => p.aoDialogo(d);

  const itens: [typeof Search, Item][] = [
    [Sparkles, { rotulo: "ia.titulo", acao: p.aoIA, livre: true }],
    [Volume2, { rotulo: "voz.titulo", acao: p.aoVoz, livre: true }],
    [FilePlus, { rotulo: "rapida.criar", acao: p.aoCriar, livre: true }],
    [PenLine, { rotulo: "rapida.editar", acao: () => p.aoFerramenta("objetos") }],
    [FileOutput, { rotulo: "ferramentas.exportar", acao: dialogo("exportar") }],
    [MessageSquare, { rotulo: "painel.comentarios", acao: p.aoComentarios, livre: true }],
    [LayoutGrid, { rotulo: "barra.organizar", acao: dialogo("organizar") }],
    [ScanText, { rotulo: "ferramentas.ocr", acao: dialogo("ocr") }],
    [
      ShieldCheck,
      {
        rotulo: "rapida.proteger",
        filhos: [
          { rotulo: "proteger.titulo", acao: dialogo("proteger"), livre: true },
          { rotulo: "tarja.titulo", acao: () => p.aoFerramenta("tarja") },
          { rotulo: "higiene.titulo", acao: dialogo("higienizar") },
          { rotulo: "sensiveis.titulo", acao: dialogo("sensiveis") },
        ],
      },
    ],
    [Signature, { rotulo: "ferramentas.preencher", acao: () => p.aoFerramenta("formulario") }],
    [
      FileKey,
      {
        rotulo: "ferramentas.digital",
        filhos: [
          { rotulo: "certificado.titulo", acao: dialogo("certificado") },
          { rotulo: "validar.titulo", acao: dialogo("validar") },
        ],
      },
    ],
    [FormInput, { rotulo: "ferramentas.formularios", acao: () => p.aoFerramenta("campo") }],
    [FileArchive, { rotulo: "compactar.titulo", acao: dialogo("compactar") }],
    [GitCompare, { rotulo: "ferramentas.comparar", acao: dialogo("comparar") }],
    [Accessibility, { rotulo: "acess.titulo", acao: dialogo("acessibilidade") }],
    [BadgeCheck, { rotulo: "padroes.titulo", acao: dialogo("padroes") }],
  ];

  const termo = semAcento(busca.trim());
  const combina = (c: Chave) => semAcento(t(c)).includes(termo);
  const visiveis = itens.filter(([, i]) => !termo || combina(i.rotulo) || i.filhos?.some((f) => combina(f.rotulo)));

  const seta = (
    <button
      type="button"
      className="ferramentas-seta"
      onClick={alternar}
      aria-expanded={aberto}
      aria-label={t("ferramentas.alternar")}
      title={t("ferramentas.alternar")}
    >
      {aberto ? <ChevronRight size={16} /> : <ChevronLeft size={16} />}
    </button>
  );
  if (!aberto) return seta;

  return (
    <>
      {seta}
      <aside className="ferramentas" aria-label={t("ferramentas.titulo")}>
        <label className="busca-caixa">
          <Search size={16} aria-hidden />
          <input
            value={busca}
            onChange={(e) => setBusca(e.target.value)}
            placeholder={t("ferramentas.pesquisar")}
            aria-label={t("ferramentas.pesquisar")}
          />
        </label>
        <ul>
          {visiveis.map(([Icone, i]) => {
            const expandido = !!i.filhos && (grupo === i.rotulo || !!termo);
            return (
              <li key={i.rotulo}>
                <button
                  type="button"
                  onMouseDown={(e) => e.preventDefault()}
                  disabled={!i.filhos && p.bloqueado && !i.livre}
                  aria-expanded={i.filhos ? expandido : undefined}
                  onClick={i.acao ?? (() => setGrupo(grupo === i.rotulo ? null : i.rotulo))}
                >
                  <Icone size={21} aria-hidden />
                  {t(i.rotulo)}
                </button>
                {expandido && (
                  <ul>
                    {i.filhos!.map((f) => (
                      <li key={f.rotulo}>
                        <button type="button" disabled={p.bloqueado && !f.livre} onClick={f.acao}>
                          {t(f.rotulo)}
                        </button>
                      </li>
                    ))}
                  </ul>
                )}
              </li>
            );
          })}
        </ul>
      </aside>
    </>
  );
}
