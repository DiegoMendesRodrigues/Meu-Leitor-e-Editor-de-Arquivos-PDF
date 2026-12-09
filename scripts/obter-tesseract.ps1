# SPDX-License-Identifier: GPL-3.0-or-later
# Baixa o Tesseract OCR (Apache-2.0, compilação da UB Mannheim) e os dados de
# português e inglês para apps/desktop/src-tauri/tesseract/, incluídos no
# instalador do Windows. No Linux, o Tesseract vem como dependência do pacote.
# Requer o 7-Zip para extrair o instalador.
$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"

$versao = "5.4.0.20240606"
$dados = "4.1.0"   # tag de github.com/tesseract-ocr/tessdata
$destino = Join-Path (Split-Path -Parent $PSScriptRoot) "apps\desktop\src-tauri\tesseract"
$temp = Join-Path ([IO.Path]::GetTempPath()) "tesseract-leitor-pdf"
Remove-Item $temp, $destino -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $temp, (Join-Path $destino "tessdata") | Out-Null

$7z = (Get-Command 7z -ErrorAction SilentlyContinue).Source
if (-not $7z) { $7z = Join-Path $env:ProgramFiles "7-Zip\7z.exe" }
if (-not (Test-Path $7z)) { throw "7-Zip não encontrado (instale com: winget install 7zip.7zip)" }

Write-Host "Baixando o Tesseract $versao..."
$instalador = Join-Path $temp "tesseract.exe"
Invoke-WebRequest "https://github.com/UB-Mannheim/tesseract/releases/download/v$versao/tesseract-ocr-w64-setup-$versao.exe" -OutFile $instalador
& $7z x $instalador "-o$temp\x" -y | Out-Null
if ($LASTEXITCODE -ne 0) { throw "falha ao extrair o instalador do Tesseract" }

# Só o programa e as bibliotecas; os dados vêm do repositório oficial.
Copy-Item (Join-Path $temp "x\tesseract.exe"), (Join-Path $temp "x\*.dll") $destino

Write-Host "Baixando os dados de português e inglês..."
foreach ($idioma in "por", "eng", "osd") {
    Invoke-WebRequest "https://github.com/tesseract-ocr/tessdata/raw/$dados/$idioma.traineddata" -OutFile (Join-Path $destino "tessdata\$idioma.traineddata")
}
Invoke-WebRequest "https://raw.githubusercontent.com/tesseract-ocr/tesseract/5.4.0/LICENSE" -OutFile (Join-Path $destino "LICENSE.txt")

Remove-Item $temp -Recurse -Force
Write-Host "Tesseract instalado em $destino"
