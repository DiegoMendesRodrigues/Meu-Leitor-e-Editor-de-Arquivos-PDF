// SPDX-License-Identifier: GPL-3.0-or-later
// Na versão da Microsoft Store as atualizações vêm da própria Store.
import { invoke } from "@tauri-apps/api/core";

export const pacoteDaLoja = (): Promise<boolean> =>
  invoke<boolean>("pacote_da_loja").then(
    (sim) => sim === true,
    () => false,
  );
