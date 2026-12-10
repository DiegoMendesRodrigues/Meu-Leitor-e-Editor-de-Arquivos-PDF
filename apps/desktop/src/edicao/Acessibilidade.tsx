// SPDX-License-Identifier: GPL-3.0-or-later
// Verificação e correção de acessibilidade e verificação de padrões.
import { useEffect, useState } from "react";
import { ArrowDown, ArrowUp } from "lucide-react";
import { api, urlPagina, type DocumentInfo, type Marca, type Operacao, type Padrao, type Problema } from "../api";
import { t, temChave } from "../i18n";
import Aviso from "../componentes/Aviso";
import Espera from "../componentes/Espera";
import { transformacaoCamada } from "../componentes/geometria";
import { mensagemErro } from "./acoes";

const TIPOS = ["P", "H1", "H2", "H3", "H4", "L", "LI", "Table", "TR", "TH", "TD", "Figure", "Caption", "Link"];
const PREVIA = 300;

const nome = (prefixo: string, codigo: string) => {
  const chave = `${prefixo}.${codigo}`;
  return temChave(chave) ? t(chave) : codigo;
};

interface Props {
  doc: DocumentInfo;
  aoEditar: (op: Operacao) => Promise<unknown>;
  aoFechar: () => void;
}

export function DialogoAcessibilidade({ doc, aoEditar, aoFechar }: Props) {
  const [aba, setAba] = useState<"verificar" | "marcacao">("verificar");
  const [problemas, setProblemas] = useState<Problema[] | null>(null);
  const [marcas, setMarcas] = useState<Marca[] | null>(null);
  const [titulo, setTitulo] = useState(doc.title ?? doc.fileName.replace(/\.[^.]+$/, ""));
  const [idioma, setIdioma] = useState("pt-BR");
  const [escolhida, setEscolhida] = useState<number | null>(null);
  const [ocupado, setOcupado] = useState(false);
  const [erro, setErro] = useState("");

  useEffect(() => {
    const falha = (e: unknown) => setErro(mensagemErro(e));
    api.acessibilidade(doc.id).then(setProblemas).catch(falha);
    api.marcacao(doc.id).then(setMarcas).catch(falha);
  }, [doc.id, doc.revision]);

  const aplicar = async (op: Operacao) => {
    setOcupado(true);
    await aoEditar(op);
    setOcupado(false);
  };

  const atual = marcas?.find((m) => m.id === escolhida) ?? null;
  const pagina = atual?.page ?? marcas?.find((m) => m.page !== null)?.page ?? 0;
  const tamanho = doc.pages[pagina];
  const deitada = tamanho.rotation % 180 !== 0;
  const escala = PREVIA / (deitada ? tamanho.height : tamanho.width);
  const semMarcas = marcas?.length === 0;

  return (
    <Aviso largo titulo={t("acess.titulo")} aoFechar={aoFechar}>
      {(ocupado || !problemas || !marcas) && !erro && <Espera texto={t("verificando")} />}
      <div className="abas-dialogo" role="tablist">
        {(["verificar", "marcacao"] as const).map((a) => (
          <button key={a} role="tab" aria-selected={aba === a} className={aba === a ? "ligado" : ""} onClick={() => setAba(a)}>
            {t(a === "verificar" ? "acess.verificar" : "acess.marcacao")}
          </button>
        ))}
      </div>

      {aba === "verificar" && (
        <>
          {problemas?.length === 0 && <p>{t("acess.nada")}</p>}
          <ul className="lista-verificacao">
            {problemas?.map((p) => (
              <li key={p.code} className={p.severity}>
                <strong>{nome("acess.severidade", p.severity ?? "aviso")}</strong>
                <span>{nome("acess.item", p.code)}</span>
                <small>{p.count > 1 ? p.count : ""}</small>
              </li>
            ))}
          </ul>
          <fieldset disabled={doc.protected || ocupado}>
            <legend>{t("acess.corrigir")}</legend>
            <label>
              {t("acess.tituloDoc")}
              <input value={titulo} onChange={(e) => setTitulo(e.target.value)} />
            </label>
            <label>
              {t("acess.idioma")}
              <select value={idioma} onChange={(e) => setIdioma(e.target.value)}>
                {["pt-BR", "pt-PT", "en-US", "es-ES", "fr-FR", "de-DE"].map((i) => (
                  <option key={i}>{i}</option>
                ))}
              </select>
            </label>
            <button onClick={() => void aplicar({ type: "describe", title: titulo, language: idioma })} disabled={!titulo.trim()}>
              {t("acess.aplicarDescricao")}
            </button>
            <button onClick={() => void aplicar({ type: "autoTag" })} disabled={!semMarcas}>
              {t("acess.marcarAutomatico")}
            </button>
          </fieldset>
          <p className="dica">{t("acess.limite")}</p>
        </>
      )}

      {aba === "marcacao" && (
        <>
          {semMarcas && <p>{t("acess.semElementos")}</p>}
          <div className="marcacao">
            <ol>
              {marcas?.map((m, i) => (
                <li key={m.id} className={m.id === escolhida ? "ligado" : ""} style={{ paddingLeft: 6 + m.depth * 12 }}>
                  <button className="marca-nome" onClick={() => setEscolhida(m.id)} aria-pressed={m.id === escolhida}>
                    <strong>
                      {i + 1}. {m.role}
                    </strong>
                    <span>{m.alt ?? m.text}</span>
                  </button>
                </li>
              ))}
            </ol>
            {!semMarcas && (
              <div className="marcacao-previa" style={{ width: PREVIA, height: escala * (deitada ? tamanho.width : tamanho.height) }}>
                <img src={urlPagina(doc.id, pagina, PREVIA * 2, doc.revision)} alt="" width={PREVIA} />
                <div
                  className="camada-tarjas"
                  style={{
                    width: tamanho.width * escala,
                    height: tamanho.height * escala,
                    transform: transformacaoCamada(tamanho, escala),
                  }}
                >
                  {marcas?.map((m, i) =>
                    m.page === pagina && m.rect ? (
                      <div
                        key={m.id}
                        className={m.id === escolhida ? "marca-caixa ligado" : "marca-caixa"}
                        style={{
                          left: m.rect[0] * escala,
                          top: m.rect[1] * escala,
                          width: m.rect[2] * escala,
                          height: m.rect[3] * escala,
                        }}
                      >
                        <span>{i + 1}</span>
                      </div>
                    ) : null,
                  )}
                </div>
              </div>
            )}
          </div>
          {atual && (
            <FormularioMarca
              key={`${atual.id}-${doc.revision}`}
              marca={atual}
              desabilitado={doc.protected || ocupado}
              aoAplicar={(mudanca) => void aplicar({ type: "editTag", id: atual.id, role: null, alt: null, shift: 0, ...mudanca })}
            />
          )}
        </>
      )}
      {erro && (
        <p className="ia-erro" role="alert">
          {erro}
        </p>
      )}
    </Aviso>
  );
}

function FormularioMarca({
  marca,
  desabilitado,
  aoAplicar,
}: {
  marca: Marca;
  desabilitado: boolean;
  aoAplicar: (mudanca: { role?: string; alt?: string; shift?: number }) => void;
}) {
  const [alt, setAlt] = useState(marca.alt ?? "");
  return (
    <fieldset disabled={desabilitado}>
      <legend>{t("acess.elemento")}</legend>
      <label>
        {t("acess.tipo")}
        <select value={marca.role} onChange={(e) => aoAplicar({ role: e.target.value })}>
          {!TIPOS.includes(marca.role) && <option>{marca.role}</option>}
          {TIPOS.map((tipo) => (
            <option key={tipo}>{tipo}</option>
          ))}
        </select>
      </label>
      <label>
        {t("acess.textoAlternativo")}
        <input value={alt} onChange={(e) => setAlt(e.target.value)} />
      </label>
      <button onClick={() => aoAplicar({ alt })} disabled={alt === (marca.alt ?? "")}>
        {t("acess.salvarTexto")}
      </button>
      <button onClick={() => aoAplicar({ shift: -1 })} title={t("acess.subir")} aria-label={t("acess.subir")}>
        <ArrowUp size={15} />
      </button>
      <button onClick={() => aoAplicar({ shift: 1 })} title={t("acess.descer")} aria-label={t("acess.descer")}>
        <ArrowDown size={15} />
      </button>
    </fieldset>
  );
}

export function DialogoPadroes({ doc, aoFechar }: { doc: DocumentInfo; aoFechar: () => void }) {
  const [padrao, setPadrao] = useState<Padrao>("pdfx4");
  const [problemas, setProblemas] = useState<Problema[] | null>(null);
  const [erro, setErro] = useState("");

  useEffect(() => {
    setProblemas(null);
    setErro("");
    api
      .padroes(doc.id, padrao)
      .then(setProblemas)
      .catch((e) => setErro(mensagemErro(e)));
  }, [doc.id, doc.revision, padrao]);

  return (
    <Aviso largo titulo={t("padroes.titulo")} aoFechar={aoFechar}>
      {!problemas && !erro && <Espera texto={t("verificando")} />}
      <label>
        {t("padroes.padrao")}{" "}
        <select value={padrao} onChange={(e) => setPadrao(e.target.value as Padrao)}>
          <option value="pdfx4">PDF/X-4</option>
          <option value="pdfx1a">PDF/X-1a</option>
          <option value="pdfa">PDF/A</option>
        </select>
      </label>
      {problemas?.length === 0 && <p>{t("padroes.nada")}</p>}
      <ul className="lista-verificacao">
        {problemas?.map((p) => (
          <li key={p.code}>
            <span>{nome("padroes.item", p.code)}</span>
            <small>{p.count > 1 ? p.count : ""}</small>
          </li>
        ))}
      </ul>
      <p className="dica">{t("padroes.limite")}</p>
      {erro && (
        <p className="ia-erro" role="alert">
          {erro}
        </p>
      )}
    </Aviso>
  );
}
