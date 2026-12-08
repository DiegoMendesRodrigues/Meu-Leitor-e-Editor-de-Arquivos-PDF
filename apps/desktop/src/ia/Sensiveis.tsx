// SPDX-License-Identifier: GPL-3.0-or-later
// Dados confidenciais: busca local por padrões, complementada pela IA se pedida.
// Exibido na aba "IA" do painel lateral.
import { useEffect, useState } from "react";
import { api, type DadoSensivel, type DocumentInfo, type Rect } from "../api";
import { t, temChave } from "../i18n";
import Espera from "../componentes/Espera";
import { mensagemErro } from "../edicao/acoes";
import type { Area } from "../edicao/Seguranca";
import { autorizarEnvio, useProvedor } from "./PainelIA";
import { localizarCitacao } from "./localizar";

interface Props {
  doc: DocumentInfo;
  aoMarcar: (areas: Area[]) => void;
  irPara: (pagina: number) => void;
  aoDestacar: (pagina: number, areas: Rect[]) => void;
}

export default function PainelSensiveis({ doc, aoMarcar, irPara, aoDestacar }: Props) {
  const [itens, setItens] = useState<DadoSensivel[] | null>(null);
  const [fora, setFora] = useState(new Set<number>());
  const [comIA, setComIA] = useState(false);
  const [buscando, setBuscando] = useState(false);
  const [erro, setErro] = useState("");
  const provedor = useProvedor();

  useEffect(() => {
    let cancelado = false;
    setItens(null);
    api
      .dadosSensiveis(doc.id)
      .then((r) => !cancelado && setItens(r))
      .catch((e) => !cancelado && (setItens([]), setErro(mensagemErro(e))));
    return () => {
      cancelado = true;
    };
    // Refaz a busca quando o documento muda (nova revisão).
  }, [doc.id, doc.revision]);

  // Fechar o painel interrompe uma consulta à IA em andamento.
  useEffect(() => () => void api.iaCancelar(), []);

  const usarIA = async () => {
    setErro("");
    setBuscando(true);
    try {
      if (!(await api.iaTemChave(provedor))) {
        setErro(t("erro.iaSemChave"));
        return;
      }
      if (!(await autorizarEnvio(doc, provedor))) return;
      const novos = await api.iaSensiveis(provedor, doc.id);
      setItens((a) => [...(a ?? []), ...novos]);
      setComIA(true);
    } catch (e) {
      setErro(mensagemErro(e));
    } finally {
      setBuscando(false);
    }
  };

  /** Leva à página do item e destaca o dado no texto. */
  const mostrar = async (item: DadoSensivel) => {
    if (item.rects.length) return aoDestacar(item.page, item.rects);
    const achado = await localizarCitacao(doc.id, [item.page], item.text, item.text);
    if (achado) aoDestacar(achado.page, achado.rects);
    else irPara(item.page);
  };

  const alternar = (i: number) => {
    const novo = new Set(fora);
    if (!novo.delete(i)) novo.add(i);
    setFora(novo);
  };
  const escolhidos = (itens ?? []).filter((_, i) => !fora.has(i));

  return (
    <div className="ia-resultado">
      <div className="ia-resultado-corpo">
        <p className="ia-explicacao">{t("sensiveis.explicacao")}</p>
        {(!itens || buscando) && <Espera texto={t("verificando")} />}
        {itens?.length === 0 && <p className="vazio">{t("sensiveis.nada")}</p>}
        <ul className="lista-verificacao">
          {itens?.map((item, i) => {
            const tipo = `sensiveis.tipo.${item.kind}`;
            return (
              <li key={i}>
                <label>
                  <input type="checkbox" checked={!fora.has(i)} onChange={() => alternar(i)} />
                  <span>
                    <strong>{temChave(tipo) ? t(tipo) : item.kind}</strong> {item.text}
                  </span>
                </label>
                <button type="button" className="ia-pagina" onClick={() => void mostrar(item)}>
                  {t("sensiveis.pagina", { n: item.page + 1 })}
                </button>
              </li>
            );
          })}
        </ul>
        {erro && (
          <p className="ia-erro" role="alert">
            {erro}
          </p>
        )}
      </div>
      <div className="ia-resultado-acoes">
        <button onClick={() => void usarIA()} disabled={!itens || buscando || comIA || doc.protected}>
          {t("sensiveis.usarIA")}
        </button>
        <button
          className="primario"
          disabled={doc.protected || escolhidos.length === 0}
          onClick={() => aoMarcar(escolhidos.flatMap((i) => i.rects.map((r): Area => [i.page, r])))}
        >
          {t("sensiveis.tarjar", { n: escolhidos.length })}
        </button>
      </div>
    </div>
  );
}
