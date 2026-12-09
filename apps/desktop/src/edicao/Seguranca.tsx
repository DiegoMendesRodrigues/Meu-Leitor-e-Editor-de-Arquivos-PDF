// SPDX-License-Identifier: GPL-3.0-or-later
// Tarja, higienização, assinatura digital e comparação de documentos.
import { useEffect, useRef, useState } from "react";
import { message, open, save } from "@tauri-apps/plugin-dialog";
import {
  api,
  urlPagina,
  type Achado,
  type CertificadoSistema,
  type Comparacao,
  type DocumentInfo,
  type Rect,
  type RelatorioAssinatura,
} from "../api";
import { dataPdf, formatarData, t, temChave } from "../i18n";
import Aviso from "../componentes/Aviso";
import Espera from "../componentes/Espera";
import { PX_POR_PT, tamanhoExibido, transformacaoCamada } from "../componentes/geometria";
import { FILTRO_PDF, dataAtualPdf, mensagemErro, paraPagina, retangulo } from "./acoes";

export type Area = [number, Rect];

/** Áreas marcadas para tarja numa página; clicar no × desmarca. */
export function CamadaTarjas({
  areas,
  pagina,
  doc,
  escala,
  aoRemover,
}: {
  areas: Area[];
  pagina: number;
  doc: DocumentInfo;
  escala: number;
  aoRemover: (indice: number) => void;
}) {
  const p = doc.pages[pagina];
  return (
    <div
      className="camada-tarjas"
      style={{ width: p.width * escala, height: p.height * escala, transform: transformacaoCamada(p, escala) }}
    >
      {areas.map(([n, [x, y, w, h]], i) =>
        n !== pagina ? null : (
          <div key={i} className="tarja" style={{ left: x * escala, top: y * escala, width: w * escala, height: h * escala }}>
            <button type="button" aria-label={t("tarja.desmarcar")} title={t("tarja.desmarcar")} onClick={() => aoRemover(i)}>
              ×
            </button>
          </div>
        ),
      )}
    </div>
  );
}

export function BarraTarja({
  doc,
  areas,
  aoMarcar,
  aoLimpar,
  aoAplicar,
}: {
  doc: DocumentInfo;
  areas: Area[];
  aoMarcar: (novas: Area[]) => void;
  aoLimpar: () => void;
  aoAplicar: (preto: boolean) => void;
}) {
  const [preto, setPreto] = useState(false);
  const [termo, setTermo] = useState("");
  const marcarTermo = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!termo.trim()) return;
    const { hits } = await api.pesquisar(doc.id, termo);
    aoMarcar(hits.flatMap((h) => h.rects.map((r): Area => [h.page, r])));
    if (hits.length === 0) await message(t("tarja.nada"), { title: t("tarja.titulo") });
  };
  return (
    <form className="barra-tarja" onSubmit={(e) => void marcarTermo(e)}>
      <span>{t("tarja.dica", { n: areas.length })}</span>
      <input value={termo} onChange={(e) => setTermo(e.target.value)} placeholder={t("tarja.termo")} aria-label={t("tarja.termo")} />
      <button type="submit">{t("tarja.marcar")}</button>
      <button type="button" onClick={aoLimpar} disabled={areas.length === 0}>
        {t("tarja.limpar")}
      </button>
      <select value={preto ? "preto" : "fundo"} onChange={(e) => setPreto(e.target.value === "preto")} aria-label={t("tarja.preencher")}>
        <option value="fundo">{t("tarja.fundo")}</option>
        <option value="preto">{t("tarja.preto")}</option>
      </select>
      <button type="button" className="primario" onClick={() => aoAplicar(preto)} disabled={areas.length === 0}>
        {t("tarja.aplicar")}
      </button>
    </form>
  );
}

export function DialogoHigienizar({
  doc,
  aoAplicar,
  aoFechar,
}: {
  doc: DocumentInfo;
  aoAplicar: (comentarios: boolean) => void;
  aoFechar: () => void;
}) {
  const [achados, setAchados] = useState<Achado[] | null>(null);
  const [comentarios, setComentarios] = useState(false);
  const [erro, setErro] = useState<string | null>(null);
  useEffect(() => {
    api.verificarSeguranca(doc.id).then(setAchados, (e) => setErro(mensagemErro(e)));
  }, [doc.id]);
  return (
    <Aviso titulo={t("higiene.titulo")} aoFechar={aoFechar}>
      <div className="form-impressao">
        {erro && <p className="erro">{erro}</p>}
        {achados?.length === 0 && <p>{t("higiene.nada")}</p>}
        {!!achados?.length && (
          <ul>
            {achados.map((a) => {
              const chave = `higiene.${a.code}`;
              return <li key={a.code}>{temChave(chave) ? t(chave, { n: a.count }) : a.code}</li>;
            })}
          </ul>
        )}
        <p className="dica">{t("higiene.dica")}</p>
        <label className="marcar">
          <input type="checkbox" checked={comentarios} onChange={(e) => setComentarios(e.target.checked)} />
          {t("higiene.comentarios")}
        </label>
        <div className="acoes">
          <button type="button" className="primario" onClick={() => aoAplicar(comentarios)}>
            {t("higiene.limpar")}
          </button>
        </div>
      </div>
    </Aviso>
  );
}

const CANTOS = ["br", "bl", "tr", "tl", "nenhum"] as const;

export function DialogoCertificado({
  doc,
  atual,
  aoAssinado,
  aoFechar,
}: {
  doc: DocumentInfo;
  atual: number;
  aoAssinado: (caminho: string) => void;
  aoFechar: () => void;
}) {
  const [certificados, setCertificados] = useState<CertificadoSistema[]>([]);
  /** Vazio: arquivo .pfx. */
  const [digital, setDigital] = useState("");
  const [arquivo, setArquivo] = useState("");
  const [senha, setSenha] = useState("");
  const [biblioteca, setBiblioteca] = useState(() => localStorage.getItem("token-biblioteca") ?? "");
  const [doToken, setDoToken] = useState<CertificadoSistema[]>([]);
  const [idToken, setIdToken] = useState("");
  const [carimbo, setCarimbo] = useState(() => localStorage.getItem("carimbo-url") ?? "");
  const [longoPrazo, setLongoPrazo] = useState(false);
  const [motivo, setMotivo] = useState("");
  const [local, setLocal] = useState("");
  const [canto, setCanto] = useState<(typeof CANTOS)[number]>("br");
  const [ocupado, setOcupado] = useState(false);
  const [erro, setErro] = useState<string | null>(null);

  useEffect(() => {
    api.certificados().then(setCertificados, () => setCertificados([]));
  }, []);

  const escolher = async () => {
    const c = await open({ multiple: false, directory: false, filters: [{ name: "PKCS#12", extensions: ["pfx", "p12"] }] });
    if (typeof c === "string") setArquivo(c);
  };

  const usaToken = digital === "token";

  const escolherBiblioteca = async () => {
    const c = await open({ multiple: false, directory: false });
    if (typeof c !== "string") return;
    setBiblioteca(c);
    setDoToken([]);
    setIdToken("");
  };

  const listarToken = async () => {
    setErro(null);
    setOcupado(true);
    try {
      const lista = await api.certificadosToken(biblioteca);
      localStorage.setItem("token-biblioteca", biblioteca);
      setDoToken(lista);
      setIdToken(lista[0]?.thumbprint ?? "");
      if (lista.length === 0) setErro(t("certificado.tokenVazio"));
    } catch (e) {
      setErro(mensagemErro(e));
    } finally {
      setOcupado(false);
    }
  };

  /** Quadro de 220 × 60 pt no canto escolhido da página como é exibida. */
  const quadro = (): Area | null => {
    if (canto === "nenhum") return null;
    const p = doc.pages[atual];
    const [largura, altura] = tamanhoExibido(p);
    const [w, h, margem] = [Math.min(220, largura - 20), 60, 36];
    const u = canto.endsWith("l") ? margem : largura - margem - w;
    const v = canto.startsWith("t") ? margem : altura - margem - h;
    return [atual, retangulo(paraPagina(u, v, p), paraPagina(u + w, v + h, p))];
  };

  const assinar = async () => {
    const destino = await save({ filters: FILTRO_PDF, defaultPath: doc.path.replace(/\.[^.\\/]+$/, " (assinado).pdf") });
    if (!destino) return;
    setErro(null);
    setOcupado(true);
    try {
      await api.assinar(
        doc.id,
        {
          signer: usaToken
            ? { kind: "token", library: biblioteca, pin: senha, id: idToken }
            : digital
              ? { kind: "store", thumbprint: digital }
              : { kind: "pfx", path: arquivo, password: senha },
          timestampUrl: carimbo.trim() || null,
          longTerm: longoPrazo && !!carimbo.trim(),
          reason: motivo,
          location: local,
          date: dataAtualPdf(),
          shownDate: formatarData(Date.now()),
          place: quadro(),
        },
        destino,
      );
      setSenha("");
      localStorage.setItem("carimbo-url", carimbo.trim());
      aoFechar();
      aoAssinado(destino);
    } catch (e) {
      setErro(mensagemErro(e));
    } finally {
      setOcupado(false);
    }
  };

  return (
    <Aviso titulo={t("certificado.titulo")} aoFechar={aoFechar} largo>
      <div className="form-impressao em-coluna" aria-busy={ocupado}>
        <p className="dica">{t("certificado.dica")}</p>
        {doc.modified && <p className="dica">{t("certificado.alterado")}</p>}
        <label>
            {t("certificado.origem")}
            <select
              value={digital}
              onChange={(e) => {
                setDigital(e.target.value);
                setSenha("");
              }}
            >
              <option value="">{t("certificado.arquivo")}</option>
              <option value="token">{t("certificado.token")}</option>
              {certificados.map((c) => (
                <option key={c.thumbprint} value={c.thumbprint}>
                  {t("certificado.item", { nome: c.name, emissor: c.issuer, validade: c.expires })}
                </option>
              ))}
            </select>
          </label>
        {usaToken && (
          <>
            <div className="acoes">
              <span>{biblioteca.split(/[\\/]/).pop()}</span>
              <button type="button" onClick={() => void escolherBiblioteca()}>
                {t("certificado.biblioteca")}
              </button>
              <button type="button" disabled={ocupado || !biblioteca} onClick={() => void listarToken()}>
                {t("certificado.listar")}
              </button>
            </div>
            <p className="dica">{t("certificado.bibliotecaDica")}</p>
            {doToken.length > 0 && (
              <>
                <label>
                  {t("certificado.titular")}
                  <select value={idToken} onChange={(e) => setIdToken(e.target.value)}>
                    {doToken.map((c) => (
                      <option key={c.thumbprint} value={c.thumbprint}>
                        {t("certificado.item", { nome: c.name, emissor: c.issuer, validade: c.expires })}
                      </option>
                    ))}
                  </select>
                </label>
                <label>
                  {t("certificado.pin")}
                  <input type="password" value={senha} onChange={(e) => setSenha(e.target.value)} autoComplete="off" />
                </label>
              </>
            )}
          </>
        )}
        {!digital && (
          <>
            <div className="acoes">
              <span>{arquivo.split(/[\\/]/).pop()}</span>
              <button type="button" onClick={() => void escolher()}>
                {t("certificado.escolher")}
              </button>
            </div>
            <label>
              {t("certificado.senha")}
              <input type="password" value={senha} onChange={(e) => setSenha(e.target.value)} autoComplete="off" />
            </label>
          </>
        )}
        <label>
          {t("certificado.motivo")}
          <input value={motivo} onChange={(e) => setMotivo(e.target.value)} />
        </label>
        <label>
          {t("certificado.local")}
          <input value={local} onChange={(e) => setLocal(e.target.value)} />
        </label>
        <label>
          {t("certificado.quadro", { n: atual + 1 })}
          <select value={canto} onChange={(e) => setCanto(e.target.value as (typeof CANTOS)[number])}>
            {CANTOS.map((c) => (
              <option key={c} value={c}>
                {t(c === "nenhum" ? "certificado.invisivel" : `marca.${c}`)}
              </option>
            ))}
          </select>
        </label>
        <label>
          {t("certificado.carimbo")}
          <input type="url" value={carimbo} onChange={(e) => setCarimbo(e.target.value)} placeholder="http://…" />
        </label>
        <p className="dica">{t("certificado.carimboDica")}</p>
        <label className="marcar">
          <input
            type="checkbox"
            checked={longoPrazo && !!carimbo.trim()}
            disabled={!carimbo.trim()}
            onChange={(e) => setLongoPrazo(e.target.checked)}
          />
          {t("certificado.longoPrazo")}
        </label>
        {ocupado && <Espera texto={t("certificado.aguarde")} />}
        {erro && (
          <p className="erro" role="alert">
            {erro}
          </p>
        )}
        <div className="acoes">
          <button type="button" className="primario" disabled={ocupado || (usaToken ? !idToken || !senha : !digital && !arquivo)} onClick={() => void assinar()}>
            {t("certificado.assinar")}
          </button>
        </div>
      </div>
    </Aviso>
  );
}

export function DialogoValidar({ doc, aoFechar }: { doc: DocumentInfo; aoFechar: () => void }) {
  const [lista, setLista] = useState<RelatorioAssinatura[] | null>(null);
  const [erro, setErro] = useState<string | null>(null);
  useEffect(() => {
    api.validarAssinaturas(doc.id).then(setLista, (e) => setErro(mensagemErro(e)));
  }, [doc.id]);
  return (
    <Aviso titulo={t("validar.titulo")} aoFechar={aoFechar} largo>
      <div className="form-impressao">
        {!lista && !erro && <Espera texto={t("validar.aguarde")} />}
        {erro && <p className="erro">{erro}</p>}
        {lista?.length === 0 && <p>{t("validar.nenhuma")}</p>}
        {lista?.map((a, i) => {
          const data = dataPdf(a.date);
          return (
            <section key={i} className="assinatura-digital">
              <h3>{a.name}</h3>
              <p className={a.intact ? "ok" : "erro"}>
                {a.intact ? t("validar.integra") : t("validar.invalida", { motivo: a.problem ?? "" })}
              </p>
              {a.intact && !a.wholeFile && <p className="atencao">{t("validar.depois")}</p>}
              <p className={a.trusted ? "ok" : "atencao"}>
                {a.trusted === null
                  ? t("validar.semConferencia")
                  : a.trusted
                    ? t(a.icpBrasil ? "validar.icp" : "validar.confiavel")
                    : t("validar.naoConfiavel", { detalhe: a.trustDetail })}
              </p>
              {a.expired && <p className="erro">{t("validar.vencido")}</p>}
              <p className="dica">{t("validar.emissor", { emissor: a.issuer })}</p>
              {data && (
                <p className="dica">{t(a.timestamp ? "validar.dataAssinante" : "validar.data", { data: formatarData(data) })}</p>
              )}
              {a.timestamp && (
                <p className={a.timestamp.trusted ? "ok" : "atencao"}>
                  {t(a.timestamp.trusted ? "validar.carimbo" : "validar.carimboNaoConfiavel", {
                    data: formatarData(dataPdf(a.timestamp.date) ?? new Date()),
                    autoridade: a.timestamp.authority,
                  })}
                </p>
              )}
              {a.longTerm && <p className="dica">{t("validar.longoPrazo")}</p>}
              {a.reason && <p className="dica">{t("validar.motivo", { motivo: a.reason })}</p>}
            </section>
          );
        })}
      </div>
    </Aviso>
  );
}

export function DialogoComparar({ doc, caminhoInicial, aoFechar }: { doc: DocumentInfo; caminhoInicial?: string | null; aoFechar: () => void }) {
  const [outro, setOutro] = useState<DocumentInfo | null>(null);
  const [resultado, setResultado] = useState<Comparacao | null>(null);
  const [atual, setAtual] = useState(0);
  const [ocupado, setOcupado] = useState(false);
  const [erro, setErro] = useState<string | null>(null);

  // O documento aberto só para comparar é fechado junto com a janela.
  useEffect(() => () => void (outro && api.fechar(outro.id)), [outro]);

  const rodar = async (acao: () => Promise<void>) => {
    setErro(null);
    setOcupado(true);
    try {
      await acao();
    } catch (e) {
      setErro(mensagemErro(e));
    } finally {
      setOcupado(false);
    }
  };

  const escolher = async (dado?: string) => {
    const caminho = dado ?? (await open({ multiple: false, directory: false, filters: FILTRO_PDF }));
    if (typeof caminho !== "string") return;
    await rodar(async () => {
      const { documento } = await api.abrir(caminho);
      setResultado(null);
      setOutro(documento);
      setResultado(await api.comparar(doc.id, documento.id));
      setAtual(0);
    });
  };

  const relatorio = async () => {
    const destino = await save({ filters: FILTRO_PDF, defaultPath: doc.path.replace(/\.[^.\\/]+$/, " (comparação).pdf") });
    if (!destino || !outro) return;
    await rodar(async () => {
      await api.relatorioComparacao(doc.id, outro.id, destino);
      await message(t("comparar.salvo"), { title: t("comparar.titulo") });
    });
  };

  // Versão do histórico: já chega escolhida.
  const inicial = useRef(caminhoInicial);
  useEffect(() => {
    if (inicial.current) void escolher(inicial.current);
    inicial.current = null;
    // Só ao abrir a janela.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const diferenca = resultado?.differences[atual];
  const lado = (qual: "old" | "new", documento: DocumentInfo) => {
    if (!resultado) return null;
    const tamanhos = qual === "old" ? resultado.oldSizes : resultado.newSizes;
    const pagina = diferenca?.[qual][0]?.[0] ?? diferenca?.[qual === "old" ? "new" : "old"][0]?.[0] ?? 0;
    const n = Math.min(pagina, tamanhos.length - 1);
    const [largura, altura] = tamanhos[n];
    return (
      <figure>
        <figcaption>
          {t(qual === "old" ? "comparar.original" : "comparar.novo", { arquivo: documento.fileName, n: n + 1 })}
        </figcaption>
        <div className="comparar-pagina">
          <img alt="" src={urlPagina(documento.id, n, Math.round(largura * PX_POR_PT), documento.revision)} />
          <svg viewBox={`0 0 ${largura} ${altura}`} aria-hidden>
            {resultado.differences.flatMap((d, i) =>
              d[qual]
                .filter((m) => m[0] === n)
                .map(([, [x, y, w, h]], k) => (
                  <rect
                    key={`${i}-${k}`}
                    x={x}
                    y={y}
                    width={w}
                    height={h}
                    className={`marca-${d.kind}${i === atual ? " atual" : ""}`}
                  />
                )),
            )}
          </svg>
        </div>
      </figure>
    );
  };

  return (
    <Aviso titulo={t("comparar.titulo")} aoFechar={aoFechar} largo>
      <div className="comparar">
        <div className="acoes">
          <button type="button" className={resultado ? "" : "primario"} disabled={ocupado} onClick={() => void escolher()}>
            {t("comparar.escolher")}
          </button>
          {resultado && (
            <button type="button" disabled={ocupado} onClick={() => void relatorio()}>
              {t("comparar.relatorio")}
            </button>
          )}
        </div>
        {!resultado && !ocupado && <p className="dica">{t("comparar.dica", { arquivo: doc.fileName })}</p>}
        {ocupado && <Espera texto={t("comparar.aguarde")} />}
        {erro && (
          <p className="erro" role="alert">
            {erro}
          </p>
        )}
        {resultado && outro && (
          <>
            <p>{t("comparar.total", { n: resultado.differences.length })}</p>
            <ol className="comparar-lista">
              {resultado.differences.map((d, i) => (
                <li key={i}>
                  <button type="button" className={i === atual ? "ligado" : ""} onClick={() => setAtual(i)}>
                    <strong>{t(`comparar.${d.kind}`)}</strong>{" "}
                    {d.before && <del>{d.before}</del>} {d.after && <ins>{d.after}</ins>}
                  </button>
                </li>
              ))}
            </ol>
            <div className="comparar-lados">
              {lado("old", doc)}
              {lado("new", outro)}
            </div>
          </>
        )}
      </div>
    </Aviso>
  );
}
