// SPDX-License-Identifier: GPL-3.0-or-later
import { useEffect, useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import {
  Accessibility,
  BookOpen,
  Clock,
  Sparkles,
  FileOutput,
  FileText,
  FilePlus,
  FileArchive,
  FolderOpen,
  GitCompare,
  Lock,
  Merge,
  PenLine,
  Plus,
  ScanLine,
  ScanText,
  Search,
  Signature,
  X,
} from "lucide-react";
import { api, type Recente } from "../api";
import { formatarData, t, type Chave } from "../i18n";
import type { Acao } from "../edicao/FaixaOpcoes";
import Logo from "./Logo";
import { abrirManual } from "../manual/abrirManual";
import { definirProcuraAutomatica, procuraAutomatica, procurarAtualizacao } from "./Atualizacao";

const DESENVOLVEDOR = "Diego Mendes Rodrigues";
const LINKEDIN = "https://www.linkedin.com/in/diegomendesrodrigues/";
const SITE = "https://meuleitoreeditordepdf.aplicativoia.online/";
const SUPORTE = "suporte@meuleitoreeditordepdf.aplicativoia.online";

interface Props {
  versao: string;
  aoEscolher: () => void;
  aoAbrirCaminho: (caminho: string) => void;
  /** Escolhe um documento e já abre a ferramenta. */
  aoFerramenta: (acao: Acao) => void;
  aoJuntar: () => void;
  aoCriar: () => void;
}

function pasta(caminho: string): string {
  const i = Math.max(caminho.lastIndexOf("\\"), caminho.lastIndexOf("/"));
  return i > 0 ? caminho.slice(0, i) : caminho;
}

export default function Inicio({ versao, aoEscolher, aoAbrirCaminho, aoFerramenta, aoJuntar, aoCriar }: Props) {
  const [recentes, setRecentes] = useState<Recente[] | null>(null);
  const [busca, setBusca] = useState("");
  const [automatica, setAutomatica] = useState(procuraAutomatica);

  useEffect(() => {
    api.listarRecentes().then(setRecentes).catch(() => setRecentes([]));
  }, []);

  const remover = async (caminho: string) => {
    await api.removerRecente(caminho);
    setRecentes((r) => r?.filter((x) => x.caminho !== caminho) ?? null);
  };

  const ferramentas: [Chave, Chave, typeof Plus, () => void][] = [
    ["ia.titulo", "rapida.iaTexto", Sparkles, () => aoFerramenta("ia")],
    ["rapida.editar", "rapida.editarTexto", PenLine, () => aoFerramenta("objetos")],
    ["rapida.converter", "rapida.converterTexto", FileOutput, () => aoFerramenta("exportar")],
    ["rapida.ocr", "rapida.ocrTexto", ScanText, () => aoFerramenta("ocr")],
    ["rapida.assinar", "rapida.assinarTexto", Signature, () => aoFerramenta("certificado")],
    ["rapida.combinar", "rapida.combinarTexto", Merge, aoJuntar],
    ["rapida.criar", "rapida.criarTexto", FilePlus, aoCriar],
    ["rapida.comprimir", "rapida.comprimirTexto", FileArchive, () => aoFerramenta("compactar")],
    ["rapida.digitalizar", "rapida.digitalizarTexto", ScanLine, aoCriar],
    ["rapida.proteger", "rapida.protegerTexto", Lock, () => aoFerramenta("proteger")],
    ["rapida.comparar", "rapida.compararTexto", GitCompare, () => aoFerramenta("comparar")],
    ["acess.titulo", "rapida.acessTexto", Accessibility, () => aoFerramenta("acessibilidade")],
  ];

  const termo = busca.trim().toLocaleLowerCase("pt-BR");
  const lista = recentes?.filter((r) => r.nome.toLocaleLowerCase("pt-BR").includes(termo)) ?? [];
  const link = (url: string, texto: string) => (
    <a href={url} onClick={(e) => (e.preventDefault(), void openUrl(url))}>
      {texto}
    </a>
  );

  return (
    <main className="inicio">
      <nav className="inicio-lateral">
        <div className="inicio-marca">
          <Logo tamanho={36} />
          <strong>{t("app.nome")}</strong>
        </div>
        <div className="inicio-abrir">
          <button className="primario" onClick={aoEscolher}>
            <FolderOpen size={18} aria-hidden />
            {t("inicio.abrir")}
          </button>
          <button onClick={aoCriar} aria-label={t("criar.titulo")} title={t("criar.titulo")}>
            <Plus size={18} />
          </button>
        </div>
        <button className="inicio-item ligado" onClick={() => document.getElementById("titulo-recentes")?.scrollIntoView()}>
          <Clock size={18} aria-hidden />
          {t("inicio.recentes")}
        </button>
        <footer className="inicio-rodape">
          <span>{versao && t("app.versao", { versao })}</span>
          <span>
            {t("inicio.desenvolvidoPor")} {link(LINKEDIN, DESENVOLVEDOR)}
          </span>
          <span>{link(SITE, t("inicio.site"))}</span>
          <span title={SUPORTE}>{link(`mailto:${SUPORTE}`, t("inicio.suporte"))}</span>
          <button className="inicio-atualizar inicio-manual" onClick={() => void abrirManual()}>
            <BookOpen size={13} aria-hidden />
            {t("inicio.manual")}
          </button>
          <button className="inicio-atualizar" onClick={procurarAtualizacao}>
            {t("atualizacao.procurar")}
          </button>
          <label className="inicio-auto">
            <input
              type="checkbox"
              checked={automatica}
              onChange={(e) => {
                definirProcuraAutomatica(e.target.checked);
                setAutomatica(e.target.checked);
              }}
            />
            {t("atualizacao.automatica")}
          </label>
        </footer>
      </nav>

      <div className="inicio-conteudo">
        <section className="inicio-recentes" aria-labelledby="titulo-recentes">
          <div className="recentes-topo">
            <h2 id="titulo-recentes">{t("inicio.recentes")}</h2>
            <label className="busca-caixa">
              <Search size={15} aria-hidden />
              <input value={busca} onChange={(e) => setBusca(e.target.value)} placeholder={t("inicio.busca")} aria-label={t("inicio.busca")} />
            </label>
          </div>
          {recentes && lista.length === 0 && <p className="vazio">{t("inicio.semRecentes")}</p>}
          {lista.length > 0 && (
            <table className="recentes">
              <thead>
                <tr>
                  <th>{t("inicio.nome")}</th>
                  <th>{t("inicio.abertoEm")}</th>
                  <th>{t("inicio.paginas")}</th>
                  <th />
                </tr>
              </thead>
              <tbody>
                {lista.map((r) => (
                  <tr key={r.caminho} className={r.existe ? "" : "indisponivel"}>
                    <td>
                      <button className="recente-abrir" onClick={() => aoAbrirCaminho(r.caminho)} disabled={!r.existe} title={r.caminho}>
                        <FileText size={22} aria-hidden />
                        <span>
                          <strong>{r.nome}</strong>
                          <small>{r.existe ? pasta(r.caminho) : t("inicio.naoEncontrado")}</small>
                        </span>
                      </button>
                    </td>
                    <td>{formatarData(r.abertoEm)}</td>
                    <td>{r.paginas}</td>
                    <td>
                      <button
                        className="icone"
                        onClick={() => remover(r.caminho)}
                        aria-label={`${t("inicio.remover")}: ${r.nome}`}
                        title={t("inicio.remover")}
                      >
                        <X size={16} />
                      </button>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
        </section>
        <section className="inicio-ferramentas" aria-labelledby="titulo-rapidas">
          <h2 id="titulo-rapidas">{t("inicio.rapidas")}</h2>
          <div className="rapidas">
            {ferramentas.map(([titulo, texto, Icone, acao]) => (
              <button key={titulo} className="rapida" onClick={acao}>
                <strong>{t(titulo)}</strong>
                <span>{t(texto)}</span>
                <Icone size={26} strokeWidth={1.5} aria-hidden />
              </button>
            ))}
          </div>
        </section>
      </div>
    </main>
  );
}
