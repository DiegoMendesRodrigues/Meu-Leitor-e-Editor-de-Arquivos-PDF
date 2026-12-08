// SPDX-License-Identifier: GPL-3.0-or-later
// Diálogos de texto, link, cabeçalho/rodapé, marca-d'água, campo e assinatura.
import { useEffect, useRef, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { Trash2 } from "lucide-react";
import { api, type DocumentInfo, type Rect } from "../api";
import { formatarData, FUSO, t } from "../i18n";
import Aviso from "../componentes/Aviso";
import { FILTRO_IMAGEM, mensagemErro } from "./acoes";
import { FONTES, type Assinatura, type Conteudo, type EstiloTexto, type Modelo, type NovoCampo, type ObjetoPagina, type TipoCampo } from "./tipos";
import EditorTexto, { textoRico, trechos } from "./EditorTexto";

const PT_POR_MM = 72 / 25.4;

function Formulario({
  titulo,
  confirmar,
  desabilitado,
  aoConfirmar,
  aoFechar,
  extra,
  children,
}: {
  titulo: string;
  confirmar: string;
  desabilitado?: boolean;
  aoConfirmar: () => void;
  aoFechar: () => void;
  extra?: React.ReactNode;
  children: React.ReactNode;
}) {
  return (
    <Aviso titulo={titulo} aoFechar={aoFechar} largo>
      <form
        className="form-impressao"
        onSubmit={(e) => {
          e.preventDefault();
          aoConfirmar();
        }}
      >
        {children}
        <div className="acoes">
          {extra}
          <button type="button" onClick={aoFechar}>
            {t("senha.cancelar")}
          </button>
          <button type="submit" className="primario" disabled={desabilitado}>
            {confirmar}
          </button>
        </div>
      </form>
    </Aviso>
  );
}

function Linha({ rotulo, children }: { rotulo: string; children: React.ReactNode }) {
  return (
    <label className="linha-opcao">
      <span className="rotulo">{rotulo}</span>
      {children}
    </label>
  );
}

function Numero({ rotulo, valor, mudar, min = 0, max = 999 }: { rotulo: string; valor: number; mudar: (v: number) => void; min?: number; max?: number }) {
  return (
    <Linha rotulo={rotulo}>
      <input type="number" min={min} max={max} step="any" value={valor} onChange={(e) => mudar(Number(e.target.value) || 0)} />
    </Linha>
  );
}

function Marcar({ rotulo, valor, mudar }: { rotulo: string; valor: boolean; mudar: (v: boolean) => void }) {
  return (
    <label className="linha-opcao">
      <input type="checkbox" checked={valor} onChange={(e) => mudar(e.target.checked)} />
      {rotulo}
    </label>
  );
}

function CamposEstilo({ estilo, mudar }: { estilo: EstiloTexto; mudar: (e: EstiloTexto) => void }) {
  return (
    <>
      <Linha rotulo={t("texto.fonte")}>
        <select value={estilo.font} onChange={(e) => mudar({ ...estilo, font: e.target.value })}>
          {FONTES.map((f) => (
            <option key={f}>{f}</option>
          ))}
        </select>
      </Linha>
      <Numero rotulo={t("texto.tamanho")} valor={estilo.size} min={4} max={400} mudar={(size) => mudar({ ...estilo, size })} />
      <Linha rotulo={t("texto.cor")}>
        <input type="color" value={estilo.color} onChange={(e) => mudar({ ...estilo, color: e.target.value })} />
      </Linha>
      <Marcar rotulo={t("texto.negrito")} valor={estilo.bold} mudar={(bold) => mudar({ ...estilo, bold })} />
      <Marcar rotulo={t("texto.italico")} valor={estilo.italic} mudar={(italic) => mudar({ ...estilo, italic })} />
    </>
  );
}

const ESTILO: EstiloTexto = { font: "Arial", bold: false, italic: false, size: 12, color: "#000000" };

export function DialogoTextoNovo({
  pagina,
  rect,
  aoAplicar,
  aoFechar,
}: {
  pagina: number;
  rect: Rect;
  aoAplicar: (c: Conteudo) => void;
  aoFechar: () => void;
}) {
  const base = { color: "#000000", bold: false, italic: false, underline: false };
  const [rico, setRico] = useState(() => textoRico("", base));
  const [fonte, setFonte] = useState(ESTILO.font);
  const [tamanho, setTamanho] = useState(ESTILO.size);
  const [giro, setGiro] = useState(0);
  return (
    <Formulario
      titulo={t("texto.novo")}
      confirmar={t("texto.inserir")}
      desabilitado={!rico.texto.trim()}
      aoFechar={aoFechar}
      aoConfirmar={() =>
        aoAplicar({ type: "addText", page: pagina, rect, runs: trechos(rico), font: fonte, size: tamanho, rotate: giro })
      }
    >
      <EditorTexto valor={rico} base={base} aoMudar={setRico} />
      <Linha rotulo={t("texto.fonte")}>
        <select value={fonte} onChange={(e) => setFonte(e.target.value)}>
          {FONTES.map((f) => (
            <option key={f}>{f}</option>
          ))}
        </select>
      </Linha>
      <Numero rotulo={t("texto.tamanho")} valor={tamanho} min={4} max={400} mudar={setTamanho} />
      <Numero rotulo={t("texto.giro")} valor={giro} min={-360} max={360} mudar={setGiro} />
    </Formulario>
  );
}

export function DialogoTextoExistente({
  pagina,
  objeto,
  aoAplicar,
  aoFechar,
}: {
  pagina: number;
  objeto: ObjetoPagina;
  aoAplicar: (c: Conteudo) => void;
  aoFechar: () => void;
}) {
  const base = { color: objeto.color, bold: objeto.bold, italic: objeto.italic, underline: objeto.underline };
  const [rico, setRico] = useState(() => textoRico(objeto.text, base));
  const [tamanho, setTamanho] = useState(objeto.size);
  const [fonte, setFonte] = useState("");
  const [giro, setGiro] = useState(0);
  const aplicar = (excluir: boolean) =>
    aoAplicar({
      type: "editText",
      page: pagina,
      index: objeto.index,
      runs: excluir ? [] : trechos(rico),
      size: tamanho !== objeto.size ? tamanho : undefined,
      font: fonte || undefined,
      rotate: giro,
    });
  return (
    <Formulario
      titulo={t("objeto.editarTexto")}
      confirmar={t("texto.aplicar")}
      aoFechar={aoFechar}
      aoConfirmar={() => aplicar(false)}
      extra={
        <button type="button" onClick={() => aplicar(true)}>
          {t("objeto.excluir")}
        </button>
      }
    >
      <EditorTexto valor={rico} base={base} aoMudar={setRico} />
      <Linha rotulo={t("texto.fonte")}>
        <select value={fonte} onChange={(e) => setFonte(e.target.value)}>
          <option value="">{t("texto.manterFonte", { fonte: objeto.font })}</option>
          {FONTES.map((f) => (
            <option key={f}>{f}</option>
          ))}
        </select>
      </Linha>
      <Numero rotulo={t("texto.tamanho")} valor={tamanho} min={2} max={400} mudar={setTamanho} />
      <Numero rotulo={t("texto.giro")} valor={giro} min={-360} max={360} mudar={setGiro} />
      <p className="dica">{t("texto.dica")}</p>
    </Formulario>
  );
}

export function DialogoLink({
  doc,
  sobreTexto,
  aoConfirmar,
  aoFechar,
}: {
  doc: DocumentInfo;
  /** O link vem de um texto selecionado: oferece sublinhar. */
  sobreTexto: boolean;
  aoConfirmar: (url: string, destino: number | null, sublinhar: boolean) => void;
  aoFechar: () => void;
}) {
  const [url, setUrl] = useState("https://");
  const [pagina, setPagina] = useState(0);
  const [sublinhar, setSublinhar] = useState(sobreTexto);
  return (
    <Formulario
      titulo={t("link.titulo")}
      confirmar={t("link.inserir")}
      aoFechar={aoFechar}
      desabilitado={!pagina && url.length < 9}
      aoConfirmar={() => aoConfirmar(url, pagina ? Math.min(pagina, doc.pages.length) - 1 : null, sublinhar)}
    >
      <Linha rotulo={t("link.endereco")}>
        <input type="text" value={url} disabled={!!pagina} onChange={(e) => setUrl(e.target.value)} />
      </Linha>
      <Numero rotulo={t("link.pagina")} valor={pagina} max={doc.pages.length} mudar={(v) => setPagina(Math.max(0, Math.trunc(v)))} />
      <Marcar rotulo={t("link.sublinhar")} valor={sublinhar} mudar={setSublinhar} />
      {!sobreTexto && <p className="dica">{t("link.dica")}</p>}
    </Formulario>
  );
}

const POSICOES = ["tl", "tc", "tr", "bl", "bc", "br"] as const;

export function DialogoCabecalho({
  doc,
  atual,
  aoAplicar,
  aoFechar,
}: {
  doc: DocumentInfo;
  atual: number;
  aoAplicar: (c: Conteudo) => void;
  aoFechar: () => void;
}) {
  const [textos, setTextos] = useState<Record<string, string>>({ bc: t("cabecalho.padrao") });
  const [estilo, setEstilo] = useState({ ...ESTILO, size: 10 });
  const [margem, setMargem] = useState(10);
  const [primeiro, setPrimeiro] = useState(1);
  const [daAtual, setDaAtual] = useState(false);
  const stamps = POSICOES.flatMap((position) => (textos[position]?.trim() ? [{ position, text: textos[position] }] : []));
  return (
    <Formulario
      titulo={t("cabecalho.titulo")}
      confirmar={t("texto.aplicar")}
      aoFechar={aoFechar}
      desabilitado={stamps.length === 0}
      aoConfirmar={() =>
        aoAplicar({
          type: "stamps",
          pages: doc.pages.map((_, i) => i).slice(daAtual ? atual : 0),
          stamps,
          style: estilo,
          margin: margem * PT_POR_MM,
          firstNumber: Math.max(0, Math.trunc(primeiro)),
          date: new Intl.DateTimeFormat("pt-BR", { timeZone: FUSO }).format(new Date()),
        })
      }
    >
      {POSICOES.map((p) => (
        <Linha rotulo={t(`cabecalho.${p}`)} key={p}>
          <input type="text" value={textos[p] ?? ""} onChange={(e) => setTextos({ ...textos, [p]: e.target.value })} />
        </Linha>
      ))}
      <p className="dica">{t("cabecalho.dica")}</p>
      <CamposEstilo estilo={estilo} mudar={setEstilo} />
      <Numero rotulo={t("cabecalho.margem")} valor={margem} mudar={setMargem} />
      <Numero rotulo={t("cabecalho.primeiro")} valor={primeiro} max={100000} mudar={setPrimeiro} />
      <Marcar rotulo={t("cabecalho.daAtual")} valor={daAtual} mudar={setDaAtual} />
    </Formulario>
  );
}

export function DialogoMarca({
  doc,
  atual,
  aoAplicar,
  aoFechar,
}: {
  doc: DocumentInfo;
  atual: number;
  aoAplicar: (c: Conteudo) => void;
  aoFechar: () => void;
}) {
  const [texto, setTexto] = useState(t("marca.padrao"));
  const [estilo, setEstilo] = useState({ ...ESTILO, size: 64, bold: true, color: "#888888" });
  const [opacidade, setOpacidade] = useState(30);
  const [angulo, setAngulo] = useState(45);
  const [todas, setTodas] = useState(true);
  const [local, setLocal] = useState("c");
  return (
    <Formulario
      titulo={t("marca.titulo")}
      confirmar={t("texto.aplicar")}
      aoFechar={aoFechar}
      desabilitado={!texto.trim()}
      aoConfirmar={() =>
        aoAplicar({
          type: "watermark",
          pages: todas ? doc.pages.map((_, i) => i) : [atual],
          text: texto,
          style: estilo,
          opacity: opacidade / 100,
          angle: angulo,
          position: local,
        })
      }
    >
      <Linha rotulo={t("texto.conteudo")}>
        <input type="text" value={texto} onChange={(e) => setTexto(e.target.value)} />
      </Linha>
      <button
        type="button"
        onClick={() => {
          setTexto(t("marca.textoSeguranca", { data: formatarData(Date.now()) }));
          setEstilo({ ...estilo, size: 28 });
        }}
      >
        {t("marca.seguranca")}
      </button>
      <Linha rotulo={t("marca.posicao")}>
        <select value={local} onChange={(e) => setLocal(e.target.value)}>
          {(["c", "tl", "tr", "bl", "br"] as const).map((p) => (
            <option key={p} value={p}>
              {t(`marca.${p}`)}
            </option>
          ))}
        </select>
      </Linha>
      <CamposEstilo estilo={estilo} mudar={setEstilo} />
      <Numero rotulo={t("marca.opacidade")} valor={opacidade} min={5} max={100} mudar={setOpacidade} />
      <Numero rotulo={t("marca.angulo")} valor={angulo} min={-180} max={180} mudar={setAngulo} />
      <Marcar rotulo={t("corte.todas")} valor={todas} mudar={setTodas} />
    </Formulario>
  );
}

const TIPOS: TipoCampo[] = ["text", "checkbox", "radio", "choice", "signature"];
const CALCULOS = ["SUM", "PRD", "AVG", "MIN", "MAX"];

export function DialogoCampo({
  pagina,
  rect,
  aoConfirmar,
  aoFechar,
}: {
  pagina: number;
  rect: Rect;
  aoConfirmar: (campo: NovoCampo) => void;
  aoFechar: () => void;
}) {
  const [tipo, setTipo] = useState<TipoCampo>("text");
  const [nome, setNome] = useState("");
  const [valor, setValor] = useState("");
  const [opcoes, setOpcoes] = useState("");
  const [obrigatorio, setObrigatorio] = useState(false);
  const [linhas, setLinhas] = useState(false);
  const [calculo, setCalculo] = useState("");
  const [fontes, setFontes] = useState("");
  const lista = (s: string) => s.split(";").map((v) => v.trim()).filter(Boolean);
  const botao = tipo === "checkbox" || tipo === "radio";
  const confirmar = () =>
    aoConfirmar({
      page: pagina,
      rect: botao ? [rect[0], rect[1], 14, 14] : rect,
      kind: tipo,
      name: nome.trim(),
      required: obrigatorio,
      multiline: linhas,
      value: valor,
      options: lista(opcoes),
      calculation: tipo === "text" && calculo ? { op: calculo, fields: lista(fontes) } : null,
    });
  return (
    <Formulario titulo={t("campo.titulo")} confirmar={t("campo.criar")} desabilitado={!nome.trim()} aoConfirmar={confirmar} aoFechar={aoFechar}>
      <Linha rotulo={t("campo.tipo")}>
        <select value={tipo} onChange={(e) => setTipo(e.target.value as TipoCampo)}>
          {TIPOS.map((v) => (
            <option key={v} value={v}>
              {t(`campo.${v}`)}
            </option>
          ))}
        </select>
      </Linha>
      <Linha rotulo={t("campo.nome")}>
        <input type="text" value={nome} onChange={(e) => setNome(e.target.value)} />
      </Linha>
      {(tipo === "text" || tipo === "choice" || tipo === "radio") && (
        <Linha rotulo={t(tipo === "radio" ? "campo.alternativa" : "campo.valor")}>
          <input type="text" value={valor} onChange={(e) => setValor(e.target.value)} />
        </Linha>
      )}
      {tipo === "choice" && (
        <Linha rotulo={t("campo.opcoes")}>
          <input type="text" value={opcoes} onChange={(e) => setOpcoes(e.target.value)} />
        </Linha>
      )}
      {tipo === "radio" && <p className="dica">{t("campo.dicaOpcao")}</p>}
      <Marcar rotulo={t("campo.obrigatorio")} valor={obrigatorio} mudar={setObrigatorio} />
      {tipo === "text" && (
        <>
          <Marcar rotulo={t("campo.linhas")} valor={linhas} mudar={setLinhas} />
          <Linha rotulo={t("campo.calculo")}>
            <select value={calculo} onChange={(e) => setCalculo(e.target.value)}>
              <option value="">{t("campo.semCalculo")}</option>
              {CALCULOS.map((c) => (
                <option key={c} value={c}>
                  {t(`campo.${c as "SUM"}`)}
                </option>
              ))}
            </select>
          </Linha>
          {calculo && (
            <Linha rotulo={t("campo.dosCampos")}>
              <input type="text" value={fontes} onChange={(e) => setFontes(e.target.value)} />
            </Linha>
          )}
        </>
      )}
    </Formulario>
  );
}

type Modo = "draw" | "typed" | "image";

/** Área para desenhar a assinatura com mouse, caneta ou toque. */
function Quadro({ tracos, mudar }: { tracos: number[][]; mudar: (t: number[][]) => void }) {
  const ativo = useRef(false);
  const ponto = (e: React.PointerEvent) => {
    const c = e.currentTarget.getBoundingClientRect();
    return [e.clientX - c.left, e.clientY - c.top];
  };
  return (
    <svg
      className="quadro-assinatura"
      aria-label={t("assinatura.desenhe")}
      onPointerDown={(e) => {
        e.currentTarget.setPointerCapture(e.pointerId);
        ativo.current = true;
        mudar([...tracos, ponto(e)]);
      }}
      onPointerMove={(e) => {
        if (ativo.current) mudar([...tracos.slice(0, -1), [...tracos[tracos.length - 1], ...ponto(e)]]);
      }}
      onPointerUp={() => (ativo.current = false)}
    >
      {tracos.map((s, i) => (
        <polyline key={i} points={s.join(" ")} fill="none" stroke="currentColor" strokeWidth={2} />
      ))}
    </svg>
  );
}

export function DialogoAssinatura({
  aoEscolher,
  aoFechar,
}: {
  aoEscolher: (a: Assinatura) => void;
  aoFechar: () => void;
}) {
  const [modo, setModo] = useState<Modo>("draw");
  const [tracos, setTracos] = useState<number[][]>([]);
  const [nome, setNome] = useState("");
  const [imagem, setImagem] = useState<string | null>(null);
  const [modelo, setModelo] = useState("");
  const [modelos, setModelos] = useState<Modelo[]>([]);
  const [erro, setErro] = useState<string | null>(null);

  const carregar = () => api.listarAssinaturas().then(setModelos).catch((e) => setErro(mensagemErro(e)));
  useEffect(() => {
    void carregar();
  }, []);

  const atual: Assinatura | null =
    modo === "draw"
      ? tracos.some((s) => s.length >= 4)
        ? { kind: "draw", strokes: tracos }
        : null
      : modo === "typed"
        ? nome.trim()
          ? { kind: "typed", name: nome.trim() }
          : null
        : imagem
          ? { kind: "image", path: imagem }
          : null;

  const usar = async () => {
    if (!atual) return;
    if (modelo.trim()) {
      try {
        await api.salvarAssinatura(modelo.trim(), atual);
      } catch (e) {
        setErro(mensagemErro(e));
        return;
      }
    }
    aoEscolher(atual);
  };

  return (
    <Formulario titulo={t("assinatura.titulo")} confirmar={t("assinatura.usar")} desabilitado={!atual} aoConfirmar={() => void usar()} aoFechar={aoFechar}>
      {modelos.length > 0 && (
        <ul className="juntar-lista">
          {modelos.map((m) => (
            <li key={m.id}>
              <span>{m.nome}</span>
              <button type="button" onClick={() => aoEscolher(m.assinatura)}>
                {t("assinatura.usar")}
              </button>
              <button
                type="button"
                className="icone pequeno"
                aria-label={`${t("assinatura.apagar")}: ${m.nome}`}
                title={t("assinatura.apagar")}
                onClick={() => void api.removerAssinatura(m.id).then(carregar)}
              >
                <Trash2 size={14} />
              </button>
            </li>
          ))}
        </ul>
      )}
      <div className="linha-opcao">
        {(["draw", "typed", "image"] as const).map((m) => (
          <label key={m}>
            <input type="radio" name="modo" checked={modo === m} onChange={() => setModo(m)} /> {t(`assinatura.${m}`)}
          </label>
        ))}
      </div>
      {modo === "draw" && (
        <>
          <Quadro tracos={tracos} mudar={setTracos} />
          <button type="button" onClick={() => setTracos([])}>
            {t("assinatura.limpar")}
          </button>
        </>
      )}
      {modo === "typed" && (
        <input
          type="text"
          className="assinatura-digitada"
          value={nome}
          placeholder={t("assinatura.nome")}
          aria-label={t("assinatura.nome")}
          onChange={(e) => setNome(e.target.value)}
        />
      )}
      {modo === "image" && (
        <Linha rotulo={imagem?.split(/[\\/]/).pop() ?? t("assinatura.semImagem")}>
          <button
            type="button"
            onClick={() =>
              void open({ multiple: false, directory: false, filters: FILTRO_IMAGEM }).then(
                (p) => typeof p === "string" && setImagem(p),
              )
            }
          >
            {t("assinatura.escolher")}
          </button>
        </Linha>
      )}
      <Linha rotulo={t("assinatura.modelo")}>
        <input type="text" value={modelo} onChange={(e) => setModelo(e.target.value)} />
      </Linha>
      <p className="dica">{t("assinatura.dica")}</p>
      {erro && (
        <p className="erro" role="alert">
          {erro}
        </p>
      )}
    </Formulario>
  );
}
