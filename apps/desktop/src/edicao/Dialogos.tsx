// SPDX-License-Identifier: GPL-3.0-or-later
// Diálogos de edição: nota, corte de margens, compactação e proteção.
import { useState } from "react";
import { api, type DocumentInfo, type Operacao } from "../api";
import { formatarTamanho, t } from "../i18n";
import Aviso from "../componentes/Aviso";
import { mensagemErro } from "./acoes";

function Acoes({ confirmar, desabilitado, aoCancelar }: { confirmar: string; desabilitado?: boolean; aoCancelar: () => void }) {
  return (
    <div className="acoes">
      <button type="button" onClick={aoCancelar}>
        {t("senha.cancelar")}
      </button>
      <button type="submit" className="primario" disabled={desabilitado}>
        {confirmar}
      </button>
    </div>
  );
}

const enviarCom = (acao: () => void) => (e: React.FormEvent) => {
  e.preventDefault();
  acao();
};

export function DialogoNota({ aoConfirmar, aoFechar }: { aoConfirmar: (texto: string) => void; aoFechar: () => void }) {
  const [texto, setTexto] = useState("");
  return (
    <Aviso titulo={t("nota.titulo")} aoFechar={aoFechar}>
      <form className="form-impressao" onSubmit={enviarCom(() => aoConfirmar(texto.trim()))}>
        <textarea rows={4} value={texto} autoFocus aria-label={t("nota.titulo")} onChange={(e) => setTexto(e.target.value)} />
        <Acoes confirmar={t("nota.adicionar")} desabilitado={!texto.trim()} aoCancelar={aoFechar} />
      </form>
    </Aviso>
  );
}

const PT_POR_MM = 72 / 25.4;

export function DialogoCorte({
  doc,
  atual,
  aoAplicar,
  aoFechar,
}: {
  doc: DocumentInfo;
  atual: number;
  aoAplicar: (op: Operacao) => void;
  aoFechar: () => void;
}) {
  const [margens, setMargens] = useState({ top: 0, bottom: 0, left: 0, right: 0 });
  const [todas, setTodas] = useState(false);
  const aplicar = () =>
    aoAplicar({
      type: "crop",
      pages: todas ? doc.pages.map((_, i) => i) : [atual],
      top: margens.top * PT_POR_MM,
      right: margens.right * PT_POR_MM,
      bottom: margens.bottom * PT_POR_MM,
      left: margens.left * PT_POR_MM,
    });
  return (
    <Aviso titulo={t("corte.titulo")} aoFechar={aoFechar}>
      <form className="form-impressao" onSubmit={enviarCom(aplicar)}>
        {(["top", "bottom", "left", "right"] as const).map((lado) => (
          <label className="linha-opcao" key={lado}>
            <span className="rotulo">{t(`corte.${lado}`)}</span>
            <input
              type="number"
              min={0}
              step={1}
              value={margens[lado]}
              onChange={(e) => setMargens({ ...margens, [lado]: Math.max(0, Number(e.target.value) || 0) })}
            />
          </label>
        ))}
        <label className="linha-opcao">
          <input type="checkbox" checked={todas} onChange={(e) => setTodas(e.target.checked)} />
          {t("corte.todas")}
        </label>
        <p className="dica">{t("corte.dica")}</p>
        <Acoes confirmar={t("corte.aplicar")} desabilitado={!Object.values(margens).some(Boolean)} aoCancelar={aoFechar} />
      </form>
    </Aviso>
  );
}

const PERFIS = [
  { id: "tela", dpi: 96, quality: 60 },
  { id: "leitura", dpi: 150, quality: 70 },
  { id: "impressao", dpi: 300, quality: 82 },
] as const;

export function DialogoCompactar({
  doc,
  aoAplicar,
  aoFechar,
}: {
  doc: DocumentInfo;
  aoAplicar: (op: Operacao) => void;
  aoFechar: () => void;
}) {
  const [perfil, setPerfil] = useState<(typeof PERFIS)[number]>(PERFIS[1]);
  return (
    <Aviso titulo={t("compactar.titulo")} aoFechar={aoFechar}>
      <form
        className="form-impressao"
        onSubmit={enviarCom(() => aoAplicar({ type: "compress", dpi: perfil.dpi, quality: perfil.quality }))}
      >
        <p>{t("compactar.atual", { tamanho: formatarTamanho(doc.fileSize) })}</p>
        {PERFIS.map((p) => (
          <label className="linha-opcao" key={p.id}>
            <input type="radio" name="perfil" checked={perfil.id === p.id} onChange={() => setPerfil(p)} />
            {t(`compactar.${p.id}`)}
          </label>
        ))}
        <p className="dica">{t("compactar.dica")}</p>
        <Acoes confirmar={t("compactar.aplicar")} aoCancelar={aoFechar} />
      </form>
    </Aviso>
  );
}

export function DialogoProteger({
  doc,
  aoDocumento,
  aoFechar,
}: {
  doc: DocumentInfo;
  aoDocumento: (d: DocumentInfo) => void;
  aoFechar: () => void;
}) {
  const [abrir, setAbrir] = useState("");
  const [dono, setDono] = useState("");
  const [permissoes, setPermissoes] = useState({ print: true, copy: true, modify: false, annotate: false });
  const [erro, setErro] = useState<string | null>(null);

  const executar = async (acao: () => Promise<DocumentInfo>) => {
    setErro(null);
    try {
      aoDocumento(await acao());
      aoFechar();
    } catch (e) {
      setErro(mensagemErro(e));
    }
  };
  const campo = (rotulo: string, valor: string, mudar: (v: string) => void) => (
    <label className="linha-opcao">
      <span className="rotulo">{rotulo}</span>
      <input type="password" autoComplete="new-password" value={valor} onChange={(e) => mudar(e.target.value)} />
    </label>
  );
  const aviso = erro && (
    <p className="erro" role="alert">
      {erro}
    </p>
  );

  if (doc.protected) {
    return (
      <Aviso titulo={t("proteger.removerTitulo")} aoFechar={aoFechar}>
        <form className="form-impressao" onSubmit={enviarCom(() => void executar(() => api.removerProtecao(doc.id, dono)))}>
          <p>{t("proteger.removerTexto")}</p>
          {campo(t("proteger.dono"), dono, setDono)}
          {aviso}
          <Acoes confirmar={t("proteger.remover")} desabilitado={!dono} aoCancelar={aoFechar} />
        </form>
      </Aviso>
    );
  }
  return (
    <Aviso titulo={t("proteger.titulo")} aoFechar={aoFechar}>
      <form
        className="form-impressao"
        onSubmit={enviarCom(
          () => void executar(() => api.proteger(doc.id, { openPassword: abrir, ownerPassword: dono, ...permissoes })),
        )}
      >
        {campo(t("proteger.abrir"), abrir, setAbrir)}
        {campo(t("proteger.dono"), dono, setDono)}
        {(["print", "copy", "modify", "annotate"] as const).map((p) => (
          <label className="linha-opcao" key={p}>
            <input
              type="checkbox"
              checked={permissoes[p]}
              onChange={(e) => setPermissoes({ ...permissoes, [p]: e.target.checked })}
            />
            {t(`proteger.${p}`)}
          </label>
        ))}
        <p className="dica">{t("proteger.dica")}</p>
        {aviso}
        <div className="acoes">
          <button type="button" onClick={() => void executar(() => api.proteger(doc.id, null))}>
            {t("proteger.semProtecao")}
          </button>
          <button type="button" onClick={aoFechar}>
            {t("senha.cancelar")}
          </button>
          <button type="submit" className="primario" disabled={!dono}>
            {t("proteger.aplicar")}
          </button>
        </div>
      </form>
    </Aviso>
  );
}
