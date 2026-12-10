// SPDX-License-Identifier: GPL-3.0-or-later
// Relatórios por IA sobre uma coleção de PDFs. O índice fica nesta máquina; só
// os trechos recuperados vão ao modelo, e o usuário vê quais antes de enviar.
import { useEffect, useMemo, useState } from "react";
import { Channel, invoke } from "@tauri-apps/api/core";
import { ask, open, save } from "@tauri-apps/plugin-dialog";
import { renderToStaticMarkup } from "react-dom/server";
import { FilePlus, FolderPlus, ListChecks, LoaderCircle, RefreshCw, Send, Square, Trash2, X } from "lucide-react";
import Aviso from "../componentes/Aviso";
import { formatarData, idioma, t, type Chave } from "../i18n";
import { mensagemErro } from "../edicao/acoes";
import Markdown from "./Markdown";
import { ConfigModeloLocal, EscolhaProvedor, useProvedor } from "./PainelIA";
import { PROVEDORES, type Provedor } from "./provedor";

export type ModeloRelatorio =
  | "resumo"
  | "cronologia"
  | "comparacao"
  | "riscos"
  | "pendencias"
  | "valores"
  | "entidades"
  | "recomendacoes"
  | "livre";

const MODELOS: ModeloRelatorio[] = ["resumo", "cronologia", "comparacao", "riscos", "pendencias", "valores", "entidades", "recomendacoes", "livre"];

interface Fonte {
  caminho: string;
  nome: string;
  sha256: string | null;
  paginas: number;
  semTexto: number;
  trechos: number;
  indexadaEm: number | null;
  desatualizada: boolean;
}

interface Colecao {
  id: string;
  nome: string;
  criadaEm: number;
  fontes: Fonte[];
}

export interface Evidencia {
  id: string;
  trecho: number;
  caminho: string;
  nome: string;
  pagina: number;
  texto: string;
  ocr: boolean;
}

interface Preparo {
  evidencias: Evidencia[];
  documentos: number;
  caracteres: number;
  semEvidencia: string[];
}

interface Relatorio {
  texto: string;
  citacoes: Evidencia[];
  invalidas: number;
  semCitacoes: boolean;
}

interface Progresso {
  atual: number;
  total: number;
  nome: string;
}

const rel = {
  colecoes: () => invoke<Colecao[]>("rel_colecoes"),
  criar: (nome: string) => invoke<string>("rel_criar", { nome }),
  excluir: (id: string) => invoke<void>("rel_excluir", { id }),
  adicionar: (colecao: string, caminhos: string[]) => invoke<void>("rel_adicionar", { colecao, caminhos }),
  remover: (colecao: string, caminho: string) => invoke<void>("rel_remover", { colecao, caminho }),
  indexar: (colecao: string, canal: Channel<Progresso>) =>
    invoke<{ nome: string; erro: unknown }[]>("rel_indexar", { colecao, canal }),
  preparar: (colecao: string, modelo: ModeloRelatorio, instrucao: string) => invoke<Preparo>("rel_preparar", { colecao, modelo, instrucao }),
  gerar: (colecao: string, modelo: ModeloRelatorio, instrucao: string, evidencias: Evidencia[], provedor: Provedor, canal: Channel<string>) =>
    invoke<Relatorio>("rel_gerar", { colecao, modelo, instrucao, evidencias, provedor, idioma: idioma(), canal }),
  exportar: (conteudo: string, formato: "md" | "html" | "pdf" | "docx", destino: string) => invoke<void>("rel_exportar", { conteudo, formato, destino }),
};

/** Texto do relatório com as citações trocadas por "documento, p. N". */
function textoComFontes(texto: string, citacoes: Evidencia[]): string {
  const por = new Map(citacoes.map((c) => [c.id, c]));
  return texto.replace(/\[(T\d+)\]/g, (bruto, id: string) => {
    const c = por.get(id);
    return c ? `(${c.nome}, ${t("rel.paginaCurta", { n: c.pagina + 1 })})` : bruto;
  });
}

interface Props {
  aoFechar: () => void;
  aoAbrirNaPagina: (caminho: string, pagina: number) => void;
}

export default function Relatorios({ aoFechar, aoAbrirNaPagina }: Props) {
  const provedor = useProvedor();
  const [colecoes, setColecoes] = useState<Colecao[]>([]);
  const [ativa, setAtiva] = useState<string | null>(null);
  const [novoNome, setNovoNome] = useState("");
  const [modelo, setModelo] = useState<ModeloRelatorio>("resumo");
  const [instrucao, setInstrucao] = useState("");
  const [progresso, setProgresso] = useState<Progresso | null>(null);
  const [preparo, setPreparo] = useState<Preparo | null>(null);
  const [texto, setTexto] = useState("");
  const [relatorio, setRelatorio] = useState<Relatorio | null>(null);
  const [ocupado, setOcupado] = useState(false);
  /** Texto mostrado ao lado do ícone girando enquanto uma tarefa roda. */
  const [etapa, setEtapa] = useState<Chave | null>(null);
  const [erro, setErro] = useState<string | null>(null);
  const [falhas, setFalhas] = useState<string[]>([]);

  const colecao = colecoes.find((c) => c.id === ativa) ?? null;
  const carregar = () =>
    rel.colecoes().then((l) => {
      setColecoes(l);
      setAtiva((a) => a ?? l[0]?.id ?? null);
    }, (e) => setErro(mensagemErro(e)));
  useEffect(() => void carregar(), []);
  useEffect(() => () => void invoke("ia_cancelar"), []);

  const rodar = async (f: () => Promise<void>, emAndamento: Chave | null = null) => {
    setErro(null);
    setOcupado(true);
    setEtapa(emAndamento);
    try {
      await f();
    } catch (e) {
      setErro(mensagemErro(e));
    } finally {
      setOcupado(false);
      setEtapa(null);
      setProgresso(null);
    }
  };

  const criar = () =>
    rodar(async () => {
      const nome = novoNome.trim() || t("rel.semNome");
      const id = await rel.criar(nome);
      setNovoNome("");
      setAtiva(id);
      await carregar();
    });

  const adicionar = () =>
    rodar(async () => {
      if (!colecao) return;
      const escolhidos = await open({ multiple: true, directory: false, filters: [{ name: "PDF", extensions: ["pdf"] }] });
      const lista = Array.isArray(escolhidos) ? escolhidos : escolhidos ? [escolhidos] : [];
      if (lista.length === 0) return;
      await rel.adicionar(colecao.id, lista);
      await carregar();
    });

  const indexar = () =>
    rodar(async () => {
      if (!colecao) return;
      const canal = new Channel<Progresso>();
      canal.onmessage = setProgresso;
      const r = await rel.indexar(colecao.id, canal);
      setFalhas(r.map((f) => `${f.nome}: ${mensagemErro(f.erro)}`));
      await carregar();
    }, "rel.indexandoAndamento");

  const preparar = () =>
    rodar(async () => {
      if (!colecao) return;
      setRelatorio(null);
      setTexto("");
      setPreparo(await rel.preparar(colecao.id, modelo, instrucao));
    }, "rel.preparando");

  const gerar = () =>
    rodar(async () => {
      if (!colecao || !preparo) return;
      setTexto("");
      const canal = new Channel<string>();
      let acumulado = "";
      canal.onmessage = (parte) => {
        acumulado += parte;
        setTexto(acumulado);
      };
      const r = await rel.gerar(colecao.id, modelo, instrucao, preparo.evidencias, provedor, canal);
      setRelatorio(r);
      setTexto(r.texto);
      setPreparo(null);
    }, "rel.gerando");

  const exportar = (formato: "md" | "html" | "pdf" | "docx") =>
    rodar(async () => {
      if (!relatorio || !colecao) return;
      const nomeFormato = formato === "docx" ? "Microsoft Word" : formato.toUpperCase();
      const destino = await save({ defaultPath: `${colecao.nome}.${formato}`, filters: [{ name: nomeFormato, extensions: [formato] }] });
      if (!destino) return;
      const fontes = relatorio.citacoes.map((c) => `- [${c.id}] ${c.nome}, ${t("rel.paginaCurta", { n: c.pagina + 1 })}: "${c.texto.slice(0, 160)}…"`).join("\n");
      const md = `# ${colecao.nome}\n\n${relatorio.texto}\n\n## ${t("rel.fontes")}\n\n${fontes}\n\n${t("rel.aviso")}\n`;
      if (formato === "html") {
        const corpo = renderToStaticMarkup(<Markdown texto={md} aoCitar={() => {}} />);
        const html = `<!DOCTYPE html><html lang="${idioma()}"><head><meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'"><title>${escapar(colecao.nome)}</title></head><body>${corpo}</body></html>`;
        await rel.exportar(html, "html", destino);
      } else {
        await rel.exportar(formato === "pdf" ? textoComFontes(md, relatorio.citacoes) : md, formato, destino);
      }
    }, "rel.salvando");

  const trechos = useMemo(() => {
    const lista = relatorio?.citacoes ?? preparo?.evidencias ?? [];
    return {
      rotulos: new Map(lista.map((c) => [c.id, { rotulo: `${c.nome}, ${t("rel.paginaCurta", { n: c.pagina + 1 })}`, dica: c.texto.slice(0, 300) }])),
      aoAbrir: (id: string) => {
        const c = lista.find((x) => x.id === id);
        if (c) aoAbrirNaPagina(c.caminho, c.pagina);
      },
    };
  }, [relatorio, preparo, aoAbrirNaPagina]);

  const remoto = provedor !== "local";
  const indexada = colecao && colecao.fontes.length > 0 && colecao.fontes.every((f) => f.indexadaEm !== null);

  return (
    <Aviso titulo={t("rel.titulo")} aoFechar={aoFechar} largo>
      <div className="relatorios" aria-busy={ocupado}>
        <aside className="rel-colecoes">
          <h3>{t("rel.colecoes")}</h3>
          <ul>
            {colecoes.map((c) => (
              <li key={c.id}>
                <button type="button" className={c.id === ativa ? "ligado" : ""} onClick={() => setAtiva(c.id)}>
                  {c.nome}
                  <small>{t("rel.nDocumentos", { n: c.fontes.length })}</small>
                </button>
              </li>
            ))}
          </ul>
          <div className="rel-nova">
            <input value={novoNome} onChange={(e) => setNovoNome(e.target.value)} placeholder={t("rel.novaColecao")} aria-label={t("rel.novaColecao")} maxLength={200} />
            <button type="button" className="icone" onClick={() => void criar()} disabled={ocupado} title={t("rel.criar")} aria-label={t("rel.criar")}>
              <FolderPlus size={18} />
            </button>
          </div>
        </aside>

        <section className="rel-principal">
          {!colecao && <p className="vazio">{t("rel.semColecao")}</p>}
          {colecao && (
            <>
              <div className="rel-topo">
                <h3>{colecao.nome}</h3>
                <button type="button" className="botao-texto" onClick={() => void adicionar()} disabled={ocupado}>
                  <FilePlus size={15} aria-hidden /> {t("rel.adicionar")}
                </button>
                <button type="button" className="botao-texto" onClick={() => void indexar()} disabled={ocupado || colecao.fontes.length === 0}>
                  <RefreshCw size={15} aria-hidden /> {t("rel.indexar")}
                </button>
                <button
                  type="button"
                  className="icone"
                  title={t("rel.excluirColecao")}
                  aria-label={t("rel.excluirColecao")}
                  disabled={ocupado}
                  onClick={() =>
                    void rodar(async () => {
                      if (!(await ask(t("rel.confirmarExcluir", { nome: colecao.nome }), { kind: "warning" }))) return;
                      await rel.excluir(colecao.id);
                      setAtiva(null);
                      await carregar();
                    })
                  }
                >
                  <Trash2 size={16} />
                </button>
              </div>
              {progresso && (
                <p className="dica" role="status">
                  {t("rel.indexando", { atual: progresso.atual, total: progresso.total, nome: progresso.nome })}
                </p>
              )}
              <table className="rel-fontes">
                <tbody>
                  {colecao.fontes.map((f) => (
                    <tr key={f.caminho}>
                      <td title={f.caminho}>{f.nome}</td>
                      <td>
                        {f.indexadaEm
                          ? t("rel.indexada", { paginas: f.paginas, trechos: f.trechos, data: formatarData(f.indexadaEm) })
                          : t("rel.naoIndexada")}
                        {f.semTexto > 0 && <span className="aviso-texto"> · {t("rel.semTexto", { n: f.semTexto })}</span>}
                      </td>
                      <td>
                        <button
                          type="button"
                          className="icone pequeno"
                          title={t("rel.remover")}
                          aria-label={t("rel.remover")}
                          disabled={ocupado}
                          onClick={() => void rodar(async () => (await rel.remover(colecao.id, f.caminho), await carregar()))}
                        >
                          <X size={14} />
                        </button>
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
              {falhas.length > 0 && (
                <ul className="ia-erro">
                  {falhas.map((f) => (
                    <li key={f}>{f}</li>
                  ))}
                </ul>
              )}

              <div className="rel-pedido">
                <EscolhaProvedor />
                {provedor === "local" && <ConfigModeloLocal />}
                <label>
                  {t("rel.modelo")}
                  <select value={modelo} onChange={(e) => setModelo(e.target.value as ModeloRelatorio)}>
                    {MODELOS.map((m) => (
                      <option key={m} value={m}>
                        {t(`rel.m.${m}` as Chave)}
                      </option>
                    ))}
                  </select>
                </label>
                <label>
                  {t("rel.instrucao")}
                  <textarea value={instrucao} onChange={(e) => setInstrucao(e.target.value)} rows={3} maxLength={4000} placeholder={t("rel.instrucaoDica")} />
                </label>
                <div className="acoes">
                  <button type="button" className="primario" onClick={() => void preparar()} disabled={ocupado || !indexada}>
                    <ListChecks size={16} aria-hidden /> {t("rel.preparar")}
                  </button>
                  {ocupado && texto && (
                    <button type="button" onClick={() => void invoke("ia_cancelar")}>
                      <Square size={14} aria-hidden /> {t("rel.parar")}
                    </button>
                  )}
                </div>
                {!indexada && colecao.fontes.length > 0 && <p className="dica">{t("rel.indexeAntes")}</p>}
                {etapa && (
                  <p className="rel-andamento" role="status">
                    <LoaderCircle size={18} aria-hidden />
                    {t(etapa)}
                  </p>
                )}
              </div>

              {preparo && (
                <div className="rel-consentimento" role="region" aria-label={t("rel.envio")}>
                  <h4>{remoto ? t("rel.envio") : t("rel.envioLocal")}</h4>
                  <p>
                    {remoto
                      ? t("rel.envioTexto", {
                          provedor: `${PROVEDORES[provedor].empresa} (${PROVEDORES[provedor].nome})`,
                          trechos: preparo.evidencias.length,
                          documentos: preparo.documentos,
                          caracteres: preparo.caracteres,
                        })
                      : t("rel.envioLocalTexto", { trechos: preparo.evidencias.length, documentos: preparo.documentos })}
                  </p>
                  {preparo.semEvidencia.length > 0 && <p className="aviso-texto">{t("rel.semEvidencia", { nomes: preparo.semEvidencia.join(", ") })}</p>}
                  <details>
                    <summary>{t("rel.verTrechos")}</summary>
                    <ol className="rel-trechos">
                      {preparo.evidencias.map((e) => (
                        <li key={e.id}>
                          <strong>
                            [{e.id}] {e.nome}, {t("rel.paginaCurta", { n: e.pagina + 1 })}
                            {e.ocr && ` · ${t("rel.ocr")}`}
                          </strong>
                          <p>{e.texto}</p>
                        </li>
                      ))}
                    </ol>
                  </details>
                  <div className="acoes">
                    <button type="button" onClick={() => setPreparo(null)} disabled={ocupado}>
                      {t("rel.cancelar")}
                    </button>
                    <button type="button" className="primario" onClick={() => void gerar()} disabled={ocupado || preparo.evidencias.length === 0}>
                      <Send size={15} aria-hidden /> {remoto ? t("rel.enviarGerar") : t("rel.gerar")}
                    </button>
                  </div>
                </div>
              )}

              {erro && (
                <p className="ia-erro" role="alert">
                  {erro}
                </p>
              )}

              {(texto || relatorio) && (
                <article className="rel-resultado" aria-live="polite">
                  <Markdown texto={texto} aoCitar={() => {}} trechos={trechos} />
                  {relatorio && (
                    <>
                      {relatorio.invalidas > 0 && <p className="aviso-texto">{t("rel.invalidas", { n: relatorio.invalidas })}</p>}
                      {relatorio.semCitacoes && <p className="aviso-texto">{t("rel.semCitacoes")}</p>}
                      <p className="dica">{t("rel.aviso")}</p>
                      <div className="acoes">
                        <button type="button" onClick={() => void exportar("md")}>{t("rel.exportarMd")}</button>
                        <button type="button" onClick={() => void exportar("html")}>{t("rel.exportarHtml")}</button>
                        <button type="button" onClick={() => void exportar("docx")}>{t("rel.exportarDocx")}</button>
                        <button type="button" onClick={() => void exportar("pdf")}>{t("rel.exportarPdf")}</button>
                      </div>
                    </>
                  )}
                </article>
              )}
            </>
          )}
        </section>
      </div>
    </Aviso>
  );
}

function escapar(s: string): string {
  return s.replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);
}
