// SPDX-License-Identifier: GPL-3.0-or-later
// Texto com estilo por caractere: negrito, itálico, sublinhado e cor.
import { useRef, useState } from "react";
import { Bold, Italic, Underline } from "lucide-react";
import { t } from "../i18n";
import type { Trecho } from "./tipos";

export type Estilo = Omit<Trecho, "text">;
export interface TextoRico {
  texto: string;
  /** Um estilo para cada unidade de `texto`. */
  estilos: Estilo[];
}

export const textoRico = (texto: string, estilo: Estilo): TextoRico => ({
  texto,
  estilos: Array.from({ length: texto.length }, () => estilo),
});

const igual = (a: Estilo, b: Estilo) =>
  a.color === b.color && a.bold === b.bold && a.italic === b.italic && a.underline === b.underline;

/** Junta caracteres vizinhos de mesmo estilo. */
export function trechos({ texto, estilos }: TextoRico): Trecho[] {
  const saida: Trecho[] = [];
  let inicio = 0;
  for (let i = 1; i <= texto.length; i++) {
    if (i === texto.length || !igual(estilos[i], estilos[inicio])) {
      saida.push({ ...estilos[inicio], text: texto.slice(inicio, i) });
      inicio = i;
    }
  }
  return saida;
}

interface Props {
  valor: TextoRico;
  /** Estilo usado quando o texto está vazio. */
  base: Estilo;
  aoMudar: (v: TextoRico) => void;
}

export default function EditorTexto({ valor, base, aoMudar }: Props) {
  const campo = useRef<HTMLTextAreaElement>(null);
  const [selecao, setSelecao] = useState<[number, number]>([0, 0]);
  // Estilo do próximo texto digitado quando o campo está vazio.
  const [padrao, setPadrao] = useState(base);

  /** Intervalo selecionado, ou o texto inteiro. */
  const alvo = (): [number, number] => (selecao[1] > selecao[0] ? selecao : [0, valor.texto.length]);
  const primeiro = valor.estilos[alvo()[0]] ?? padrao;

  const estilizar = (mudanca: Partial<Estilo>) => {
    const [de, ate] = alvo();
    setPadrao({ ...padrao, ...mudanca });
    aoMudar({ ...valor, estilos: valor.estilos.map((e, i) => (i >= de && i < ate ? { ...e, ...mudanca } : e)) });
  };

  /** Mantém os estilos do que não mudou; o texto novo herda o do vizinho. */
  const digitar = (novo: string) => {
    const velho = valor.texto;
    let ini = 0;
    while (ini < velho.length && ini < novo.length && velho[ini] === novo[ini]) ini++;
    let fim = 0;
    while (fim < velho.length - ini && fim < novo.length - ini && velho[velho.length - 1 - fim] === novo[novo.length - 1 - fim]) fim++;
    const herdado = valor.estilos[ini - 1] ?? valor.estilos[ini] ?? padrao;
    aoMudar({
      texto: novo,
      estilos: [
        ...valor.estilos.slice(0, ini),
        ...Array.from({ length: novo.length - ini - fim }, () => herdado),
        ...valor.estilos.slice(velho.length - fim),
      ],
    });
  };

  const alternar = (chave: "bold" | "italic" | "underline", rotulo: "texto.negrito" | "texto.italico" | "texto.sublinhado", Icone: typeof Bold) => (
    <button
      type="button"
      className={primeiro[chave] ? "icone ligado" : "icone"}
      aria-pressed={primeiro[chave]}
      title={t(rotulo)}
      aria-label={t(rotulo)}
      // Preserva a seleção do campo de texto.
      onMouseDown={(e) => e.preventDefault()}
      onClick={() => estilizar({ [chave]: !primeiro[chave] })}
    >
      <Icone size={16} />
    </button>
  );

  return (
    <div className="editor-texto">
      <div className="linha-opcao">
        {alternar("bold", "texto.negrito", Bold)}
        {alternar("italic", "texto.italico", Italic)}
        {alternar("underline", "texto.sublinhado", Underline)}
        <input
          type="color"
          value={primeiro.color}
          title={t("texto.cor")}
          aria-label={t("texto.cor")}
          onChange={(e) => estilizar({ color: e.target.value })}
        />
        <span className="dica">{t("texto.dicaSelecao")}</span>
      </div>
      <textarea
        ref={campo}
        rows={3}
        autoFocus
        value={valor.texto}
        aria-label={t("texto.conteudo")}
        onChange={(e) => digitar(e.target.value)}
        onSelect={(e) => setSelecao([e.currentTarget.selectionStart, e.currentTarget.selectionEnd])}
      />
      <div className="editor-previa" aria-hidden>
        {trechos(valor).map((r, i) => (
          <span
            key={i}
            style={{
              color: r.color,
              fontWeight: r.bold ? 700 : 400,
              fontStyle: r.italic ? "italic" : "normal",
              textDecoration: r.underline ? "underline" : "none",
            }}
          >
            {r.text}
          </span>
        ))}
      </div>
    </div>
  );
}
