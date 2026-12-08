# SPDX-License-Identifier: GPL-3.0-or-later
# Baixa o Piper (MIT) e a voz pt_BR-faber-medium para
# apps/desktop/src-tauri/voz/. Usados em "Ler em voz alta".
$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"

$versao = "2023.11.14-2"
$destino = Join-Path (Split-Path -Parent $PSScriptRoot) "apps\desktop\src-tauri\voz"
$temp = Join-Path ([IO.Path]::GetTempPath()) "voz-leitor-pdf"
Remove-Item $temp -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $temp, $destino | Out-Null

Write-Host "Baixando o Piper $versao..."
$zip = Join-Path $temp "piper.zip"
Invoke-WebRequest "https://github.com/rhasspy/piper/releases/download/$versao/piper_windows_amd64.zip" -OutFile $zip
Expand-Archive $zip -DestinationPath $temp

Write-Host "Baixando a voz em português (cerca de 63 MB)..."
$base = "https://huggingface.co/rhasspy/piper-voices/resolve/v1.0.0/pt/pt_BR/faber/medium"
foreach ($arquivo in "pt_BR-faber-medium.onnx", "pt_BR-faber-medium.onnx.json", "MODEL_CARD") {
    Invoke-WebRequest "$base/$arquivo" -OutFile (Join-Path $destino $arquivo)
}

Copy-Item (Join-Path $temp "piper\*") $destino -Recurse -Force
Remove-Item $temp -Recurse -Force
Write-Host "Voz instalada em $destino"
