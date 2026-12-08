// SPDX-License-Identifier: GPL-3.0-or-later
// Mesmo desenho do ícone do aplicativo (gerado de icone.png por `tauri icon`).
import icone from "../../src-tauri/icons/128x128@2x.png";

export default function Logo({ tamanho = 32 }: { tamanho?: number }) {
  return <img src={icone} width={tamanho} height={tamanho} alt="" />;
}
