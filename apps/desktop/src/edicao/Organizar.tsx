// SPDX-License-Identifier: GPL-3.0-or-later
// Organização de páginas: tudo é montado aqui e aplicado como uma única operação.
import { useEffect, useRef, useState } from "react";
import { message, open, save } from "@tauri-apps/plugin-dialog";
import {
  ArrowLeft,
  ArrowRight,
  Copy,
  FileInput,
  FileOutput,
  FilePlus,
  Replace,
  RotateCcw,
  RotateCw,
  Scissors,
  Trash2,
} from "lucide-react";
import { api, urlPagina, type DocumentInfo, type Operacao, type OrigemPagina } from "../api";
import { t } from "../i18n";
import { tamanhoExibido } from "../componentes/geometria";
import { FILTRO_PDF, mostrarErro } from "./acoes";

interface Item {
  chave: number;
  origem: OrigemPagina;
}

const A4 = { width: 595, height: 842 };
const LARGURA = 132;
const ALTURA = Math.round(LARGURA * 1.42);

interface Props {
  doc: DocumentInfo;
  aoAplicar: (op: Operacao) => void;
  aoFechar: () => void;
}

export default function Organizar({ doc, aoAplicar, aoFechar }: Props) {
  const proxima = useRef(doc.pages.length);
  const [itens, setItens] = useState<Item[]>(() =>
    doc.pages.map((_, i) => ({ chave: i, origem: { from: "doc", page: i, rotate: 0 } })),
  );
  const [arquivos, setArquivos] = useState<string[]>([]);
  const [marcados, setMarcados] = useState<Set<number>>(new Set());
  const [alterado, setAlterado] = useState(false);
  const [porArquivo, setPorArquivo] = useState(1);
  const arrastando = useRef<number | null>(null);
  /** Um arrasto que reordenou não deve também marcar a página. */
  const arrastou = useRef(false);
  const dpr = window.devicePixelRatio || 1;

  useEffect(() => {
    const soltar = () => (arrastando.current = null);
    window.addEventListener("pointerup", soltar);
    return () => window.removeEventListener("pointerup", soltar);
  }, []);

  // Esc fecha sem aplicar, como as outras janelas.
  useEffect(() => {
    const tecla = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      e.preventDefault();
      e.stopPropagation();
      aoFechar();
    };
    window.addEventListener("keydown", tecla, true);
    return () => window.removeEventListener("keydown", tecla, true);
  }, [aoFechar]);

  const mudar = (novos: Item[]) => {
    setItens(novos);
    setAlterado(true);
  };
  const nova = (origem: OrigemPagina): Item => ({ chave: proxima.current++, origem });
  const escolhidos = itens.filter((i) => marcados.has(i.chave));
  const nenhum = escolhidos.length === 0;

  /** Insere logo depois da última página marcada (ou no fim). */
  const inserir = (novos: Item[]) => {
    let pos = itens.length;
    for (let i = itens.length - 1; i >= 0; i--) {
      if (marcados.has(itens[i].chave)) {
        pos = i + 1;
        break;
      }
    }
    mudar([...itens.slice(0, pos), ...novos, ...itens.slice(pos)]);
  };

  const girar = (graus: number) =>
    mudar(
      itens.map((i) =>
        marcados.has(i.chave) && i.origem.from !== "blank"
          ? { ...i, origem: { ...i.origem, rotate: (i.origem.rotate + graus + 360) % 360 } }
          : i,
      ),
    );

  const excluir = () => {
    mudar(itens.filter((i) => !marcados.has(i.chave)));
    setMarcados(new Set());
  };

  const mover = (de: number, para: number) => {
    if (de === para || para < 0 || para >= itens.length) return;
    const novos = [...itens];
    const [item] = novos.splice(de, 1);
    novos.splice(para, 0, item);
    mudar(novos);
  };

  /** Pede um PDF e devolve suas páginas como itens. */
  const lerArquivo = async (): Promise<Item[] | null> => {
    const caminho = await open({ multiple: false, directory: false, filters: FILTRO_PDF });
    if (typeof caminho !== "string") return null;
    try {
      const total = await api.paginasDoArquivo(caminho);
      const file = arquivos.length;
      setArquivos([...arquivos, caminho]);
      return Array.from({ length: total }, (_, page) => nova({ from: "file", file, page, rotate: 0 }));
    } catch (e) {
      await mostrarErro(e);
      return null;
    }
  };

  const substituir = async () => {
    const novos = await lerArquivo();
    if (!novos) return;
    const primeira = itens.findIndex((i) => marcados.has(i.chave));
    const restantes = itens.filter((i) => !marcados.has(i.chave));
    mudar([...restantes.slice(0, primeira), ...novos, ...restantes.slice(primeira)]);
    setMarcados(new Set());
  };

  // Extrair e dividir usam o documento como está, sem as mudanças pendentes.
  const extrair = async () => {
    const paginas = escolhidos.flatMap((i) => (i.origem.from === "doc" ? [i.origem.page] : []));
    const destino = await save({ filters: FILTRO_PDF, defaultPath: doc.path.replace(/\.pdf$/i, " - páginas.pdf") });
    if (!destino) return;
    try {
      await api.extrair(doc.id, paginas, destino);
      await message(t("organizar.extraido"), { title: t("organizar.titulo") });
    } catch (e) {
      await mostrarErro(e);
    }
  };

  const dividir = async () => {
    const pasta = await open({ directory: true, title: t("organizar.pasta") });
    if (typeof pasta !== "string") return;
    try {
      const n = await api.dividir(doc.id, porArquivo, pasta);
      await message(t("organizar.dividido", { n }), { title: t("organizar.titulo") });
    } catch (e) {
      await mostrarErro(e);
    }
  };

  const botao = (rotulo: string, Icone: typeof Copy, acao: () => void, desabilitado = false) => (
    <button type="button" onClick={acao} disabled={desabilitado} title={rotulo}>
      <Icone size={16} aria-hidden /> {rotulo}
    </button>
  );

  return (
    <div className="organizar" role="dialog" aria-modal="true" aria-label={t("organizar.titulo")}>
      <header className="organizar-barra">
        {botao(t("organizar.esquerda"), RotateCcw, () => girar(-90), nenhum)}
        {botao(t("organizar.direita"), RotateCw, () => girar(90), nenhum)}
        {botao(t("organizar.excluir"), Trash2, excluir, nenhum || escolhidos.length === itens.length)}
        {botao(t("organizar.duplicar"), Copy, () => inserir(escolhidos.map((i) => nova(i.origem))), nenhum)}
        {botao(t("organizar.branco"), FilePlus, () => inserir([nova({ from: "blank", ...A4 })]))}
        {botao(t("organizar.inserir"), FileInput, () => void lerArquivo().then((n) => n && inserir(n)))}
        {botao(t("organizar.substituir"), Replace, () => void substituir(), nenhum)}
        <span className="separador" />
        {botao(t("organizar.extrair"), FileOutput, () => void extrair(), alterado || nenhum)}
        {botao(t("organizar.dividir"), Scissors, () => void dividir(), alterado)}
        <input
          type="number"
          min={1}
          value={porArquivo}
          aria-label={t("organizar.porArquivo")}
          title={t("organizar.porArquivo")}
          onChange={(e) => setPorArquivo(Math.max(1, Math.trunc(Number(e.target.value)) || 1))}
        />
        <span className="espaco" />
        <button type="button" onClick={aoFechar}>
          {t("senha.cancelar")}
        </button>
        <button
          type="button"
          className="primario"
          disabled={!alterado}
          onClick={() => aoAplicar({ type: "arrange", pages: itens.map((i) => i.origem), files: arquivos })}
        >
          {t("organizar.aplicar")}
        </button>
      </header>
      <p className="dica">{t("organizar.dica")}</p>
      <ol className="organizar-grade">
        {itens.map((item, posicao) => {
          const o = item.origem;
          const marcado = marcados.has(item.chave);
          const [w, h] = o.from === "doc" ? tamanhoExibido(doc.pages[o.page]) : [A4.width, A4.height];
          const deitada = o.from !== "blank" && o.rotate % 180 !== 0;
          return (
            <li key={item.chave}>
              <button
                type="button"
                className={marcado ? "miniatura atual" : "miniatura"}
                aria-pressed={marcado}
                aria-label={t("painel.paginaN", { n: posicao + 1 })}
                onClick={() => {
                  if (arrastou.current) return;
                  const novos = new Set(marcados);
                  if (marcado) novos.delete(item.chave);
                  else novos.add(item.chave);
                  setMarcados(novos);
                }}
                onPointerDown={() => {
                  arrastando.current = item.chave;
                  arrastou.current = false;
                }}
                onPointerEnter={() => {
                  const de = itens.findIndex((i) => i.chave === arrastando.current);
                  if (de >= 0 && de !== posicao) {
                    arrastou.current = true;
                    mover(de, posicao);
                  }
                }}
                onKeyDown={(e) => {
                  if (e.altKey && e.key === "ArrowLeft") mover(posicao, posicao - 1);
                  if (e.altKey && e.key === "ArrowRight") mover(posicao, posicao + 1);
                }}
              >
                <span className="organizar-folha" style={{ width: LARGURA, height: ALTURA }}>
                  {o.from === "doc" ? (
                    <img
                      src={urlPagina(doc.id, o.page, LARGURA * dpr, doc.revision)}
                      style={{
                        maxWidth: deitada ? ALTURA : LARGURA,
                        maxHeight: deitada ? LARGURA : ALTURA,
                        aspectRatio: `${w} / ${h}`,
                        transform: `rotate(${o.rotate}deg)`,
                      }}
                      loading="lazy"
                      alt=""
                      draggable={false}
                    />
                  ) : (
                    <span className="organizar-marcador">
                      {o.from === "blank"
                        ? t("organizar.emBranco")
                        : `${arquivos[o.file]?.split(/[\\/]/).pop()} · ${o.page + 1}${o.rotate ? ` · ${o.rotate}°` : ""}`}
                    </span>
                  )}
                </span>
                <span>{posicao + 1}</span>
              </button>
              <span className="organizar-setas">
                <button type="button" className="icone pequeno" onClick={() => mover(posicao, posicao - 1)} aria-label={t("organizar.antes")}>
                  <ArrowLeft size={14} />
                </button>
                <button type="button" className="icone pequeno" onClick={() => mover(posicao, posicao + 1)} aria-label={t("organizar.depois")}>
                  <ArrowRight size={14} />
                </button>
              </span>
            </li>
          );
        })}
      </ol>
    </div>
  );
}
