#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Baixa o modelo de layout do projeto Docling (Apache-2.0) e o ONNX Runtime
# (MIT) para apps/desktop/src-tauri/modelos/. Usados na exportação para Word.
set -eu

revisao="40bde044036bb181c130ddf6c51792187268748f"
ort="1.32.0"
destino="$(cd "$(dirname "$0")/.." && pwd)/apps/desktop/src-tauri/modelos"
temp="$(mktemp -d)"
trap 'rm -rf "$temp"' EXIT
mkdir -p "$destino"

base="https://huggingface.co/docling-project/docling-layout-heron-onnx/resolve/$revisao"
curl -fsSL "$base/model.onnx" -o "$temp/layout.onnx"
curl -fsSL "$base/config.json" -o "$temp/layout.json"
curl -fsSL "https://github.com/microsoft/onnxruntime/releases/download/v$ort/onnxruntime-linux-x64-$ort.tgz" -o "$temp/ort.tgz"
tar -xzf "$temp/ort.tgz" -C "$temp"

mv "$temp/layout.onnx" "$temp/layout.json" "$destino/"
cp "$temp/onnxruntime-linux-x64-$ort/lib/libonnxruntime.so.$ort" "$destino/libonnxruntime.so"
cp "$temp/onnxruntime-linux-x64-$ort/LICENSE" "$destino/LICENSE-onnxruntime.txt"
echo "Modelos instalados em $destino"
