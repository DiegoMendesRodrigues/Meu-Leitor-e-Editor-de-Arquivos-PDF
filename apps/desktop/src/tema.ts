// SPDX-License-Identifier: GPL-3.0-or-later
// Tema claro ou escuro. Sem escolha do usuário, segue o sistema e acompanha
// quando ele muda.
import { getCurrentWindow } from "@tauri-apps/api/window";

export type Tema = "claro" | "escuro";

const PREFERENCIA = "tema";
const consulta = typeof matchMedia === "function" ? matchMedia("(prefers-color-scheme: dark)") : null;
const ouvintes = new Set<() => void>();

function escolhido(): Tema | null {
  const salvo = globalThis.localStorage?.getItem(PREFERENCIA);
  return salvo === "claro" || salvo === "escuro" ? salvo : null;
}

export function tema(): Tema {
  return escolhido() ?? (consulta?.matches ? "escuro" : "claro");
}

function aplicar() {
  const atual = tema();
  document.documentElement.dataset.tema = atual;
  // A barra de título nativa acompanha; sem escolha, volta a seguir o sistema.
  void getCurrentWindow()
    .setTheme(escolhido() === null ? null : atual === "escuro" ? "dark" : "light")
    .catch(() => {});
  ouvintes.forEach((f) => f());
}

export function mudarTema(novo: Tema) {
  localStorage.setItem(PREFERENCIA, novo);
  aplicar();
}

export function aoMudarTema(f: () => void): () => void {
  ouvintes.add(f);
  return () => ouvintes.delete(f);
}

/** Aplica o tema ao abrir e passa a acompanhar o sistema. */
export function iniciarTema() {
  aplicar();
  consulta?.addEventListener("change", () => {
    if (escolhido() === null) aplicar();
  });
}
