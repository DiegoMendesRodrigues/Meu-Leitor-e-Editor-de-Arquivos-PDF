// SPDX-License-Identifier: GPL-3.0-or-later
// Conteúdo da aba "IA" do painel lateral: reúne tudo o que a IA gera para o documento.
import { useState } from "react";
import type { DocumentInfo, Rect } from "../api";
import { t } from "../i18n";
import type { Area } from "../edicao/Seguranca";
import PainelIA, { EscolhaProvedor } from "./PainelIA";
import PainelSensiveis from "./Sensiveis";

export type VistaIA = "assistente" | "sensiveis";

interface Props {
  doc: DocumentInfo;
  vista: VistaIA;
  aoVista: (vista: VistaIA) => void;
  irPara: (pagina: number) => void;
  /** Leva à página e destaca as áreas apontadas pela IA. */
  aoDestacar: (pagina: number, areas: Rect[]) => void;
  aoMarcar: (areas: Area[]) => void;
}

export default function ResultadosIA({ doc, vista, aoVista, irPara, aoDestacar, aoMarcar }: Props) {
  // Cada vista só é montada depois de aberta pela primeira vez; depois fica montada
  // (escondida) para não perder a conversa nem a lista ao alternar.
  const [abertas, setAbertas] = useState<Set<VistaIA>>(() => new Set([vista]));
  if (!abertas.has(vista)) setAbertas(new Set([...abertas, vista]));

  const opcoes: [VistaIA, Parameters<typeof t>[0]][] = [
    ["assistente", "ia.assistente"],
    ["sensiveis", "sensiveis.titulo"],
  ];

  return (
    <div className="resultados-ia">
      {/* A troca de serviço vale para os próximos pedidos; a conversa na tela continua. */}
      <EscolhaProvedor />
      <div className="segmentos" role="tablist" aria-label={t("painel.ia")}>
        {opcoes.map(([id, rotulo]) => (
          <button
            key={id}
            type="button"
            role="tab"
            aria-selected={vista === id}
            className={vista === id ? "ligado" : ""}
            onClick={() => aoVista(id)}
          >
            {t(rotulo)}
          </button>
        ))}
      </div>
      {abertas.has("assistente") && (
        <div className="resultados-ia-vista" hidden={vista !== "assistente"}>
          <PainelIA doc={doc} irPara={irPara} aoDestacar={aoDestacar} aoSensiveis={() => aoVista("sensiveis")} />
        </div>
      )}
      {abertas.has("sensiveis") && (
        <div className="resultados-ia-vista" hidden={vista !== "sensiveis"}>
          <PainelSensiveis doc={doc} irPara={irPara} aoDestacar={aoDestacar} aoMarcar={aoMarcar} />
        </div>
      )}
    </div>
  );
}
