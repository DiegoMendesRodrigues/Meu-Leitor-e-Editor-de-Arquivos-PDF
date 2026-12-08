#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Baixa o Piper (MIT) e a voz pt_BR-faber-medium para
# apps/desktop/src-tauri/voz/. Usados em "Ler em voz alta".
set -eu

versao="2023.11.14-2"
destino="$(cd "$(dirname "$0")/.." && pwd)/apps/desktop/src-tauri/voz"
temp="$(mktemp -d)"
trap 'rm -rf "$temp"' EXIT
mkdir -p "$destino"

curl -fsSL "https://github.com/rhasspy/piper/releases/download/$versao/piper_linux_x86_64.tar.gz" -o "$temp/piper.tgz"
tar -xzf "$temp/piper.tgz" -C "$temp"
base="https://huggingface.co/rhasspy/piper-voices/resolve/v1.0.0/pt/pt_BR/faber/medium"
for arquivo in pt_BR-faber-medium.onnx pt_BR-faber-medium.onnx.json MODEL_CARD; do
    curl -fsSL "$base/$arquivo" -o "$destino/$arquivo"
done

# -L: copia os arquivos no lugar dos links (libespeak-ng.so.1 etc.), que o
# empacotamento do Tauri não leva.
cp -RL "$temp/piper/." "$destino/"
echo "Voz instalada em $destino"
