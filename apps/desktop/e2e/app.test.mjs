// SPDX-License-Identifier: GPL-3.0-or-later
// Testes de ponta a ponta: abrem o aplicativo compilado pelo tauri-driver
// (WebDriver) e usam a interface como uma pessoa usaria.
// Uso: pnpm tauri build (ou cargo build --release), depois pnpm test:e2e.
// Requer o tauri-driver (cargo install tauri-driver --locked) e, no Linux,
// o WebKitWebDriver (pacote webkit2gtk-driver); no Windows, o msedgedriver.
import { after, before, describe, it } from "node:test";
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { existsSync } from "node:fs";
import { homedir } from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { Builder, By, until } from "selenium-webdriver";

const aqui = path.dirname(fileURLToPath(import.meta.url));
const raiz = path.resolve(aqui, "../../..");
const exe = process.platform === "win32" ? "meu-leitor-pdf.exe" : "meu-leitor-pdf";
const aplicativo = process.env.APP ?? path.join(raiz, "target/release", exe);
const pdf = path.join(raiz, "crates/pdf-core/tests/dados/duas-paginas.pdf");
const driverExe = process.platform === "win32" ? "tauri-driver.exe" : "tauri-driver";
const tauriDriver = [path.join(homedir(), ".cargo/bin", driverExe)].find(existsSync) ?? driverExe;

// Histórico de recentes só na memória: os testes não mexem no do usuário.
process.env.MEU_LEITOR_PDF_TESTE = "1";

let driverProc;
let navegador;

/** Abre o aplicativo; com `arquivo`, já abre esse documento. */
async function abrir(arquivo) {
  // No Windows, o tauri-driver entrega os argumentos ao WebView2, e não ao
  // aplicativo; por isso o arquivo também vai pela variável de ambiente.
  if (arquivo) process.env.MEU_LEITOR_PDF_ARQUIVO = arquivo;
  else delete process.env.MEU_LEITOR_PDF_ARQUIVO;
  const args = arquivo ? [arquivo] : [];
  // O tauri-driver repassa o próprio ambiente ao aplicativo: um por sessão.
  // NATIVE_DRIVER: caminho do msedgedriver ou do WebKitWebDriver, se não estiver no PATH.
  const opcoes = process.env.NATIVE_DRIVER ? ["--native-driver", process.env.NATIVE_DRIVER] : [];
  // No Linux, num grupo de processos próprio: ao fechar, encerra o grupo todo
  // (WebKitWebDriver, aplicativo e processos de PDF), para nada ficar rodando.
  const grupo = process.platform !== "win32";
  driverProc = spawn(tauriDriver, opcoes, { stdio: ["ignore", "inherit", "inherit"], detached: grupo });
  await new Promise((r) => setTimeout(r, 1500));
  navegador = await new Builder()
    .usingServer("http://127.0.0.1:4444/")
    .withCapabilities({ browserName: "wry", "tauri:options": { application: aplicativo, args } })
    .build();
}

async function fechar() {
  await navegador?.quit();
  navegador = undefined;
  if (driverProc?.pid && process.platform !== "win32") {
    try {
      process.kill(-driverProc.pid, "SIGKILL");
    } catch {
      // o grupo já terminou
    }
  } else {
    driverProc?.kill();
  }
  driverProc = undefined;
  await new Promise((r) => setTimeout(r, 500));
}

const esperar = (css, ms = 20000) => navegador.wait(until.elementLocated(By.css(css)), ms);

before(() => assert.ok(existsSync(aplicativo), `aplicativo não encontrado: ${aplicativo}`));

after(fechar);

describe("tela inicial", () => {
  before(() => abrir());
  after(fechar);

  it("mostra as ferramentas rápidas", async () => {
    await esperar(".rapida");
    const rapidas = await navegador.findElements(By.css(".rapida"));
    assert.ok(rapidas.length >= 10, `esperava as ferramentas rápidas, achou ${rapidas.length}`);
    const titulo = await navegador.findElement(By.css("#titulo-rapidas")).getText();
    assert.equal(titulo, "Ferramentas rápidas");
  });

  it("mostra a versão e a opção de atualização automática", async () => {
    const rodape = await (await esperar(".inicio-rodape")).getText();
    assert.match(rodape, /Versão \d+\.\d+\.\d+/);
    const caixa = await navegador.findElement(By.css(".inicio-auto input"));
    assert.equal(await caixa.isSelected(), true);
    assert.match(rodape, /Manual do usuário/);
  });

  it("mostra os recentes à esquerda e as ferramentas à direita", async () => {
    const recentes = await (await esperar(".inicio-recentes")).getRect();
    const ferramentas = await navegador.findElement(By.css(".inicio-ferramentas")).getRect();
    assert.ok(recentes.x < ferramentas.x, "os recentes deveriam ficar à esquerda");
  });
});

describe("documento aberto", () => {
  before(() => abrir(pdf));
  after(fechar);

  it("abre o PDF indicado ao iniciar e mostra o total de páginas", async () => {
    const total = await esperar(".campo-pagina span");
    await navegador.wait(async () => (await total.getText()) === "de 2", 20000);
    const campo = await navegador.findElement(By.css(".campo-pagina input"));
    assert.equal(await campo.getAttribute("value"), "1");
  });

  it("vai para a próxima página", async () => {
    const proxima = await navegador.findElement(By.css('button[aria-label="Próxima página"]'));
    await proxima.click();
    const campo = await navegador.findElement(By.css(".campo-pagina input"));
    await navegador.wait(async () => (await campo.getAttribute("value")) === "2", 10000);
  });

  it("desenha as páginas", async () => {
    await navegador.wait(async () => (await navegador.findElements(By.css("img[src*='pdfpage']"))).length > 0, 20000);
  });

  it("troca as abas da faixa de opções", async () => {
    const abas = await navegador.findElements(By.css(".faixa-aba"));
    assert.equal(abas.length, 7);
    await navegador.findElement(By.css("#faixa-aba-paginas")).click();
    await esperar('.faixa-painel button[title="Organizar páginas"]', 5000);
    await navegador.findElement(By.css("#faixa-aba-inicio")).click();
  });

  it("põe Pesquisar à direita de Propriedades do documento", async () => {
    const props = await (await esperar('.faixa-painel button[title="Propriedades do documento"]')).getRect();
    const pesquisar = await navegador.findElement(By.css('.faixa-painel button[title="Pesquisar (Ctrl+F)"]')).getRect();
    assert.ok(pesquisar.x > props.x && Math.abs(pesquisar.y - props.y) < 4);
  });

  it("abre o manual numa janela separada", async () => {
    await (await esperar('.faixa-manual[aria-label="Manual do usuário"]')).click();
    await navegador.wait(async () => (await navegador.getAllWindowHandles()).length === 2, 15000);
    const principal = await navegador.getWindowHandle();
    const manual = (await navegador.getAllWindowHandles()).find((h) => h !== principal);
    await navegador.switchTo().window(manual);
    const titulo = await (await esperar("h1")).getText();
    assert.match(titulo, /Meu Leitor e Editor/);
    await navegador.close();
    await navegador.switchTo().window(principal);
  });
});
