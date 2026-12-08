// SPDX-License-Identifier: GPL-3.0-or-later
import { useState } from "react";
import { open, save } from "@tauri-apps/plugin-dialog";
import { ArrowDown, ArrowUp, Trash2 } from "lucide-react";
import { api } from "../api";
import { t } from "../i18n";
import { FILTRO_PDF, mensagemErro } from "../edicao/acoes";
import Aviso from "./Aviso";
import Espera from "./Espera";

interface Props {
  aoJuntado: (caminho: string) => void;
  aoFechar: () => void;
}

export default function DialogoJuntar({ aoJuntado, aoFechar }: Props) {
  const [arquivos, setArquivos] = useState<string[]>([]);
  const [erro, setErro] = useState<string | null>(null);
  const [ocupado, setOcupado] = useState(false);

  const adicionar = async () => {
    const novos = await open({ multiple: true, directory: false, filters: FILTRO_PDF });
    if (novos) setArquivos((a) => [...a, ...novos]);
  };
  const mover = (i: number, d: number) => {
    const novos = [...arquivos];
    [novos[i], novos[i + d]] = [novos[i + d], novos[i]];
    setArquivos(novos);
  };
  const juntar = async () => {
    const destino = await save({ filters: FILTRO_PDF, defaultPath: "documentos juntos.pdf" });
    if (!destino) return;
    setErro(null);
    setOcupado(true);
    try {
      await api.juntar(arquivos, destino);
      aoFechar();
      aoJuntado(destino);
    } catch (e) {
      setErro(mensagemErro(e));
    } finally {
      setOcupado(false);
    }
  };

  const botao = (rotulo: string, Icone: typeof ArrowUp, acao: () => void, desabilitado = false) => (
    <button type="button" className="icone pequeno" disabled={desabilitado} onClick={acao} aria-label={rotulo} title={rotulo}>
      <Icone size={14} />
    </button>
  );

  return (
    <Aviso titulo={t("juntar.titulo")} aoFechar={aoFechar} largo>
      <div className="form-impressao">
        <ol className="juntar-lista">
          {arquivos.map((a, i) => (
            <li key={`${a}-${i}`}>
              <span title={a}>{a.split(/[\\/]/).pop()}</span>
              {botao(t("organizar.antes"), ArrowUp, () => mover(i, -1), i === 0)}
              {botao(t("organizar.depois"), ArrowDown, () => mover(i, 1), i === arquivos.length - 1)}
              {botao(t("inicio.remover"), Trash2, () => setArquivos(arquivos.filter((_, k) => k !== i)))}
            </li>
          ))}
        </ol>
        {ocupado && <Espera texto={t("conversao.aguarde")} />}
        {erro && (
          <p className="erro" role="alert">
            {erro}
          </p>
        )}
        <div className="acoes">
          <button type="button" onClick={() => void adicionar()}>
            {t("juntar.adicionar")}
          </button>
          <button type="button" className="primario" disabled={arquivos.length < 2 || ocupado} onClick={() => void juntar()}>
            {t("juntar.confirmar")}
          </button>
        </div>
      </div>
    </Aviso>
  );
}
