# SPDX-License-Identifier: GPL-3.0-or-later
"""Gera THIRD_PARTY_LICENSES na raiz do repositório.

Uso (na raiz): python scripts/gerar-licencas.py
Lê as dependências Rust com `cargo metadata` e as de JavaScript do
node_modules de apps/desktop (rode `pnpm install` antes). Rode de novo
sempre que uma dependência ou um componente incluído mudar.
"""

import json
import subprocess
from pathlib import Path

RAIZ = Path(__file__).resolve().parent.parent

CABECALHO = """\
Meu Leitor e Editor de Arquivos PDF — componentes de terceiros
==============================================================

O aplicativo é software livre, sob a GPL-3.0-or-later (arquivo LICENSE).
Ele inclui ou usa os componentes abaixo, cada um sob a sua própria licença.
O texto completo de cada licença acompanha o componente na pasta em que ele
é instalado (pdfium/, tesseract/, ghostscript/, qpdf/, voz/, modelos/, fontes/) e
também está em https://spdx.org/licenses/ pelo identificador indicado.

Arquivo gerado por scripts/gerar-licencas.py.


1. Programas e dados incluídos no instalador
--------------------------------------------

PDFium (chromium/8179), compilação de bblanchon/pdfium-binaries
  Licença: BSD-3-Clause (com partes Apache-2.0)
  https://pdfium.googlesource.com/pdfium/  |  https://github.com/bblanchon/pdfium-binaries

Tesseract OCR 5.4.0 (somente Windows), compilação da UB Mannheim
  Licença: Apache-2.0
  https://github.com/tesseract-ocr/tesseract  |  https://github.com/UB-Mannheim/tesseract
  Dados de idioma por, eng e osd (tessdata 4.1.0): Apache-2.0
  https://github.com/tesseract-ocr/tessdata
  As bibliotecas que acompanham essa compilação (Leptonica, libarchive,
  libcurl, ICU, libpng, libjpeg-turbo, libtiff, libwebp, OpenJPEG, giflib,
  zlib, zstd, lz4, xz, bzip2, entre outras) têm licenças permissivas
  (BSD, MIT, ICU, zlib, libpng e semelhantes).

Ghostscript 10.08.0 (somente Windows), da Artifex Software
  Licença: AGPL-3.0-or-later
  Usado apenas como programa separado, chamado por linha de comando.
  Código-fonte desta versão:
  https://github.com/ArtifexSoftware/ghostpdl/tree/ghostpdl-10.08.0

qpdf 12.4.3 (somente Windows), usado para reparar PDFs danificados
  Licença: Apache-2.0
  https://github.com/qpdf/qpdf
  Inclui as bibliotecas de execução do Microsoft Visual C++ (redistribuíveis).

Piper (síntese de voz)
  Licença: MIT
  https://github.com/rhasspy/piper
  Inclui o eSpeak NG (GPL-3.0-or-later): https://github.com/espeak-ng/espeak-ng
  Inclui o ONNX Runtime (MIT): https://github.com/microsoft/onnxruntime

Voz pt_BR-faber-medium
  Licença e origem no arquivo voz/MODEL_CARD
  https://huggingface.co/rhasspy/piper-voices

Modelo de layout docling-layout-heron-onnx, projeto Docling
  Licença: Apache-2.0
  https://huggingface.co/docling-project/docling-layout-heron-onnx

ONNX Runtime (Microsoft), usado pela exportação para Word
  Licença: MIT
  https://github.com/microsoft/onnxruntime

Fontes (Carlito, Caladea, Roboto, Open Sans, Lato, Montserrat, Noto Sans,
Inter, Poppins, Raleway, Nunito e outras listadas em scripts/fontes.txt)
  Licença: SIL Open Font License 1.1 (OFL-1.1) ou Apache-2.0, conforme o
  arquivo LICENCA-*.txt de cada família
  https://github.com/google/fonts


2. Programas usados quando instalados no computador (não incluídos)
-------------------------------------------------------------------

LibreOffice (MPL-2.0), Microsoft Office, Microsoft Edge, Google Chrome,
Chromium, e no Linux o Tesseract, o Ghostscript e o qpdf dos pacotes do sistema.


"""


def rust() -> list[str]:
    saida = subprocess.run(
        ["cargo", "metadata", "--format-version", "1", "--locked"],
        cwd=RAIZ,
        capture_output=True,
        check=True,
    ).stdout
    meta = json.loads(saida)
    proprios = set(meta["workspace_members"])
    linhas = set()
    for p in meta["packages"]:
        if p["id"] in proprios:
            continue
        licenca = (p.get("license") or "ver o repositório").replace("/", " OR ")
        origem = p.get("repository") or f"https://crates.io/crates/{p['name']}"
        linhas.add(f"{p['name']} {p['version']}\n  {licenca}\n  {origem}")
    return sorted(linhas, key=str.lower)


def javascript() -> list[str]:
    pacote = json.loads((RAIZ / "apps/desktop/package.json").read_text(encoding="utf-8"))
    linhas = []
    for nome in sorted(pacote.get("dependencies", {})):
        info = RAIZ / "apps/desktop/node_modules" / nome / "package.json"
        dados = json.loads(info.read_text(encoding="utf-8")) if info.is_file() else {}
        licenca = dados.get("license", "ver o repositório")
        repo = dados.get("repository", "")
        if isinstance(repo, dict):
            repo = repo.get("url", "")
        repo = repo.removeprefix("git+").removesuffix(".git") or f"https://www.npmjs.com/package/{nome}"
        linhas.append(f"{nome} {dados.get('version', '')}\n  {licenca}\n  {repo}")
    return linhas


def main() -> None:
    texto = CABECALHO
    texto += "3. Bibliotecas JavaScript da interface\n--------------------------------------\n\n"
    texto += "\n\n".join(javascript())
    texto += "\n\n\n4. Bibliotecas Rust (crates)\n----------------------------\n\n"
    texto += "\n\n".join(rust())
    texto += "\n"
    (RAIZ / "THIRD_PARTY_LICENSES").write_text(texto, encoding="utf-8", newline="\n")


if __name__ == "__main__":
    main()
