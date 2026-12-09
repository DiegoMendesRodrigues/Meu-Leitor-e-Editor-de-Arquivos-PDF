# SPDX-License-Identifier: GPL-3.0-or-later
# Baixa o qpdf (Apache-2.0) para apps/desktop/src-tauri/qpdf/, incluído no
# instalador do Windows. O aplicativo o usa para reparar PDFs danificados que
# o PDFium não consegue abrir. No Linux, vem como dependência do pacote.
$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"

$versao = "12.4.3"
$destino = Join-Path (Split-Path -Parent $PSScriptRoot) "apps\desktop\src-tauri\qpdf"
$temp = Join-Path ([IO.Path]::GetTempPath()) "qpdf-leitor-pdf"
Remove-Item $temp, $destino -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $temp, $destino | Out-Null

Write-Host "Baixando o qpdf $versao..."
$zip = Join-Path $temp "qpdf.zip"
Invoke-WebRequest "https://github.com/qpdf/qpdf/releases/download/v$versao/qpdf-$versao-msvc64.zip" -OutFile $zip
Expand-Archive $zip -DestinationPath $temp
$pasta = Join-Path $temp "qpdf-$versao-msvc64"
Copy-Item (Join-Path $pasta "bin\qpdf.exe"), (Join-Path $pasta "bin\*.dll") $destino
Copy-Item (Join-Path $pasta "LICENSE.txt") (Join-Path $destino "LICENSE.txt") -ErrorAction SilentlyContinue
if (-not (Test-Path (Join-Path $destino "LICENSE.txt"))) {
    Invoke-WebRequest "https://raw.githubusercontent.com/qpdf/qpdf/v$versao/LICENSE.txt" -OutFile (Join-Path $destino "LICENSE.txt")
}

Remove-Item $temp -Recurse -Force
Write-Host "qpdf instalado em $destino"
