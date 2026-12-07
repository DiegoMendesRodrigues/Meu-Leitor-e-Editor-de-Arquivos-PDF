# SPDX-License-Identifier: GPL-3.0-or-later
# Baixa a biblioteca PDFium (binários de github.com/bblanchon/pdfium-binaries)
# para apps/desktop/src-tauri/pdfium/. A versão precisa casar com a feature
# "pdfium_latest" do pdfium-render (ver Cargo.toml da raiz).
param(
    [string]$Versao = "8179",
    [string]$Plataforma = "win-x64"
)
$ErrorActionPreference = "Stop"

$raiz = Split-Path -Parent $PSScriptRoot
$destino = Join-Path $raiz "apps\desktop\src-tauri\pdfium"
$url = "https://github.com/bblanchon/pdfium-binaries/releases/download/chromium%2F$Versao/pdfium-$Plataforma.tgz"
$temp = Join-Path ([IO.Path]::GetTempPath()) "pdfium-$Versao-$Plataforma"

Write-Host "Baixando PDFium chromium/$Versao ($Plataforma)..."
Remove-Item $temp -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $temp | Out-Null
$arquivo = Join-Path $temp "pdfium.tgz"
Invoke-WebRequest -Uri $url -OutFile $arquivo
tar -xzf $arquivo -C $temp

New-Item -ItemType Directory -Force $destino | Out-Null
Copy-Item (Join-Path $temp "bin\pdfium.dll") $destino -Force
Copy-Item (Join-Path $temp "LICENSE") (Join-Path $destino "LICENSE-pdfium.txt") -Force
Remove-Item $temp -Recurse -Force
Write-Host "PDFium instalado em $destino"
