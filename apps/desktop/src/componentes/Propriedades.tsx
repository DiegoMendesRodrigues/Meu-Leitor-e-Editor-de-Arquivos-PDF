// SPDX-License-Identifier: GPL-3.0-or-later
import type { DocumentInfo } from "../api";
import { dataPdf, formatarData, formatarTamanho, t, type Chave } from "../i18n";
import Aviso from "./Aviso";

export default function Propriedades({ doc, aoFechar }: { doc: DocumentInfo; aoFechar: () => void }) {
  const data = (s: string | null) => {
    const d = dataPdf(s);
    return d ? formatarData(d) : s;
  };
  const linhas: [Chave, string | null][] = [
    ["prop.arquivo", doc.fileName],
    ["prop.local", doc.path],
    ["prop.tamanho", formatarTamanho(doc.fileSize)],
    ["prop.paginas", String(doc.pages.length)],
    ["prop.tituloDoc", doc.title],
    ["prop.autor", doc.author],
    ["prop.assunto", doc.subject],
    ["prop.criador", doc.creator],
    ["prop.produtor", doc.producer],
    ["prop.criado", data(doc.creationDate)],
    ["prop.modificado", data(doc.modificationDate)],
    ["prop.pdfa", doc.pdfa ? t("prop.pdfaDeclarado", { norma: doc.pdfa }) : t("prop.naoPdfa")],
  ];
  return (
    <Aviso
      titulo={t("prop.titulo")}
      aoFechar={aoFechar}
      largo
      rodape={
        <button className="primario" onClick={aoFechar}>
          {t("prop.fechar")}
        </button>
      }
    >
      <dl className="propriedades">
        {linhas
          .filter(([, v]) => v)
          .map(([k, v]) => (
            <div key={k}>
              <dt>{t(k)}</dt>
              <dd>{v}</dd>
            </div>
          ))}
      </dl>
    </Aviso>
  );
}
