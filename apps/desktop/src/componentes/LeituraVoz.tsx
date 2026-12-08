// SPDX-License-Identifier: GPL-3.0-or-later
// Leitura em voz alta, frase a frase, com destaque na página.
import { useEffect, useRef, useState } from "react";
import { Pause, Play, SkipBack, SkipForward, X } from "lucide-react";
import { api, type DocumentInfo, type Rect, type TextSpan } from "../api";
import { t } from "../i18n";
import { mostrarErro } from "../edicao/acoes";

interface Frase {
  texto: string;
  rects: Rect[];
}

/** Junta os trechos da página em frases, guardando onde cada uma está. */
export function frases(trechos: TextSpan[]): Frase[] {
  const saida: Frase[] = [];
  let texto = "";
  let rects: Rect[] = [];
  const fechar = () => {
    if (texto.trim()) saida.push({ texto: texto.trim(), rects });
    texto = "";
    rects = [];
  };
  for (const trecho of trechos) {
    // Palavra cortada por hífen no fim da linha volta a ser uma só.
    texto = texto.endsWith("- ") ? texto.slice(0, -2) : texto;
    texto += `${trecho.text.trim()} `;
    rects.push(trecho.rect);
    if (/[.!?:;]["”')\]]?\s$/.test(texto) || texto.length > 300) fechar();
  }
  fechar();
  return saida;
}

/** Texto marcado pelo usuário, com onde ele começa. */
export interface Selecao {
  texto: string;
  page: number;
  rects: Rect[];
}

/** Divide a seleção em frases; todas destacam a área marcada. */
export function frasesDaSelecao({ texto, rects }: Selecao): Frase[] {
  return texto
    .replace(/-\r?\n/g, "")
    .replace(/\s+/g, " ")
    .split(/(?<=[.!?:;])\s+/)
    .filter((f) => f.trim())
    .map((f) => ({ texto: f.trim(), rects }));
}

const temVozDoNavegador = () => "speechSynthesis" in window && speechSynthesis.getVoices().length > 0;

interface Props {
  doc: DocumentInfo;
  /** Página onde a leitura começa. */
  inicio: number;
  /** Se houver, só ela é lida. */
  selecao: Selecao | null;
  aoDestacar: (fala: { page: number; rects: Rect[] } | null) => void;
  irPara: (pagina: number, deslocamentoPt?: number) => void;
  aoFechar: () => void;
}

export default function LeituraVoz({ doc, inicio, selecao, aoDestacar, irPara, aoFechar }: Props) {
  const [pagina, setPagina] = useState(inicio);
  const [lista, setLista] = useState<Frase[] | null>(null);
  const [indice, setIndice] = useState(0);
  const [tocando, setTocando] = useState(true);
  const [velocidade, setVelocidade] = useState(() => Number(localStorage.getItem("voz-velocidade")) || 1);
  /** Cada fala nova invalida os eventos da anterior. */
  const vez = useRef(0);
  /** Voz do Piper, quando instalada; `null` enquanto não se sabe. */
  const [neural, setNeural] = useState<boolean | null>(null);
  useEffect(() => void api.temVozNeural().then(setNeural, () => setNeural(false)), []);

  // As vozes do navegador carregam depois da primeira consulta.
  useEffect(() => void (window.speechSynthesis && speechSynthesis.getVoices()), []);

  useEffect(() => {
    if (selecao) return setLista(frasesDaSelecao(selecao));
    let vivo = true;
    setLista(null);
    api
      .textoPagina(doc.id, pagina)
      .then((s) => vivo && setLista(frases(s)))
      .catch((e) => void mostrarErro(e));
    return () => void (vivo = false);
  }, [doc.id, doc.revision, pagina, selecao]);

  const avancar = () => {
    if (lista && indice + 1 < lista.length) return setIndice(indice + 1);
    if (!selecao && pagina + 1 < doc.pages.length) {
      setIndice(0);
      setLista(null);
      return setPagina(pagina + 1);
    }
    // Fim da seleção: o botão de continuar recomeça do início dela.
    if (selecao) setIndice(0);
    setTocando(false);
  };

  useEffect(() => {
    const frase = lista?.[indice];
    if (lista && lista.length === 0) {
      avancar();
      return;
    }
    if (!frase) return;
    aoDestacar({ page: pagina, rects: frase.rects });
    irPara(pagina, frase.rects[0]?.[1] ?? 0);
    if (!tocando || neural === null) return;
    const minha = ++vez.current;
    const proxima = () => minha === vez.current && avancar();
    const nativa = !neural && temVozDoNavegador();
    const audio = new Audio();
    const falhou = (e: unknown) => {
      if (minha !== vez.current) return;
      setTocando(false);
      void mostrarErro(e);
    };
    // Pequena espera para a lista de vozes e o cancelamento anterior.
    const espera = setTimeout(() => {
      if (neural) {
        api
          .sintetizar(frase.texto, velocidade)
          .then((wav) => {
            if (minha !== vez.current) return;
            audio.src = URL.createObjectURL(new Blob([wav], { type: "audio/wav" }));
            audio.onended = proxima;
            return audio.play();
          })
          .catch(falhou);
      } else if (temVozDoNavegador()) {
        const fala = new SpeechSynthesisUtterance(frase.texto);
        fala.lang = "pt-BR";
        fala.voice = speechSynthesis.getVoices().find((v) => v.lang.replace("_", "-").startsWith("pt-BR")) ?? null;
        fala.rate = velocidade;
        fala.onend = proxima;
        speechSynthesis.speak(fala);
      } else {
        api.falar(frase.texto, velocidade).then(proxima, falhou);
      }
    }, 120);
    return () => {
      clearTimeout(espera);
      vez.current++;
      if (neural) {
        audio.pause();
        if (audio.src) URL.revokeObjectURL(audio.src);
      } else if (nativa || temVozDoNavegador()) speechSynthesis.cancel();
      else void api.pararFala();
    };
    // `avancar` muda junto com `lista` e `indice`.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [lista, indice, tocando, velocidade, neural]);

  useEffect(() => () => aoDestacar(null), []); // eslint-disable-line react-hooks/exhaustive-deps

  const botao = (rotulo: string, filho: React.ReactNode, acao: () => void, desabilitado = false) => (
    <button type="button" className="icone" title={rotulo} aria-label={rotulo} onClick={acao} disabled={desabilitado}>
      {filho}
    </button>
  );

  return (
    <div className="voz" role="toolbar" aria-label={t("voz.titulo")}>
      <strong>{t(selecao ? "voz.selecao" : "voz.titulo")}</strong>
      {botao(t("voz.anterior"), <SkipBack size={16} />, () => setIndice(indice - 1), indice === 0)}
      {botao(
        tocando ? t("voz.pausar") : t("voz.continuar"),
        tocando ? <Pause size={16} /> : <Play size={16} />,
        () => setTocando(!tocando),
      )}
      {botao(t("voz.proxima"), <SkipForward size={16} />, avancar)}
      <select
        value={velocidade}
        aria-label={t("voz.velocidade")}
        onChange={(e) => {
          localStorage.setItem("voz-velocidade", e.target.value);
          setVelocidade(Number(e.target.value));
        }}
      >
        {[0.75, 1, 1.25, 1.5, 2].map((v) => (
          <option key={v} value={v}>
            {v.toLocaleString("pt-BR")}×
          </option>
        ))}
      </select>
      <span>{t("sensiveis.pagina", { n: pagina + 1 })}</span>
      {botao(t("prop.fechar"), <X size={16} />, aoFechar)}
    </div>
  );
}
