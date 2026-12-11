# SPDX-License-Identifier: GPL-3.0-or-later
# Cliente WebDriver mínimo (tauri-driver em 127.0.0.1:4444) usado para capturar
# as telas do vídeo de apresentação. Uso: python wd.py <comando> [args]
#   start <arquivo.pdf> [...]    abre o aplicativo (sessão guardada em .sessao)
#   js "<código>"|arquivo.js     executa JavaScript e imprime o retorno; com
#                                IDIOMA_UI=en (por exemplo), tr("texto em pt-BR") traduz
#   click "<css>"                clica no elemento
#   keys "<css>" "<texto>"       digita no elemento
#   shot <arquivo.png>           captura a janela
#   size <largura> <altura>      tamanho da janela
#   quit
import base64, json, os, sys, urllib.request

BASE = "http://127.0.0.1:4444"
AQUI = os.path.dirname(os.path.abspath(__file__))
SESSAO = os.path.join(AQUI, ".sessao")
APP = os.environ.get("APP", os.path.join(AQUI, "../../../../target/release/meu-leitor-pdf.exe"))
EL = "element-6066-11e4-a52e-4f735466cecf"  # chave W3C do elemento
I18N = os.path.join(AQUI, "../../src/i18n")


def req(metodo, caminho, corpo=None):
    dados = json.dumps(corpo).encode() if corpo is not None else None
    r = urllib.request.Request(BASE + caminho, data=dados, method=metodo, headers={"Content-Type": "application/json"})
    try:
        return json.loads(urllib.request.urlopen(r, timeout=300).read() or b"{}").get("value")
    except urllib.error.HTTPError as e:
        raise SystemExit(f"erro {e.code}: {e.read()[:400]!r}")


def traducoes():
    """Textos da interface: valor em pt-BR -> valor no idioma IDIOMA_UI (vazio em pt-BR)."""
    idioma = os.environ.get("IDIOMA_UI", "pt-BR")
    if idioma == "pt-BR":
        return {}
    pt = json.load(open(os.path.join(I18N, "pt-BR.json"), encoding="utf8"))
    alvo = json.load(open(os.path.join(I18N, f"{idioma}.json"), encoding="utf8"))
    tr = {}
    for k, v in pt.items():
        if k in alvo and v not in tr:
            tr[v] = alvo[k]
    return tr


def sid():
    return open(SESSAO).read().strip()


def achar(css):
    return req("POST", f"/session/{sid()}/element", {"using": "css selector", "value": css})[EL]


def main(a):
    cmd = a[0]
    if cmd == "start":
        os.environ["MEU_LEITOR_PDF_TESTE"] = "1"
        caps = {"capabilities": {"alwaysMatch": {"browserName": "wry", "tauri:options": {"application": os.path.abspath(APP), "args": [os.path.abspath(p) for p in a[1:]]}}}}
        v = req("POST", "/session", caps)
        open(SESSAO, "w").write(v["sessionId"])
        print(v["sessionId"])
    elif cmd == "js":
        # Código direto ou arquivo .js; recebe as funções de ajudantes.js.
        corpo = open(a[1], encoding="utf8").read() if a[1].endswith(".js") else a[1]
        pre = "const TR = " + json.dumps(traducoes(), ensure_ascii=False) + ";\n"
        pre += open(os.path.join(AQUI, "ajudantes.js"), encoding="utf8").read()
        script = pre + "\nreturn (async () => {\n" + corpo + "\n})();"
        print(json.dumps(req("POST", f"/session/{sid()}/execute/sync", {"script": script, "args": []}), ensure_ascii=False))
    elif cmd == "jsasync":
        print(json.dumps(req("POST", f"/session/{sid()}/execute/async", {"script": a[1], "args": []}), ensure_ascii=False))
    elif cmd == "click":
        req("POST", f"/session/{sid()}/element/{achar(a[1])}/click", {})
    elif cmd == "keys":
        req("POST", f"/session/{sid()}/element/{achar(a[1])}/value", {"text": a[2].replace("{tudo}", "a").replace("{enter}", "").replace("{esc}", "")})
    elif cmd == "clear":
        req("POST", f"/session/{sid()}/element/{achar(a[1])}/clear", {})
    elif cmd == "actions":
        req("POST", f"/session/{sid()}/actions", {"actions": json.loads(a[1])})
    elif cmd == "shot":
        png = base64.b64decode(req("GET", f"/session/{sid()}/screenshot"))
        open(a[1], "wb").write(png)
        print(a[1], len(png))
    elif cmd == "size":
        req("POST", f"/session/{sid()}/window/rect", {"width": int(a[1]), "height": int(a[2]), "x": 0, "y": 0})
    elif cmd == "quit":
        req("DELETE", f"/session/{sid()}")


if __name__ == "__main__":
    main(sys.argv[1:])
