#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Instala o veraPDF (validador de PDF/A, GPL-3.0/MPL-2.0) em .verapdf/,
# usado só nos testes: cargo test -p pdf-core --test verapdf -- --ignored
# com VERAPDF=.verapdf/verapdf. Requer Java 11 ou mais novo.
set -eu
raiz=$(cd "$(dirname "$0")/.." && pwd)
destino="$raiz/.verapdf"
temp=$(mktemp -d)
trap 'rm -rf "$temp"' EXIT
echo "Baixando o veraPDF..."
curl -sSfL -o "$temp/v.zip" https://software.verapdf.org/releases/verapdf-installer.zip
(cd "$temp" && unzip -q v.zip)
cat > "$temp/auto.xml" <<XML
<?xml version="1.0" encoding="UTF-8" standalone="no"?>
<AutomatedInstallation langpack="eng">
  <com.izforge.izpack.panels.htmlhello.HTMLHelloPanel id="welcome"/>
  <com.izforge.izpack.panels.target.TargetPanel id="install_dir">
    <installpath>$destino</installpath>
  </com.izforge.izpack.panels.target.TargetPanel>
  <com.izforge.izpack.panels.packs.PacksPanel id="sdk_pack_select">
    <pack index="0" name="veraPDF GUI" selected="true"/>
    <pack index="1" name="veraPDF Batch files" selected="true"/>
    <pack index="2" name="veraPDF Validation model" selected="false"/>
    <pack index="3" name="veraPDF Documentation" selected="false"/>
    <pack index="4" name="veraPDF Sample Plugins" selected="false"/>
  </com.izforge.izpack.panels.packs.PacksPanel>
  <com.izforge.izpack.panels.install.InstallPanel id="install"/>
  <com.izforge.izpack.panels.finish.FinishPanel id="finish"/>
</AutomatedInstallation>
XML
java -jar "$temp"/verapdf-greenfield-*/verapdf-izpack-installer-*.jar "$temp/auto.xml"
echo "veraPDF instalado em $destino"
