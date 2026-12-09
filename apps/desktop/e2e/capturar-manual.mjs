// SPDX-License-Identifier: GPL-3.0-or-later
// Captura as telas do Manual do usuário (public/manual/img/) usando o
// aplicativo compilado pelo tauri-driver, como nos testes de ponta a ponta.
// Uso, em apps/desktop: pnpm manual:capturas (com APP e NATIVE_DRIVER, se preciso).
// O histórico de recentes fica só na memória (MEU_LEITOR_PDF_TESTE).
import { spawn } from "node:child_process";
import { existsSync, mkdirSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { Builder, By, Key, until } from "selenium-webdriver";

const aqui = path.dirname(fileURLToPath(import.meta.url));
const raiz = path.resolve(aqui, "../../..");
const exe = process.platform === "win32" ? "meu-leitor-pdf.exe" : "meu-leitor-pdf";
const aplicativo = process.env.APP ?? path.join(raiz, "target/release", exe);
const exemplo = path.join(aqui, "manual/exemplo.pdf");
const destino = path.join(aqui, "../public/manual/img");
const driverExe = process.platform === "win32" ? "tauri-driver.exe" : "tauri-driver";
const tauriDriver = [path.join(homedir(), ".cargo/bin", driverExe)].find(existsSync) ?? driverExe;

process.env.MEU_LEITOR_PDF_TESTE = "1";
process.env.MEU_LEITOR_PDF_ARQUIVO = exemplo;
mkdirSync(destino, { recursive: true });

const opcoes = process.env.NATIVE_DRIVER ? ["--native-driver", process.env.NATIVE_DRIVER] : [];
const driver = spawn(tauriDriver, opcoes, { stdio: ["ignore", "inherit", "inherit"] });
await new Promise((r) => setTimeout(r, 1500));
const nav = await new Builder()
  .usingServer("http://127.0.0.1:4444/")
  .withCapabilities({ browserName: "wry", "tauri:options": { application: aplicativo, args: [exemplo] } })
  .build();

const pausa = (ms) => new Promise((r) => setTimeout(r, ms));
const esperar = (css, ms = 20000) => nav.wait(until.elementLocated(By.css(css)), ms);
const clicar = async (css) => (await esperar(css)).click();
const botao = (titulo) => `.faixa-painel button[title="${titulo}"]`;
const aba = (id) => clicar(`#faixa-aba-${id}`);

async function capturar(nome) {
  await pausa(700);
  writeFileSync(path.join(destino, `${nome}.png`), await nav.takeScreenshot(), "base64");
  console.log(`  ${nome}.png`);
}

/** Abre um diálogo pela faixa de opções, captura e fecha com Esc. */
async function dialogo(nome, idAba, titulo) {
  await aba(idAba);
  await clicar(botao(titulo));
  await esperar('[role="dialog"]');
  await capturar(nome);
  await nav.actions().sendKeys(Key.ESCAPE).perform();
  await nav.wait(async () => (await nav.findElements(By.css('[role="dialog"]'))).length === 0, 5000).catch(() => undefined);
}

try {
  await nav.manage().window().setRect({ width: 1280, height: 800 });
  // Documento aberto, com as páginas desenhadas.
  await nav.wait(async () => (await nav.findElements(By.css("img[src*='pdfpage']"))).length > 0, 30000);
  await aba("inicio");
  await pausa(1500);
  await capturar("visualizador");

  for (const id of ["comentar", "editar", "paginas", "converter", "proteger", "ferramentas"]) {
    await aba(id);
    await capturar(`aba-${id}`);
  }

  await dialogo("propriedades", "inicio", "Propriedades do documento");
  await aba("inicio");
  await clicar(botao("Pesquisar (Ctrl+F)"));
  const busca = await esperar(".pesquisa input");
  await busca.sendKeys("projeto", Key.ENTER);
  await capturar("pesquisar");
  await clicar(botao("Pesquisar (Ctrl+F)"));
  await dialogo("imprimir", "inicio", "Imprimir (Ctrl+P)");

  await dialogo("organizar", "paginas", "Organizar páginas");
  await dialogo("cortar", "paginas", "Cortar margens");
  await dialogo("cabecalho", "editar", "Cabeçalho, rodapé e numeração");
  await dialogo("marca", "editar", "Marca-d'água");
  await dialogo("exportar", "converter", "Exportar");
  await dialogo("pdfa", "converter", "Salvar como PDF/A");
  await dialogo("ocr", "converter", "Digitalização e OCR");
  await dialogo("compactar", "converter", "Compactar");
  await dialogo("criar", "converter", "Criar PDF");
  await dialogo("proteger", "proteger", "Proteger com senha");
  await dialogo("higienizar", "proteger", "Remover informações ocultas");
  await dialogo("assinatura", "proteger", "Assinar (assinatura simples)");
  await dialogo("certificado", "proteger", "Assinar com certificado digital");
  await dialogo("validar", "proteger", "Validar assinaturas digitais");
  await dialogo("comparar", "proteger", "Comparar arquivos");
  await dialogo("acessibilidade", "ferramentas", "Acessibilidade");
  await dialogo("padroes", "ferramentas", "Verificar padrões");

  // Painéis que não são diálogos.
  await aba("ferramentas");
  await clicar(botao("Assistente de IA"));
  await capturar("ia");
  await aba("comentar");
  await clicar(botao("Comentários"));
  await capturar("comentarios");
  await aba("proteger");
  await clicar(botao("Apagar ou tarjar informações"));
  await capturar("tarja");
  await clicar(botao("Apagar ou tarjar informações"));
  await aba("editar");
  await clicar(botao("Editar texto e imagens"));
  await capturar("editar-texto");
  await clicar(botao("Editar texto e imagens"));

  // Modo de leitura.
  await clicar('button[aria-label="Modo de leitura"]');
  await capturar("leitura");
  await clicar('button[aria-label="Sair do modo de leitura (Esc)"]');

  // Tela inicial, com o documento na lista de recentes.
  await aba("inicio");
  await clicar(".abas .aba-inicio");
  await esperar(".inicio-recentes");
  await capturar("inicio");
} finally {
  await nav.quit();
  driver.kill();
}
