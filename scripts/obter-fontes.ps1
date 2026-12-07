# SPDX-License-Identifier: GPL-3.0-or-later
# Baixa as 30 famílias de fontes que acompanham o aplicativo (cerca de 40 MB).
$ErrorActionPreference = 'Stop'
$destino = Join-Path $PSScriptRoot '..\apps\desktop\src-tauri\fontes'
$google = 'https://raw.githubusercontent.com/google/fonts/4662aa00aa3cbe69de11428b65ead922c2ab9683'
New-Item -ItemType Directory -Force $destino | Out-Null

foreach ($caminho in Get-Content (Join-Path $PSScriptRoot 'fontes.txt')) {
  $partes = $caminho -split '/'
  $nome = $partes[-1]
  if ($nome -like '*.txt') { $nome = "LICENCA-$($partes[1]).txt" }
  $url = "$google/" + $caminho.Replace('[', '%5B').Replace(']', '%5D')
  Invoke-WebRequest $url -OutFile (Join-Path $destino $nome)
}

$temp = Join-Path ([IO.Path]::GetTempPath()) "fontes-$(Get-Random)"
New-Item -ItemType Directory -Force $temp | Out-Null
try {
  Invoke-WebRequest 'https://github.com/liberationfonts/liberation-fonts/files/7261482/liberation-fonts-ttf-2.1.5.tar.gz' -OutFile "$temp\liberation.tar.gz"
  Invoke-WebRequest 'https://github.com/dejavu-fonts/dejavu-fonts/releases/download/version_2_37/dejavu-sans-ttf-2.37.zip' -OutFile "$temp\dejavu.zip"
  tar -xzf "$temp\liberation.tar.gz" -C $temp
  Expand-Archive "$temp\dejavu.zip" $temp
  Get-ChildItem $temp -Recurse -Filter '*.ttf' | Copy-Item -Destination $destino
  Copy-Item "$temp\liberation-fonts-ttf-2.1.5\LICENSE" "$destino\LICENCA-liberation.txt"
  Copy-Item "$temp\dejavu-sans-ttf-2.37\LICENSE" "$destino\LICENCA-dejavu.txt"
} finally {
  Remove-Item $temp -Recurse -Force
}
Write-Host "Fontes em $destino"
