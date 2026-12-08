# SPDX-License-Identifier: GPL-3.0-or-later
# Baixa o Ghostscript (AGPL-3.0, Artifex) para apps/desktop/src-tauri/ghostscript/,
# incluído no instalador do Windows. O aplicativo o chama como programa
# separado, por linha de comando. No Linux, vem como dependência do pacote.
# Código-fonte desta versão: https://github.com/ArtifexSoftware/ghostpdl/tree/ghostpdl-10.08.0
# Requer o 7-Zip para extrair o instalador.
$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"

$versao = "10080"   # 10.08.0
$destino = Join-Path (Split-Path -Parent $PSScriptRoot) "apps\desktop\src-tauri\ghostscript"
$temp = Join-Path ([IO.Path]::GetTempPath()) "ghostscript-leitor-pdf"
Remove-Item $temp, $destino -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $temp, $destino | Out-Null

$7z = (Get-Command 7z -ErrorAction SilentlyContinue).Source
if (-not $7z) { $7z = Join-Path $env:ProgramFiles "7-Zip\7z.exe" }
if (-not (Test-Path $7z)) { throw "7-Zip não encontrado (instale com: winget install 7zip.7zip)" }

Write-Host "Baixando o Ghostscript $versao..."
$instalador = Join-Path $temp "gs.exe"
Invoke-WebRequest "https://github.com/ArtifexSoftware/ghostpdl-downloads/releases/download/gs$versao/gs${versao}w64.exe" -OutFile $instalador
& $7z x $instalador "-o$temp\x" -y | Out-Null
if ($LASTEXITCODE -ne 0) { throw "falha ao extrair o instalador do Ghostscript" }

# O programa de linha de comando e a biblioteca (os recursos já vêm compilados nela).
Copy-Item (Join-Path $temp "x\bin\gswin64c.exe"), (Join-Path $temp "x\bin\gsdll64.dll") $destino
Invoke-WebRequest "https://raw.githubusercontent.com/ArtifexSoftware/ghostpdl/ghostpdl-10.08.0/LICENSE" -OutFile (Join-Path $destino "LICENSE.txt")

Remove-Item $temp -Recurse -Force
Write-Host "Ghostscript instalado em $destino"
