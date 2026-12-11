# SPDX-License-Identifier: GPL-3.0-or-later
# Captura as telas do vídeo de apresentação num idioma: copia os documentos de
# exemplo (docs/<idioma>/) para C:\Users\Public\Documents\<pasta>, abre o
# aplicativo compilado pelo tauri-driver (MEU_LEITOR_PDF_TESTE=1), troca o idioma
# da interface e grava cap/<idioma>/*.png (1600 x 1050).
# Uso: python capturar.py <idioma> [cena ...]   (Windows; requer NATIVE_DRIVER)
# A IA usa um modelo local do Ollama (llama3.1). No fim, o idioma da interface
# volta ao que estava.
import json
import os
import shutil
import subprocess
import sys
import time
import urllib.request

AQUI = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, AQUI)
from textos_docs import DOCS  # noqa: E402

IDIOMA = sys.argv[1]
TX = DOCS[IDIOMA]
os.environ["IDIOMA_UI"] = IDIOMA
import wd  # noqa: E402

CAP = os.path.join(AQUI, "cap") if IDIOMA == "pt-BR" else os.path.join(AQUI, "cap", IDIOMA)
PASTA = os.path.join(r"C:\Users\Public\Documents", TX["pasta"])
ARQ = {k: os.path.join(PASTA, v) for k, v in TX["arquivos"].items()}
APP = os.path.abspath(wd.APP)
V = ".vista:not(.oculta)"


def js(codigo):
    """Executa JavaScript (com ajudantes.js) e devolve o valor."""
    corpo = open(os.path.join(AQUI, codigo), encoding="utf8").read() if codigo.endswith(".js") else codigo
    pre = "const TR = " + json.dumps(wd.traducoes(), ensure_ascii=False) + ";\n"
    pre += open(os.path.join(AQUI, "ajudantes.js"), encoding="utf8").read()
    return wd.req("POST", f"/session/{wd.sid()}/execute/sync", {"script": pre + "\nreturn (async () => {\n" + corpo + "\n})();", "args": []})


# Retângulo de um elemento em pixels da captura (x0, y0, x1, y1).
RECT = "const e = $EL; if (!e) return null; const r = e.getBoundingClientRect(); const k = devicePixelRatio; return [r.left * k, r.top * k, r.right * k, r.bottom * k].map(Math.round)"


def clicar(css):
    wd.req("POST", f"/session/{wd.sid()}/element/{wd.achar(css)}/click", {})


def digitar(css, texto, limpar=False):
    if limpar:
        texto = "\ue009a\ue000" + texto
    wd.req("POST", f"/session/{wd.sid()}/element/{wd.achar(css)}/value", {"text": texto})


def arrastar(x0, y0, x1, y1, ms=300):
    wd.req("POST", f"/session/{wd.sid()}/actions", {"actions": [{"type": "pointer", "id": "mouse", "parameters": {"pointerType": "mouse"}, "actions": [
        {"type": "pointerMove", "duration": 0, "x": x0, "y": y0}, {"type": "pointerDown", "button": 0},
        {"type": "pointerMove", "duration": ms, "x": x1, "y": y1}, {"type": "pointerUp", "button": 0}]}]})


def foto(nome):
    # Espera as imagens das páginas visíveis terminarem de carregar.
    js("""for (let i = 0; i < 40; i++) {
        const ims = $$('.vista:not(.oculta) img[src*=pdfpage]').filter((im) => { const r = im.getBoundingClientRect(); return r.bottom > 0 && r.top < innerHeight; });
        if (ims.length && ims.every((im) => im.complete && im.naturalWidth > 0)) break;
        await espera(250);
      } return 1""")
    time.sleep(1.0)
    import base64
    png = base64.b64decode(wd.req("GET", f"/session/{wd.sid()}/screenshot"))
    open(os.path.join(CAP, nome + ".png"), "wb").write(png)
    print("  ", nome)


def dialogos():
    r = subprocess.run(["powershell.exe", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", os.path.join(AQUI, "janelas.ps1")], capture_output=True, text=True, encoding="utf-8", errors="replace")
    return [l.split(" | ")[0] for l in r.stdout.splitlines() if "#32770" in l]


def confirmar_dialogos(espera=40, tecla="{ENTER}"):
    """Aceita cada diálogo nativo que aparecer até nenhum surgir por alguns segundos."""
    fim = time.time() + espera
    vistos = 0
    quieto = None
    while time.time() < fim:
        d = dialogos()
        if d:
            subprocess.run(["powershell.exe", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", os.path.join(AQUI, "janelas.ps1"), "teclas", d[0], tecla], capture_output=True)
            vistos += 1
            quieto = None
        else:
            quieto = quieto or time.time()
            if vistos and time.time() - quieto > 6:
                break
            time.sleep(1)
    return vistos


def abrir_outro(arquivo):
    """Abre mais um arquivo na janela já aberta (instância única)."""
    env = dict(os.environ, MEU_LEITOR_PDF_TESTE="1")
    subprocess.Popen([APP, arquivo], env=env)
    time.sleep(4)


def esperar(cond, max_s=120, passo=1.0):
    for _ in range(int(max_s / passo)):
        v = js(cond)
        if v:
            return v
        time.sleep(passo)
    raise SystemExit("tempo esgotado: " + cond[:80])


# ---------------------------------------------------------------- cenas
def preparar():
    os.makedirs(CAP, exist_ok=True)
    os.makedirs(PASTA, exist_ok=True)
    origem = os.path.join(AQUI, "docs", IDIOMA)
    for k, nome in (("relatorio", "relatorio.pdf"), ("oficio", "oficio-digitalizado.pdf"), ("ficha", "ficha-voluntario.pdf")):
        shutil.copyfile(os.path.join(origem, nome), ARQ[k])
    # O aplicativo abre o arquivo de MEU_LEITOR_PDF_ARQUIVO (os argumentos não chegam pelo driver).
    global DRIVER
    env = dict(os.environ, MEU_LEITOR_PDF_TESTE="1", MEU_LEITOR_PDF_ARQUIVO=ARQ["relatorio"])
    nativo = os.environ.get("NATIVE_DRIVER")
    DRIVER = subprocess.Popen([shutil.which("tauri-driver") or os.path.expanduser("~/.cargo/bin/tauri-driver.exe")] + (["--native-driver", nativo] if nativo else []),
                              env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    time.sleep(2)
    v = wd.req("POST", "/session", {"capabilities": {"alwaysMatch": {"browserName": "wry", "tauri:options": {"application": APP, "args": [ARQ["relatorio"]]}}}})
    open(wd.SESSAO, "w").write(v["sessionId"])
    wd.req("POST", f"/session/{wd.sid()}/window/rect", {"width": 1536, "height": 864, "x": 0, "y": 0})
    esperar("return document.querySelector(\"img[src*='pdfpage']\") ? 1 : 0", 60)
    original = js("return localStorage.getItem('idioma')")
    open(os.path.join(AQUI, ".idioma-original"), "w").write(json.dumps(original))
    # Troca o idioma pela tela inicial, como o usuário faria.
    js(f"""$$('.abas .aba-inicio')[0].click(); await espera(800);
        valor($('.inicio-preferencias select'), {json.dumps(IDIOMA)}); await espera(800);
        $$('.abas .aba-doc button')[0].click(); await espera(1500); return 1""")
    js("passos/zoom.js")


def editar():
    linha = TX["p2"].split(",")[0]
    js(f"window.__linha = {json.dumps(linha)}; return 1")
    js("aba('editar'); await espera(300); if (!$('.objeto')) bt('Editar texto e imagens'); await espera(1500); return 1")
    js("passos/editar-prep.js")
    clicar(f'.objeto.texto[title^="{linha}"]')
    time.sleep(0.7)
    foto("editar1")
    digitar(".objeto.escolhido", "\ue007")
    time.sleep(0.9)
    digitar(".modal textarea", TX["linha_editada"], limpar=True)
    time.sleep(0.6)
    foto("editar2")
    js("porTexto('.modal button','Aplicar').click(); await espera(2000); bt('Editar texto e imagens'); await espera(1500); return 1")
    foto("editar3")


def organizar():
    js("passos/organizar.js")
    foto("organizar1")
    js("passos/organizar2.js")
    foto("organizar2")


def converter():
    for aba_, botao, nome in (("converter", "Exportar", "exportar"), ("converter", "Criar PDF", "criar")):
        js(f"window.__aba='{aba_}'; window.__botao={json.dumps(botao)}; return 1")
        js("passos/dialogo.js")
        foto(nome)
    js("document.dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',bubbles:true})); await espera(500); aba('converter'); await espera(600); return 1")
    foto("aba-converter")


def ocr():
    js("for (const b of $$('.organizar-barra button')) if (b.textContent.includes(tr('Cancelar'))) b.click(); document.dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',bubbles:true})); return 1")
    abrir_outro(ARQ["oficio"])
    esperar("return $$('.abas .aba-doc').length >= 2 ? 1 : 0")
    time.sleep(2)
    js("passos/ocr.js")
    js("valor($$('select[aria-label=Zoom]').find(visivel),'pagina'); await espera(1200); return 1")
    foto("ocr0")
    js("bt('Digitalização e OCR'); await espera(1500); return 1")
    foto("ocr1")
    js("porTexto('[role=dialog] button','Reconhecer').click(); return 1")
    esperar(f"return $$('[role=dialog]').filter(visivel).some(d => d.innerText.includes({json.dumps(wd.traducoes().get('Tornar pesquisável', 'Tornar pesquisável'))})) ? 1 : 0", 180, 2)
    time.sleep(1)
    foto("ocr2")
    js("porTexto('[role=dialog] button','Tornar pesquisável').click(); await espera(4000); return 1")
    js("aba('inicio'); await espera(400); bt('Pesquisar'); await espera(800); return 1")
    digitar(f"{V} .pesquisa input", TX["busca"] + "\ue007")
    time.sleep(2)
    foto("ocr3")
    js("bt('Pesquisar'); return 1")


def assinar():
    abrir_outro(ARQ["ficha"])
    esperar("return $$('.abas .aba-doc').length >= 3 ? 1 : 0")
    time.sleep(2)
    js("valor($$('select[aria-label=Zoom]').find(visivel),'pagina'); await espera(1200); aba('editar'); await espera(400); bt('Preencher'); await espera(1500); return 1")
    for campo, valor in zip(["nome", "email", "telefone", "area", "disponibilidade"], TX["fi_valores"]):
        digitar(f"{V} input[aria-label={campo}]", valor)
    clicar(f"{V} input[aria-label=termo]")
    digitar(f"{V} input[aria-label=data]", TX["fi_valores"][5])
    js("document.activeElement.blur(); const f=$$('.painel-topo button').find(visivel); if(f) f.click(); await espera(400); valor($$('select[aria-label=Zoom]').find(visivel),'100'); await espera(1500); for (const el of $$('.vista:not(.oculta) *')) if (el.scrollHeight > el.clientHeight + 5 && getComputedStyle(el).overflowY !== 'visible') el.scrollTop = 0; await espera(800); return 1")
    foto("form2")
    js("valor($$('select[aria-label=Zoom]').find(visivel),'pagina'); await espera(1000); return 1")
    js("passos/assinar.js")
    digitar(f'[role=dialog] input[aria-label="{wd.traducoes().get("Seu nome", "Seu nome")}"]', TX["assinante"])
    time.sleep(0.6)
    foto("assinar1")
    js("const d=$$('[role=dialog]').filter(visivel)[0]; const bs=[...d.querySelectorAll('button')].filter(b=>b.textContent.trim()===tr('Usar')); bs[bs.length-1].click(); await espera(800); return 1")
    arrastar(660, 690, 840, 735)
    time.sleep(1.2)
    js("aba('editar'); await espera(300); const ed=achar('Editar texto e imagens'); if(ed.classList.contains('ligado')) ed.click(); await espera(800); const pr=achar('Preencher'); if(!pr.classList.contains('ligado')) pr.click(); await espera(1000); const t=$$('input[aria-label=termo]').find(visivel); if(t && !t.checked) t.click(); await espera(600); document.activeElement.blur(); return 1")
    foto("assinar2")
    js("aba('proteger'); await espera(300); bt('Assinar com certificado digital'); await espera(1200); const d=$$('[role=dialog]').filter(visivel)[0]; const t=[...d.querySelectorAll('input')].filter(i=>i.type==='text'); t[0].id='motivo-v'; t[1].id='local-v'; return t.length")
    digitar("#motivo-v", TX["motivo"])
    digitar("#local-v", TX["local"])
    time.sleep(0.5)
    foto("certificado")
    js("document.dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',bubbles:true})); await espera(500); const x=$$('[role=dialog]').filter(visivel)[0]; if (x) porTexto('[role=dialog] button','Cancelar')?.click(); return 1")


def seguranca():
    js("passos/tarja.js")
    digitar("#marcar-v", TX["documento"])
    js("passos/marcar.js")
    digitar("#marcar-v", TX["dados_conta"])
    js("passos/marcar.js")
    js("window.__desloc=200; return 1")
    js("passos/tarja-ver.js")
    foto("tarja1")
    js("const b=$$('button').filter(visivel).filter(b=>b.textContent.trim()===tr('Aplicar')); b[b.length-1].click(); return 1")
    print("   diálogos:", confirmar_dialogos())
    js("await espera(1500); const v=$$('.vista:not(.oculta)')[0]; const a=v.querySelector('.area'); const p=[...v.querySelectorAll('div.pagina')][3]; a.scrollTop=p.offsetTop+200; await espera(1500); return 1")
    foto("tarja2")
    js("bt('Proteger com senha'); await espera(1200); const d=$$('[role=dialog]').filter(visivel)[0]; const p=[...d.querySelectorAll('input')].filter(i=>i.type==='password'); p.forEach((x,i)=>x.id='senha-v'+i); return p.length")
    digitar("#senha-v0", "exemplo2026")
    digitar("#senha-v1", "exemplo2026dono")
    js("document.activeElement.blur(); await espera(400); return 1")
    foto("senha")
    js("porTexto('[role=dialog] button','Cancelar').click(); await espera(600); bt('Remover informações ocultas'); await espera(1500); return 1")
    foto("higienizar")
    js("document.dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',bubbles:true})); await espera(500); const x=$$('[role=dialog]').filter(visivel)[0]; if (x) porTexto('[role=dialog] button','Cancelar')?.click(); return 1")


def ia():
    try:
        urllib.request.urlopen("http://127.0.0.1:11434/", timeout=3)
    except OSError:
        raise SystemExit("Ollama não está rodando (ollama serve).")
    js("passos/ia.js")
    # O modelo local às vezes responde sem citar páginas ou em outro idioma:
    # nesse caso abre uma conversa nova e pede de novo.
    estrangeiro = {"en": ("ção", "ões"), "es": ("ção", "ões", "ã", " the "), "fr": ("ção", "ões", " the "),
                   "de": ("ção", "ões", " the "), "pt-PT": (" the ",)}.get(IDIOMA, ())
    for tentativa in range(5):
        if tentativa:
            print("   nova tentativa", tentativa)
            js("porTexto('.painel-ia button','Nova conversa').click(); await espera(800); return 1")
        js("porTexto('.painel-ia button','Resumir o documento').click(); return 1")
        # Espera a resposta terminar: texto estável por 15 s.
        anterior, estavel = "", 0
        for _ in range(120):
            time.sleep(3)
            t = js("const p=$$('.painel-ia').find(visivel); return p.innerText")
            estavel = estavel + 3 if t == anterior else 0
            anterior = t
            if estavel >= 15:
                break
        n = js("const p=$$('.painel-ia').find(visivel); return [...p.querySelectorAll('button, a')].filter(b=>/^p\\./.test(b.textContent.trim())).length")
        if n and not any(x in t for x in estrangeiro):
            break
    js("const p=$$('.painel-ia').find(visivel); for (const el of p.querySelectorAll('*')) if (el.scrollHeight>el.clientHeight+5 && getComputedStyle(el).overflowY!=='visible') el.scrollTop=0; await espera(600); return 1")
    foto("ia1")
    pos = {"resumir": js(RECT.replace("$EL", "porTexto('.painel-ia button','Resumir o documento')"))}
    citacoes = js("const p=$$('.painel-ia').find(visivel); return [...p.querySelectorAll('button, a')].map(b=>b.textContent.trim()).filter(t=>/^p\\./.test(t))")
    print("   citações:", citacoes)
    # Clica nas citações (p. 2 primeiro) até uma destacar um trecho no PDF.
    for alvo in sorted(set(citacoes), key=lambda c: (c != "p. 2", citacoes.index(c))):
        cit = f"[...$$('.painel-ia').find(visivel).querySelectorAll('button, a')].find(b=>b.textContent.trim()==={json.dumps(alvo)})"
        js(f"{cit}.scrollIntoView({{block: 'center'}}); await espera(500); {cit}.click(); await espera(2500); return 1")
        if js("return $$('.vista:not(.oculta) .destaque').some(visivel) ? 1 : 0"):
            break
    print("   citação usada:", alvo)
    pos["citacao"] = js(RECT.replace("$EL", cit))
    pos["destaque"] = js(RECT.replace("$EL", "$$('.vista:not(.oculta) .destaque').find(visivel)"))
    foto("ia2")
    # Posições (pixels da captura) usadas por cenas.py para o cursor e os destaques.
    json.dump(pos, open(os.path.join(CAP, "pos.json"), "w"), indent=1)
    print("   posições:", pos)


def nuvem():
    js("const f=$$('.painel-topo button').find(visivel); if(f) f.click(); await espera(400); aba('inicio'); await espera(300); bt('Salvar (Ctrl+S)'); return 1")
    print("   diálogos:", confirmar_dialogos(15))
    js(f"const b=$$('.trilho button').filter(visivel).find(b=>b.textContent.includes(tr('Versões'))); b.click(); await espera(1500); return 1")
    foto("versoes")
    js("const f=$$('.painel-topo button').find(visivel); if(f) f.click(); document.dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',bubbles:true})); await espera(600); $$('.abas .aba-inicio')[0].click(); await espera(1500); return 1")
    foto("inicio")


DRIVER = None


def encerrar():
    arq = os.path.join(AQUI, ".idioma-original")
    if os.path.exists(arq):
        original = json.loads(open(arq).read())
        js("localStorage.removeItem('idioma'); return 1" if original is None else f"localStorage.setItem('idioma', {json.dumps(original)}); return 1")
        os.remove(arq)
    if os.path.exists(wd.SESSAO):
        try:
            wd.req("DELETE", f"/session/{wd.sid()}")
        finally:
            os.remove(wd.SESSAO)
    if DRIVER:
        DRIVER.kill()


CENAS = [editar, organizar, converter, ocr, assinar, seguranca, ia, nuvem]

if __name__ == "__main__":
    pedidas = sys.argv[2:]
    preparar()
    try:
        for f in CENAS:
            if not pedidas or f.__name__ in pedidas:
                print(f.__name__)
                f()
    finally:
        encerrar()
