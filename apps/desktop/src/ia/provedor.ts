// SPDX-License-Identifier: GPL-3.0-or-later
// Serviço de IA escolhido pelo usuário: Claude (Anthropic), ChatGPT (OpenAI) ou DeepSeek.
// Cada um usa a chave do próprio usuário, guardada no cofre do sistema.

export type Provedor = "claude" | "chatgpt" | "deepseek";

export const PROVEDORES: Record<Provedor, { nome: string; empresa: string; chaves: string }> = {
  claude: { nome: "Claude", empresa: "Anthropic", chaves: "https://console.anthropic.com/settings/keys" },
  chatgpt: { nome: "ChatGPT", empresa: "OpenAI", chaves: "https://platform.openai.com/api-keys" },
  deepseek: { nome: "DeepSeek", empresa: "DeepSeek", chaves: "https://platform.deepseek.com/api_keys" },
};

const CHAVE = "ia-provedor";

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
