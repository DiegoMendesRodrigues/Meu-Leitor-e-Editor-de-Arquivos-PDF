# SPDX-License-Identifier: GPL-3.0-or-later
# Baixa o modelo de layout do projeto Docling (Apache-2.0) e o ONNX Runtime
# (MIT) para apps/desktop/src-tauri/modelos/. Usados na exportação para Word.
$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"

$revisao = "40bde044036bb181c130ddf6c51792187268748f"
$ort = "1.32.0"
$destino = Join-Path (Split-Path -Parent $PSScriptRoot) "apps\desktop\src-tauri\modelos"
$temp = Join-Path ([IO.Path]::GetTempPath()) "modelos-leitor-pdf"
Remove-Item $temp -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $temp, $destino | Out-Null

Write-Host "Baixando o modelo de layout (171 MB)..."
$base = "https://huggingface.co/docling-project/docling-layout-heron-onnx/resolve/$revisao"
Invoke-WebRequest "$base/model.onnx" -OutFile (Join-Path $temp "layout.onnx")
Invoke-WebRequest "$base/config.json" -OutFile (Join-Path $temp "layout.json")

Write-Host "Baixando o ONNX Runtime $ort..."
$zip = Join-Path $temp "ort.zip"
Invoke-WebRequest "https://github.com/microsoft/onnxruntime/releases/download/v$ort/onnxruntime-win-x64-$ort.zip" -OutFile $zip
Expand-Archive $zip -DestinationPath (Join-Path $temp "ort")
$raiz = Join-Path $temp "ort\onnxruntime-win-x64-$ort"

Move-Item (Join-Path $temp "layout.onnx"), (Join-Path $temp "layout.json") $destino -Force
Copy-Item (Join-Path $raiz "lib\onnxruntime.dll") $destino -Force
Copy-Item (Join-Path $raiz "LICENSE") (Join-Path $destino "LICENSE-onnxruntime.txt") -Force
Remove-Item $temp -Recurse -Force
Write-Host "Modelos instalados em $destino"
