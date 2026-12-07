#!/usr/bin/env sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Baixa as 30 famílias de fontes que acompanham o aplicativo (cerca de 40 MB).
set -eu
raiz=$(cd "$(dirname "$0")" && pwd)
destino="$raiz/../apps/desktop/src-tauri/fontes"
google='https://raw.githubusercontent.com/google/fonts/4662aa00aa3cbe69de11428b65ead922c2ab9683'
mkdir -p "$destino"

tr -d '\r' < "$raiz/fontes.txt" | while read -r caminho; do
  nome=${caminho##*/}
  case $nome in *.txt) familia=${caminho#*/}; nome="LICENCA-${familia%%/*}.txt" ;; esac
  url="$google/$(printf '%s' "$caminho" | sed 's/\[/%5B/g; s/\]/%5D/g')"
  curl -fsSL "$url" -o "$destino/$nome"
done

temp=$(mktemp -d)
trap 'rm -rf "$temp"' EXIT
curl -fsSL 'https://github.com/liberationfonts/liberation-fonts/files/7261482/liberation-fonts-ttf-2.1.5.tar.gz' -o "$temp/liberation.tar.gz"
curl -fsSL 'https://github.com/dejavu-fonts/dejavu-fonts/releases/download/version_2_37/dejavu-sans-ttf-2.37.zip' -o "$temp/dejavu.zip"
tar -xzf "$temp/liberation.tar.gz" -C "$temp"
unzip -q "$temp/dejavu.zip" -d "$temp"
find "$temp" -name '*.ttf' -exec cp {} "$destino/" \;
cp "$temp/liberation-fonts-ttf-2.1.5/LICENSE" "$destino/LICENCA-liberation.txt"
cp "$temp/dejavu-sans-ttf-2.37/LICENSE" "$destino/LICENCA-dejavu.txt"
echo "Fontes em $destino"
