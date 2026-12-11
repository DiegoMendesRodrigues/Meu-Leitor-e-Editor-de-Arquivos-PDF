// SPDX-License-Identifier: GPL-3.0-or-later
// Criar um PDF a partir de arquivos, fotos, de uma página da web ou em branco.
import { useState } from "react";
import { open, save } from "@tauri-apps/plugin-dialog";
import { ArrowDown, ArrowUp, Trash2 } from "lucide-react";
import { api, type Tratamento } from "../api";
import { t } from "../i18n";
import { FILTRO_PDF, mensagemErro } from "../edicao/acoes";
import InstalarTesseract from "./InstalarTesseract";
import Aviso from "./Aviso";
import Espera from "./Espera";

const IMAGENS = ["png", "jpg", "jpeg", "tif", "tiff", "bmp"];
const ACEITOS = ["pdf", "txt", "doc", "docx", "rtf", "odt", "xls", "xlsx", "ods", "ppt", "pptx", "odp", ...IMAGENS];

interface Props {
  aoCriado: (caminho: string) => void;
  aoFechar: () => void;
}

export default function DialogoCriar({ aoCriado, aoFechar }: Props) {
  const [arquivos, setArquivos] = useState<string[]>([]);
  const [url, setUrl] = useState("");
  const [tratar, setTratar] = useState(false);
  const [recortar, setRecortar] = useState(true);
  const [modo, setModo] = useState<Tratamento["mode"]>("color");
  const [erro, setErro] = useState<string | null>(null);
  const [ocupado, setOcupado] = useState(false);

  const temImagem = arquivos.some((a) => IMAGENS.includes(a.split(".").pop()?.toLowerCase() ?? ""));

  const adicionar = async () => {
    const novos = await open({ multiple: true, directory: false, filters: [{ name: t("criar.arquivos"), extensions: ACEITOS }] });
    if (novos) setArquivos((a) => [...a, ...novos]);
  };
  const mover = (i: number, d: number) => {
    const novos = [...arquivos];
    [novos[i], novos[i + d]] = [novos[i + d], novos[i]];
    setArquivos(novos);
  };

  const gerar = async (nome: string, acao: (destino: string) => Promise<void>) => {
    const destino = await save({ filters: FILTRO_PDF, defaultPath: nome });
    if (!destino) return;
    setErro(null);
    setOcupado(true);
    try {
      await acao(destino);
      aoFechar();
      aoCriado(destino);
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
    <Aviso titulo={t("criar.titulo")} aoFechar={aoFechar} largo>
      <div className="form-impressao" aria-busy={ocupado}>
        <p className="dica">{t("criar.dica")}</p>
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
        {temImagem && (
          <>
            <label className="marcar">
              <input type="checkbox" checked={tratar} onChange={(e) => setTratar(e.target.checked)} />
              {t("criar.tratar")}
            </label>
            {tratar && (
              <>
                <label className="marcar">
                  <input type="checkbox" checked={recortar} onChange={(e) => setRecortar(e.target.checked)} />
                  {t("criar.recortar")}
                </label>
                <label>
                  {t("criar.cores")}
                  <select value={modo} onChange={(e) => setModo(e.target.value as Tratamento["mode"])}>
                    <option value="color">{t("criar.colorido")}</option>
                    <option value="gray">{t("criar.cinza")}</option>
                    <option value="blackWhite">{t("criar.pretoBranco")}</option>
                  </select>
                </label>
              </>
            )}
          </>
        )}
        <div className="acoes">
          <button type="button" onClick={() => void adicionar()}>
            {t("juntar.adicionar")}
          </button>
          <button
            type="button"
            className="primario"
            disabled={arquivos.length === 0 || ocupado}
            onClick={() =>
              void gerar("novo documento.pdf", (d) =>
                api.criarPdf(arquivos, tratar && temImagem ? { crop: recortar, mode: modo } : null, d),
              )
            }
          >
            {t("criar.confirmar")}
          </button>
        </div>
        <label>
          {t("criar.web")}
          <input type="url" value={url} placeholder="https://" onChange={(e) => setUrl(e.target.value)} />
        </label>
        <div className="acoes">
          <button type="button" disabled={ocupado} onClick={() => void gerar("em branco.pdf", (d) => api.criarPdf([], null, d))}>
            {t("criar.emBranco")}
          </button>
          <button
            type="button"
            disabled={!/^https?:\/\/\S+$/i.test(url.trim()) || ocupado}
            onClick={() => void gerar("pagina.pdf", (d) => api.pdfDaWeb(url, d))}
          >
            {t("criar.converterWeb")}
          </button>
        </div>
        {ocupado && <Espera texto={t("conversao.aguarde")} />}
        {erro && (
          <p className="erro" role="alert">
            {erro}
          </p>
        )}
        {erro && <InstalarTesseract erro={erro} />}
      </div>
    </Aviso>
  );
}
