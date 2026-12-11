// SPDX-License-Identifier: GPL-3.0-or-later
// Exportar para outros formatos, reconhecer texto (OCR) e salvar em PDF/A.
import { useState } from "react";
import { message, save } from "@tauri-apps/plugin-dialog";
import { api, urlPagina, type DocumentInfo, type Formato, type NivelPdfa, type Palavra, type Validacao, NOME_NIVEL } from "../api";
import { t, temChave, type Chave } from "../i18n";
import Aviso from "../componentes/Aviso";
import Espera from "../componentes/Espera";
import { tamanhoExibido } from "../componentes/geometria";
import { mensagemErro } from "./acoes";
import InstalarTesseract from "../componentes/InstalarTesseract";
import type { Conteudo } from "./tipos";

const FORMATOS: { valor: Formato; extensao: string; rotulo: Chave }[] = [
  { valor: "docx", extensao: "docx", rotulo: "exportar.docx" },
  { valor: "docxFlow", extensao: "docx", rotulo: "exportar.docxCorrido" },
  { valor: "docxWord", extensao: "docx", rotulo: "exportar.docxWord" },
  { valor: "doc", extensao: "doc", rotulo: "exportar.doc" },
  { valor: "xlsx", extensao: "xlsx", rotulo: "exportar.xlsx" },
  { valor: "pptx", extensao: "pptx", rotulo: "exportar.pptx" },
  { valor: "rtf", extensao: "rtf", rotulo: "exportar.rtf" },
  { valor: "html", extensao: "html", rotulo: "exportar.html" },
  { valor: "txt", extensao: "txt", rotulo: "exportar.txt" },
  { valor: "png", extensao: "png", rotulo: "exportar.png" },
  { valor: "jpg", extensao: "jpg", rotulo: "exportar.jpg" },
  { valor: "tiff", extensao: "tiff", rotulo: "exportar.tiff" },
];

/** Roda uma conversão mostrando andamento e erro dentro do diálogo. */
function useTarefa(mensagem?: string) {
  const [ocupado, setOcupado] = useState(false);
  const [erro, setErro] = useState<string | null>(null);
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
  const estado = (
    <>
      {ocupado && <Espera texto={mensagem || t("conversao.aguarde")} />}
      {erro && (
        <p className="erro" role="alert">
          {erro}
        </p>
      )}
      {erro && <InstalarTesseract erro={erro} />}
    </>
  );
  return { ocupado, rodar, estado };
}

interface Props {
  doc: DocumentInfo;
  aoFechar: () => void;
}

export function DialogoExportar({ doc, aoFechar }: Props) {
  const [formato, setFormato] = useState<Formato>("docx");
  const [paginas, setPaginas] = useState("");
  const [dpi, setDpi] = useState(150);
  const { ocupado, rodar, estado } = useTarefa();
  const escolhido = FORMATOS.find((f) => f.valor === formato)!;
  const imagem = formato === "png" || formato === "jpg" || formato === "tiff";

  const exportar = async () => {
    const destino = await save({
      defaultPath: doc.path.replace(/\.[^.\\/]+$/, `.${escolhido.extensao}`),
      filters: [{ name: t(escolhido.rotulo), extensions: [escolhido.extensao] }],
    });
    if (!destino) return;
    await rodar(async () => {
      const arquivos = await api.exportar(doc.id, formato, paginas, dpi, destino);
      aoFechar();
      await message(t("exportar.pronto", { n: arquivos }), { title: t("exportar.titulo") });
    });
  };

  return (
    <Aviso titulo={t("exportar.titulo")} aoFechar={aoFechar}>
      <div className="form-impressao" aria-busy={ocupado}>
        <label>
          {t("exportar.formato")}
          <select value={formato} onChange={(e) => setFormato(e.target.value as Formato)}>
            {FORMATOS.map((f) => (
              <option key={f.valor} value={f.valor}>
                {t(f.rotulo)}
              </option>
            ))}
          </select>
        </label>
        <label>
          {t("conversao.paginas")}
          <input value={paginas} onChange={(e) => setPaginas(e.target.value)} placeholder={t("conversao.todas")} />
        </label>
        {imagem && (
          <label>
            {t("exportar.resolucao")}
            <select value={dpi} onChange={(e) => setDpi(Number(e.target.value))}>
              {[96, 150, 200, 300, 600].map((v) => (
                <option key={v} value={v}>
                  {v} dpi
                </option>
              ))}
            </select>
          </label>
        )}
        {estado}
        <div className="acoes">
          <button type="button" className="primario" disabled={ocupado} onClick={() => void exportar()}>
            {t("exportar.confirmar")}
          </button>
        </div>
      </div>
    </Aviso>
  );
}

/** Mensagem mostrada depois de gravar a cópia PDF/A ou PDF/X. */
export function resultadoValidacao(v: Validacao, padrao: string): { texto: string; aviso: boolean } {
  const lista = (titulo: string, itens: string[]) => [titulo, "", ...itens.map((i) => `• ${i}`)].join("\n");
  switch (v.tipo) {
    case "verapdf":
      return v.aprovado
        ? { texto: t("pdfa.validado", { padrao }), aviso: false }
        : { texto: lista(t("pdfa.reprovado", { padrao }), v.falhas), aviso: true };
    case "proprio": {
      if (v.problemas.length === 0) return { texto: t("pdfa.conferidoX", { padrao }), aviso: false };
      const nomes = v.problemas.map((c) => {
        const chave = `padroes.item.${c}`;
        return temChave(chave) ? t(chave) : c;
      });
      return { texto: lista(t("pdfa.problemasX", { padrao }), nomes), aviso: true };
    }
    default:
      return { texto: t("pdfa.pronto", { padrao }), aviso: false };
  }
}

export function DialogoPdfa({ doc, nivel, aoFechar }: Props & { nivel: NivelPdfa }) {
  const [validando, setValidando] = useState(false);
  const { ocupado, rodar, estado } = useTarefa(validando ? t("pdfa.validando") : undefined);
  const padrao = NOME_NIVEL[nivel];
  const titulo = t("pdfa.titulo", { padrao });

  const gravar = async () => {
    const destino = await save({
      defaultPath: doc.path.replace(/\.[^.\\/]+$/, ` (${padrao.replace("/", "-")}).pdf`),
      filters: [{ name: padrao, extensions: ["pdf"] }],
    });
    if (!destino) return;
    await rodar(async () => {
      await api.salvarPdfa(doc.id, nivel, destino);
      setValidando(true);
      const v = await api.validarPadrao(nivel, destino).catch((): Validacao => ({ tipo: "semValidador" }));
      aoFechar();
      const { texto, aviso } = resultadoValidacao(v, padrao);
      await message(texto, { title: titulo, kind: aviso ? "warning" : "info" });
    });
  };

  return (
    <Aviso titulo={titulo} aoFechar={aoFechar}>
      <div className="form-impressao" aria-busy={ocupado}>
        <p className="dica">{t(nivel.startsWith("x") ? "pdfa.dicaX" : "pdfa.dica")}</p>
        {estado}
        <div className="acoes">
          <button type="button" className="primario" disabled={ocupado} onClick={() => void gravar()}>
            {t("pdfa.confirmar")}
          </button>
        </div>
      </div>
    </Aviso>
  );
}

/** Abaixo disto a palavra vai para a revisão. */
const CONFIANCA = 75;
const MAX_REVISAO = 200;

/** Recorte da página mostrando a palavra reconhecida. */
function Recorte({ doc, pagina, palavra }: { doc: DocumentInfo; pagina: number; palavra: Palavra }) {
  const [largura] = tamanhoExibido(doc.pages[pagina]);
  const [x, y, w, h] = palavra.rect;
  const escala = Math.min(28 / Math.max(h, 1), 160 / Math.max(w, 1));
  return (
    <span className="recorte" style={{ width: (w + 4) * escala, height: (h + 4) * escala }}>
      <img
        alt=""
        src={urlPagina(doc.id, pagina, largura * 3, doc.revision)}
        style={{ width: largura * escala, left: -(x - 2) * escala, top: -(y - 2) * escala }}
      />
    </span>
  );
}

interface PropsOcr extends Props {
  atual: number;
  aoAplicar: (conteudo: Conteudo) => void;
}

export function DialogoOcr({ doc, atual, aoFechar, aoAplicar }: PropsOcr) {
  const [todas, setTodas] = useState(true);
  const [resultado, setResultado] = useState<[number, Palavra[]][] | null>(null);
  const [progresso, setProgresso] = useState("");
  const { ocupado, rodar, estado } = useTarefa(progresso);

  const reconhecer = () =>
    rodar(async () => {
      const pedidas = todas ? doc.pages.map((_, i) => i) : [atual];
      const achadas: [number, Palavra[]][] = [];
      for (const [n, pagina] of pedidas.entries()) {
        setProgresso(t("ocr.progresso", { atual: n + 1, total: pedidas.length }));
        // Páginas que já têm texto não precisam de reconhecimento.
        if ((await api.textoPagina(doc.id, pagina)).length > 0) continue;
        achadas.push(...(await api.reconhecer(doc.id, [pagina])));
      }
      setProgresso("");
      setResultado(achadas.filter(([, palavras]) => palavras.length > 0));
    });

  const duvidosas = (resultado ?? [])
    .flatMap(([pagina, palavras], p) => palavras.map((palavra, i) => ({ pagina, palavra, p, i })))
    .filter((d) => d.palavra.confidence < CONFIANCA)
    .slice(0, MAX_REVISAO);

  const corrigir = (p: number, i: number, texto: string) =>
    setResultado((r) =>
      r!.map(([pagina, palavras], k) => [
        pagina,
        k === p ? palavras.map((w, n) => (n === i ? { ...w, text: texto } : w)) : palavras,
      ]),
    );

  return (
    <Aviso titulo={t("ocr.titulo")} aoFechar={aoFechar} largo>
      <div className="form-impressao" aria-busy={ocupado}>
        {resultado === null ? (
          <>
            <p className="dica">{t("ocr.dica")}</p>
            <label className="marcar">
              <input type="radio" checked={todas} onChange={() => setTodas(true)} />
              {t("ocr.todas")}
            </label>
            <label className="marcar">
              <input type="radio" checked={!todas} onChange={() => setTodas(false)} />
              {t("ocr.atual", { n: atual + 1 })}
            </label>
            {estado}
            <div className="acoes">
              <button type="button" className="primario" disabled={ocupado} onClick={() => void reconhecer()}>
                {t("ocr.reconhecer")}
              </button>
            </div>
          </>
        ) : resultado.length === 0 ? (
          <p>{t("ocr.nada")}</p>
        ) : (
          <>
            <p>
              {t("ocr.resultado", {
                palavras: resultado.reduce((n, [, w]) => n + w.length, 0),
                duvidas: duvidosas.length,
              })}
            </p>
            <ul className="revisao">
              {duvidosas.map((d) => (
                <li key={`${d.p}-${d.i}`}>
                  <span>{t("ocr.pagina", { n: d.pagina + 1 })}</span>
                  <Recorte doc={doc} pagina={d.pagina} palavra={d.palavra} />
                  <input
                    value={d.palavra.text}
                    onChange={(e) => corrigir(d.p, d.i, e.target.value)}
                    aria-label={t("ocr.correcao")}
                  />
                </li>
              ))}
            </ul>
            <div className="acoes">
              <button type="button" onClick={() => aoAplicar({ type: "textLayer", pages: resultado, visible: true })}>
                {t("ocr.editavel")}
              </button>
              <button
                type="button"
                className="primario"
                onClick={() => aoAplicar({ type: "textLayer", pages: resultado, visible: false })}
              >
                {t("ocr.pesquisavel")}
              </button>
            </div>
          </>
        )}
      </div>
    </Aviso>
  );
}
