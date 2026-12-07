#!/usr/bin/env sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Baixa a biblioteca PDFium (binários de github.com/bblanchon/pdfium-binaries)
# para apps/desktop/src-tauri/pdfium/. A versão precisa casar com a feature
# "pdfium_latest" do pdfium-render (ver Cargo.toml da raiz).
set -eu

VERSAO="${1:-8179}"
PLATAFORMA="${2:-linux-x64}"
RAIZ="$(cd "$(dirname "$0")/.." && pwd)"
DESTINO="$RAIZ/apps/desktop/src-tauri/pdfium"
URL="https://github.com/bblanchon/pdfium-binaries/releases/download/chromium%2F$VERSAO/pdfium-$PLATAFORMA.tgz"
TEMP="$(mktemp -d)"
trap 'rm -rf "$TEMP"' EXIT

echo "Baixando PDFium chromium/$VERSAO ($PLATAFORMA)..."
curl -fsSL "$URL" -o "$TEMP/pdfium.tgz"
tar -xzf "$TEMP/pdfium.tgz" -C "$TEMP"
mkdir -p "$DESTINO"
cp "$TEMP/lib/libpdfium.so" "$DESTINO/"
cp "$TEMP/LICENSE" "$DESTINO/LICENSE-pdfium.txt"
echo "PDFium instalado em $DESTINO"
