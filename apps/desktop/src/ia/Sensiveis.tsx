// SPDX-License-Identifier: GPL-3.0-or-later
// Dados confidenciais: busca local por padrões, complementada pela IA se pedida.
import { useEffect, useState } from "react";
import { api, type DadoSensivel, type DocumentInfo } from "../api";
import { t, temChave } from "../i18n";
import Aviso from "../componentes/Aviso";
import Espera from "../componentes/Espera";
import { mensagemErro } from "../edicao/acoes";
import type { Area } from "../edicao/Seguranca";
import { autorizarEnvio } from "./PainelIA";

interface Props {
  doc: DocumentInfo;
  aoMarcar: (areas: Area[]) => void;
  aoFechar: () => void;
}

export default function DialogoSensiveis({ doc, aoMarcar, aoFechar }: Props) {
  const [itens, setItens] = useState<DadoSensivel[] | null>(null);
  const [fora, setFora] = useState(new Set<number>());
  const [comIA, setComIA] = useState(false);
  const [buscando, setBuscando] = useState(false);
  const [erro, setErro] = useState("");

  useEffect(() => {
    api
      .dadosSensiveis(doc.id)
      .then(setItens)
      .catch((e) => (setItens([]), setErro(mensagemErro(e))));
  }, [doc.id]);

  const usarIA = async () => {
    setErro("");
    setBuscando(true);
    try {
      if (!(await api.iaTemChave())) {
        setErro(t("erro.iaSemChave"));
        return;
      }
      if (!(await autorizarEnvio(doc))) return;
      const novos = await api.iaSensiveis(doc.id);
      setItens((a) => [...(a ?? []), ...novos]);
      setComIA(true);
    } catch (e) {
      setErro(mensagemErro(e));
    } finally {
      setBuscando(false);
    }
  };

  const alternar = (i: number) => {
    const novo = new Set(fora);
    if (!novo.delete(i)) novo.add(i);
    setFora(novo);
  };
  const escolhidos = (itens ?? []).filter((_, i) => !fora.has(i));

  return (
    <Aviso
      largo
      titulo={t("sensiveis.titulo")}
      aoFechar={() => (void api.iaCancelar(), aoFechar())}
      rodape={
        <>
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
        </>
      }
    >
      {(!itens || buscando) && <Espera texto={t("verificando")} />}
      <p>{t("sensiveis.explicacao")}</p>
      {itens?.length === 0 && <p>{t("sensiveis.nada")}</p>}
      <ul className="lista-verificacao">
        {itens?.map((item, i) => {
          const tipo = `sensiveis.tipo.${item.kind}`;
          return (
            <li key={i}>
              <label>
                <input type="checkbox" checked={!fora.has(i)} onChange={() => alternar(i)} />
                <strong>{temChave(tipo) ? t(tipo) : item.kind}</strong>
                <span>{item.text}</span>
                <small>{t("sensiveis.pagina", { n: item.page + 1 })}</small>
              </label>
            </li>
          );
        })}
      </ul>
      {erro && (
        <p className="ia-erro" role="alert">
          {erro}
        </p>
      )}
    </Aviso>
  );
}
