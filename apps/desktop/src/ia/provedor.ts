// SPDX-License-Identifier: GPL-3.0-or-later
// Serviço de IA escolhido pelo usuário: Claude (Anthropic), ChatGPT (OpenAI),
// DeepSeek ou um modelo local (Ollama ou servidor compatível). Os remotos usam a
// chave do próprio usuário, guardada no cofre do sistema; o local não sai da máquina.
import { invoke } from "@tauri-apps/api/core";

export type Provedor = "claude" | "chatgpt" | "deepseek" | "local";

export const PROVEDORES: Record<Provedor, { nome: string; empresa: string; chaves: string }> = {
  claude: { nome: "Claude", empresa: "Anthropic", chaves: "https://console.anthropic.com/settings/keys" },
  chatgpt: { nome: "ChatGPT", empresa: "OpenAI", chaves: "https://platform.openai.com/api-keys" },
  deepseek: { nome: "DeepSeek", empresa: "DeepSeek", chaves: "https://platform.deepseek.com/api_keys" },
  local: { nome: "Local", empresa: "", chaves: "https://ollama.com/download" },
};

const CHAVE = "ia-provedor";
const CHAVE_LOCAL = "ia-local";

export function provedorAtual(): Provedor {
  const salvo = localStorage.getItem(CHAVE);
  return salvo && salvo in PROVEDORES ? (salvo as Provedor) : "claude";
}

export function escolherProvedor(p: Provedor) {
  localStorage.setItem(CHAVE, p);
  window.dispatchEvent(new Event(CHAVE));
}

/** Avisa quando o provedor muda (em qualquer painel). */
export function aoMudarProvedor(f: () => void): () => void {
  window.addEventListener(CHAVE, f);
  return () => window.removeEventListener(CHAVE, f);
}

export interface ConfigLocal {
  endereco: string;
  modelo: string;
}

export const CONFIG_LOCAL_PADRAO: ConfigLocal = {
  endereco: "http://127.0.0.1:11434/v1/chat/completions",
  modelo: "llama3.1",
};

export function configLocal(): ConfigLocal {
  try {
    const c = JSON.parse(localStorage.getItem(CHAVE_LOCAL) ?? "null") as ConfigLocal | null;
    if (c && typeof c.endereco === "string" && typeof c.modelo === "string") return c;
  } catch {
    // Valor antigo ou inválido: fica o padrão.
  }
  return CONFIG_LOCAL_PADRAO;
}

/** Guarda e envia ao processo principal, que só aceita endereços desta máquina. */
export async function salvarConfigLocal(c: ConfigLocal): Promise<void> {
  await invoke("ia_configurar_local", { config: c });
  localStorage.setItem(CHAVE_LOCAL, JSON.stringify(c));
}

/** Ao abrir o aplicativo: reaplica a configuração guardada. */
export function aplicarConfigLocal() {
  void invoke("ia_configurar_local", { config: configLocal() }).catch(() => {});
}
