// SPDX-License-Identifier: GPL-3.0-or-later
import { useEffect, useState } from "react";
import { api, ehErroPdf, type DocumentInfo } from "../api";
import { t } from "../i18n";
import Aviso from "./Aviso";

const WINDOWS = navigator.userAgent.includes("Windows");

interface Props {
  doc: DocumentInfo;
  atual: number;
  aoFechar: () => void;
}

export default function DialogoImpressao({ doc, atual, aoFechar }: Props) {
  const total = doc.pages.length;
  const [quais, setQuais] = useState<"todas" | "atual" | "intervalo">("todas");
  const [intervalo, setIntervalo] = useState("");
  const [porFolha, setPorFolha] = useState(1);
  const [anotacoes, setAnotacoes] = useState(true);
  const [impressoras, setImpressoras] = useState<string[]>([]);
  const [impressora, setImpressora] = useState("");
  const [copias, setCopias] = useState(1);
  const [frenteVerso, setFrenteVerso] = useState(false);
  const [enviando, setEnviando] = useState(false);
  const [erro, setErro] = useState<string | null>(null);

  useEffect(() => {
    if (!WINDOWS) void api.listarImpressoras().then(setImpressoras);
  }, []);

  const enviar = async (e: React.FormEvent) => {
    e.preventDefault();
    setErro(null);
    setEnviando(true);
    try {
      const enviado = await api.imprimir(doc.id, doc.fileName, {
        paginas: quais === "todas" ? "" : quais === "atual" ? String(atual + 1) : intervalo,
        porFolha,
        anotacoes,
        impressora: impressora || null,
        copias,
        frenteVerso,
      });
      if (enviado) aoFechar();
    } catch (falha) {
      const codigo = ehErroPdf(falha) ? falha.code : "";
      if (codigo === "intervalo") setErro(t("imprimir.erroIntervalo", { total }));
      else if (codigo === "impressao_proibida") setErro(t("imprimir.erroProibida"));
      else setErro(`${t("imprimir.erro")} ${ehErroPdf(falha) ? falha.detail : String(falha)}`);
    } finally {
      setEnviando(false);
    }
  };

  const opcao = (valor: typeof quais, rotulo: string) => (
    <label className="linha-opcao">
      <input type="radio" name="paginas" checked={quais === valor} onChange={() => setQuais(valor)} />
      {rotulo}
    </label>
  );

  return (
    <Aviso titulo={t("imprimir.titulo")} aoFechar={aoFechar}>
      <form onSubmit={enviar} className="form-impressao">
        <fieldset>
          <legend>{t("imprimir.paginas")}</legend>
          {opcao("todas", t("imprimir.todas", { total }))}
          {opcao("atual", t("imprimir.atual", { n: atual + 1 }))}
          <div className="linha-opcao">
            {opcao("intervalo", t("imprimir.intervalo"))}
            <input
              type="text"
              value={intervalo}
              placeholder={t("imprimir.exemplo")}
              aria-label={t("imprimir.intervalo")}
              onFocus={() => setQuais("intervalo")}
              onChange={(e) => setIntervalo(e.target.value)}
            />
          </div>
        </fieldset>

        <label className="linha-opcao">
          {t("imprimir.porFolha")}
          <select value={porFolha} onChange={(e) => setPorFolha(Number(e.target.value))}>
            {[1, 2, 4, 6, 9].map((n) => (
              <option key={n} value={n}>
                {n}
              </option>
            ))}
          </select>
        </label>
        <label className="linha-opcao">
          <input type="checkbox" checked={anotacoes} onChange={(e) => setAnotacoes(e.target.checked)} />
          {t("imprimir.anotacoes")}
        </label>

        {WINDOWS ? (
          <p className="dica">{t("imprimir.avisoWindows")}</p>
        ) : (
          <>
            <label className="linha-opcao">
              {t("imprimir.impressora")}
              <select value={impressora} onChange={(e) => setImpressora(e.target.value)}>
                <option value="">{t("imprimir.padrao")}</option>
                {impressoras.map((nome) => (
                  <option key={nome} value={nome}>
                    {nome}
                  </option>
                ))}
              </select>
            </label>
            <label className="linha-opcao">
              {t("imprimir.copias")}
              <input
                type="number"
                min={1}
                max={999}
                value={copias}
                onChange={(e) => setCopias(Math.max(1, Math.min(999, Math.trunc(Number(e.target.value)) || 1)))}
              />
            </label>
            <label className="linha-opcao">
              <input type="checkbox" checked={frenteVerso} onChange={(e) => setFrenteVerso(e.target.checked)} />
              {t("imprimir.frenteVerso")}
            </label>
          </>
        )}

        {erro && (
          <p className="erro" role="alert">
            {erro}
          </p>
        )}
        <div className="acoes">
          <button type="button" onClick={aoFechar}>
            {t("imprimir.cancelar")}
          </button>
          <button type="submit" className="primario" disabled={enviando || (quais === "intervalo" && !intervalo.trim())}>
            {enviando ? t("imprimir.enviando") : t("imprimir.confirmar")}
          </button>
        </div>
      </form>
    </Aviso>
  );
}
