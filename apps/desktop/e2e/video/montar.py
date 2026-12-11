# SPDX-License-Identifier: GPL-3.0-or-later
# Monta o vídeo de apresentação: capturas do aplicativo numa janela animada,
# títulos das funcionalidades, cursor, destaques, legendas embutidas, narração
# (narrar.py) e trilha (musica.py). Gera também as legendas .srt e .vtt.
# Uso: python montar.py [idioma] [--previa SEGUNDOS...] [--processos N] [--sem-legendas]
# Com --sem-legendas (versão do site, em saida/<idioma>/site/) a legenda fica só no .vtt.
import argparse
import json
import math
import os
import subprocess
import sys
import wave
from concurrent.futures import ProcessPoolExecutor

import imageio_ffmpeg
import numpy as np
from PIL import Image, ImageDraw, ImageFilter, ImageFont

import musica
from cenas import INTEIRA, TITULOS_ORDEM, cenas_para

AQUI = os.path.dirname(os.path.abspath(__file__))
RAIZ = os.path.abspath(os.path.join(AQUI, "../../../.."))
FFMPEG = imageio_ffmpeg.get_ffmpeg_exe()
FONTE = os.path.join(AQUI, "../../src-tauri/fontes/Inter[opsz,wght].ttf")
W, H, FPS = 1920, 1080, 30
TAXA = 48000
# Janela da captura (proporção das capturas 1600 x 1050).
FX, FY, FW, FH = 260, 92, 1400, 919
IW, IH = 1600, 1050
VELOCIDADE = 1.1  # narração 10% mais rápida, sem mudar o tom
PAUSA_FRASE, PAUSA_CENA, INICIO, FINAL = 0.32, 0.75, 0.8, 3.0

AZUL = (29, 78, 216)
CIANO = (14, 165, 233)
AMBAR = (245, 158, 11)
VERDE = (22, 163, 74)


# ---------------------------------------------------------------- utilidades
def fonte(tam, peso=600):
    f = ImageFont.truetype(FONTE, tam)
    f.set_variation_by_axes([min(32, max(14, tam)), peso])
    return f


def suave(x):
    x = min(1.0, max(0.0, x))
    return x * x * (3 - 2 * x)


def suave3(x):
    x = min(1.0, max(0.0, x))
    return 4 * x ** 3 if x < 0.5 else 1 - (-2 * x + 2) ** 3 / 2


def mola(x):
    """Entrada com leve passada do ponto (0 a 1)."""
    x = min(1.0, max(0.0, x))
    c = 1.70158
    return 1 + (c + 1) * (x - 1) ** 3 + c * (x - 1) ** 2


def pilula(texto, tam, cor_fundo, cor_texto=(255, 255, 255), peso=600, px=28, py=14, raio=None, icone=None):
    f = fonte(tam, peso)
    caixa = f.getbbox(texto)
    tw, th = caixa[2] - caixa[0], f.getmetrics()[0]
    extra = 0
    if icone:
        extra = int(tam * 1.1)
    w, h = tw + 2 * px + extra, th + 2 * py
    im = Image.new("RGBA", (w + 24, h + 24), (0, 0, 0, 0))
    sombra = Image.new("RGBA", im.size, (0, 0, 0, 0))
    ImageDraw.Draw(sombra).rounded_rectangle((12, 16, 12 + w, 16 + h), raio or h // 2, fill=(0, 0, 0, 70))
    im = Image.alpha_composite(im, sombra.filter(ImageFilter.GaussianBlur(6)))
    d = ImageDraw.Draw(im)
    d.rounded_rectangle((12, 12, 12 + w, 12 + h), raio or h // 2, fill=cor_fundo)
    x = 12 + px
    if icone == "ok":
        r = tam * 0.42
        cx, cy = x + r, 12 + h / 2
        d.line([(cx - r * 0.55, cy), (cx - r * 0.1, cy + r * 0.45), (cx + r * 0.6, cy - r * 0.5)], fill=cor_texto, width=max(3, tam // 9), joint="curve")
        x += extra
    d.text((x, 12 + py - caixa[1] + (th - (caixa[3] - caixa[1])) // 2 + caixa[1] - 2), texto, font=f, fill=cor_texto)
    return im


def colar(base, im, x, y, alfa=1.0, escala=1.0):
    """Cola um RGBA centrado em (x, y) com opacidade e escala."""
    if alfa <= 0.01:
        return
    if escala != 1.0:
        im = im.resize((max(1, int(im.width * escala)), max(1, int(im.height * escala))), Image.BICUBIC)
    if alfa < 1.0:
        a = im.getchannel("A").point(lambda v: int(v * alfa))
        im = im.copy()
        im.putalpha(a)
    x0, y0 = int(x - im.width / 2), int(y - im.height / 2)
    # alpha_composite não aceita destino negativo: recorta o que sai da borda.
    cx, cy = max(0, -x0), max(0, -y0)
    if cx >= im.width or cy >= im.height or x0 >= base.width or y0 >= base.height:
        return
    base.alpha_composite(im.crop((cx, cy, im.width, im.height)), (x0 + cx, y0 + cy))


# ---------------------------------------------------------------- áudio
def ler_wav(arq):
    with open(arq, "rb") as f:
        dados = f.read()
    with wave.open(arq) as w:
        taxa, canais = w.getframerate(), w.getnchannels()
    i = dados.find(b"data") + 8
    a = np.frombuffer(dados[i:i + (len(dados) - i) // 2 * 2], dtype="<i2").astype(np.float32) / 32768
    if canais > 1:
        a = a.reshape(-1, canais).mean(axis=1)
    return a, taxa


def preparar_frase(arq, destino):
    """Acelera, passa para 48 kHz e corta silêncio nas pontas."""
    if not os.path.exists(destino):
        subprocess.run([FFMPEG, "-y", "-loglevel", "error", "-i", arq, "-af", f"atempo={VELOCIDADE}", "-ar", str(TAXA), "-ac", "1", destino], check=True)
    a, _ = ler_wav(destino)
    env = np.abs(a) > 0.02
    nz = np.nonzero(env)[0]
    i0 = max(0, nz[0] - int(0.04 * TAXA))
    i1 = min(len(a), nz[-1] + int(0.08 * TAXA))
    return a[i0:i1]


# ---------------------------------------------------------------- linha do tempo
def duracoes(idioma):
    """Duração (s) de cada frase já preparada, por cena."""
    rot = json.load(open(os.path.join(AQUI, f"roteiro.{idioma}.json"), encoding="utf8"))
    frases = iter(json.load(open(os.path.join(AQUI, "audio", idioma, "frases.json"), encoding="utf8")))
    proc = os.path.join(AQUI, "audio", idioma, "proc")
    os.makedirs(proc, exist_ok=True)
    saida = []
    for cena in rot["cenas"]:
        d = []
        for _ in cena["frases"]:
            f = next(frases)
            d.append(len(preparar_frase(os.path.join(AQUI, f["arquivo"]), os.path.join(proc, os.path.basename(f["arquivo"])))) / TAXA)
        saida.append(d)
    return saida


def montar_linha(idioma):
    rot = json.load(open(os.path.join(AQUI, f"roteiro.{idioma}.json"), encoding="utf8"))
    frases = json.load(open(os.path.join(AQUI, "audio", idioma, "frases.json"), encoding="utf8"))
    proc = os.path.join(AQUI, "audio", idioma, "proc")
    os.makedirs(proc, exist_ok=True)
    t = INICIO
    cenas = []
    audio = []
    k = 0
    for cena in rot["cenas"]:
        c = {"id": cena["id"], "titulo": cena.get("titulo"), "inicio": t, "frases": []}
        for fi, texto in enumerate(cena["frases"]):
            f = frases[k]
            k += 1
            assert f["texto"] == texto, (f["texto"], texto)
            a = preparar_frase(os.path.join(AQUI, f["arquivo"]), os.path.join(proc, os.path.basename(f["arquivo"])))
            dur = len(a) / TAXA
            c["frases"].append({"texto": texto, "inicio": t, "fim": t + dur})
            audio.append((t, a))
            t += dur + PAUSA_FRASE
            if cena["id"] == "abertura" and fi == 1:
                t += 0.5  # "Respira."
        t += PAUSA_CENA
        c["fim"] = t
        cenas.append(c)
    total = t + FINAL
    # Tomadas com início e fim. Os atrasos de cenas.py foram medidos na narração
    # em pt-BR: em outro idioma, valem na mesma proporção da frase.
    ref = duracoes("pt-BR") if idioma != "pt-BR" else None
    roteiro_visual = cenas_para(idioma)
    tomadas = []
    for ci, c in enumerate(cenas):
        lista = roteiro_visual[c["id"]]
        for i, s in enumerate(lista):
            fr = c["frases"][s["frase"]]
            atraso = s.get("atraso", 0)
            if ref and atraso:
                atraso *= (fr["fim"] - fr["inicio"]) / ref[ci][s["frase"]]
            ini = fr["inicio"] + atraso
            if i == 0:
                ini = c["inicio"] - (PAUSA_CENA if c is not cenas[0] else INICIO) * 0.5
            tomadas.append(dict(s, cena=c["id"], inicio=ini))
    for i, s in enumerate(tomadas):
        s["fim"] = tomadas[i + 1]["inicio"] if i + 1 < len(tomadas) else total
    return rot, cenas, tomadas, audio, total


def quebrar(texto, f, largura):
    linhas, atual = [], ""
    for p in texto.split():
        tt = (atual + " " + p).strip()
        if f.getlength(tt) <= largura:
            atual = tt
        else:
            linhas.append(atual)
            atual = p
    return linhas + [atual]


def partes_legenda(texto, f, largura):
    """Separa em frases (. ? ! :) e junta as curtas enquanto couberem em duas linhas."""
    import re
    pedacos = [p for p in re.split(r"(?<=[.?!:])\s+", texto) if p]
    partes = []
    for p in pedacos:
        if partes and len(quebrar(partes[-1] + " " + p, f, largura)) <= 1:
            partes[-1] += " " + p
        else:
            partes.append(p)
    # Partes que ainda passam de duas linhas são divididas pela metade nas vírgulas ou palavras.
    saida = []
    for p in partes:
        while len(quebrar(p, f, largura)) > 2:
            ps = p.split()
            meio = len(ps) // 2
            virg = [i for i, w in enumerate(ps[:-1]) if w.endswith(",")]
            corte = min(virg, key=lambda i: abs(i + 1 - meio)) + 1 if virg else meio
            saida.append(" ".join(ps[:corte]))
            p = " ".join(ps[corte:])
        saida.append(p)
    return saida


def equilibrar(texto, f, largura):
    """Uma linha se couber; senão duas linhas de largura parecida."""
    if f.getlength(texto) <= largura:
        return [texto]
    ps = texto.split()
    melhor = None
    for i in range(1, len(ps)):
        a, b = " ".join(ps[:i]), " ".join(ps[i:])
        la, lb = f.getlength(a), f.getlength(b)
        if la <= largura and lb <= largura:
            custo = max(la, lb) - (60 if ps[i - 1][-1] in ",.:;?!" else 0)
            if melhor is None or custo < melhor[0]:
                melhor = (custo, [a, b])
    return melhor[1] if melhor else quebrar(texto, f, largura)


def legendas(cenas):
    """Divide cada frase em blocos de até duas linhas, com tempo proporcional ao texto."""
    f = fonte(40, 600)
    larg = 1300
    blocos = []
    for c in cenas:
        for fr in c["frases"]:
            grupos = [equilibrar(p, f, larg) for p in partes_legenda(fr["texto"], f, larg)]
            total = sum(len(" ".join(g)) for g in grupos)
            t = fr["inicio"]
            dur = fr["fim"] - fr["inicio"]
            for g in grupos:
                parte = len(" ".join(g)) / total
                blocos.append({"inicio": t, "fim": t + dur * parte, "linhas": g})
                t += dur * parte
    # Cada bloco fica até o próximo começar (no máximo 0,6 s depois da fala).
    for i, b in enumerate(blocos):
        prox = blocos[i + 1]["inicio"] if i + 1 < len(blocos) else b["fim"] + 1
        b["fim_tela"] = min(prox - 0.05, b["fim"] + 0.6)
    return blocos


def hms(t, sep=","):
    h, r = divmod(t, 3600)
    m, s = divmod(r, 60)
    return f"{int(h):02d}:{int(m):02d}:{int(s):02d}{sep}{int(round((s % 1) * 1000)) % 1000:03d}"


def gravar_legendas(blocos, base):
    with open(base + ".srt", "w", encoding="utf8") as f:
        for i, b in enumerate(blocos, 1):
            f.write(f"{i}\n{hms(b['inicio'])} --> {hms(b['fim_tela'])}\n" + "\n".join(b["linhas"]) + "\n\n")
    with open(base + ".vtt", "w", encoding="utf8") as f:
        f.write("WEBVTT\n\n")
        for b in blocos:
            f.write(f"{hms(b['inicio'], '.')} --> {hms(b['fim_tela'], '.')}\n" + "\n".join(b["linhas"]) + "\n\n")


# ---------------------------------------------------------------- desenho
class Pintor:
    def __init__(self, rot, cenas, tomadas, blocos):
        self.rot, self.cenas, self.tomadas, self.blocos = rot, cenas, tomadas, blocos
        self.imgs = {}
        self.cache = {}
        icone = Image.open(os.path.join(RAIZ, "icone.png")).convert("RGBA")
        self.icone = icone.resize((300, 300), Image.LANCZOS)
        self.icone_p = icone.resize((150, 150), Image.LANCZOS)
        # Máscara de cantos arredondados e sombra da janela.
        m = Image.new("L", (FW, FH), 0)
        ImageDraw.Draw(m).rounded_rectangle((0, 0, FW - 1, FH - 1), 18, fill=255)
        self.mascara = m
        s = Image.new("RGBA", (W, H), (0, 0, 0, 0))
        ImageDraw.Draw(s).rounded_rectangle((FX, FY + 14, FX + FW, FY + FH + 14), 22, fill=(2, 6, 23, 150))
        self.sombra = s.filter(ImageFilter.GaussianBlur(22))
        borda = Image.new("RGBA", (W, H), (0, 0, 0, 0))
        ImageDraw.Draw(borda).rounded_rectangle((FX - 1, FY - 1, FX + FW, FY + FH), 19, outline=(255, 255, 255, 90), width=2)
        self.borda = borda
        self.numeros = {c: i + 1 for i, c in enumerate(TITULOS_ORDEM)}

    def rotulo(self, v):
        """Textos da tela vêm de "rotulos" no roteiro do idioma ("@chave")."""
        return self.rot["rotulos"][v[1:]] if isinstance(v, str) and v.startswith("@") else v

    # -- recursos com cache
    def img(self, nome):
        if nome not in self.imgs:
            pasta = os.path.join(AQUI, "cap") if self.rot["idioma"] == "pt-BR" else os.path.join(AQUI, "cap", self.rot["idioma"])
            self.imgs[nome] = Image.open(os.path.join(pasta, nome + ".png")).convert("RGB")
        return self.imgs[nome]

    def guardado(self, chave, f):
        if chave not in self.cache:
            self.cache[chave] = f()
        return self.cache[chave]

    # -- fundo animado
    def fundo(self, t):
        w, h = 240, 135
        y, x = np.mgrid[0:h, 0:w].astype(np.float32)
        u = (x / w * 0.65 + y / h * 0.35)
        c1 = np.array([10, 24, 74], np.float32)
        c2 = np.array(AZUL, np.float32)
        c3 = np.array(CIANO, np.float32)
        base = np.where(u[..., None] < 0.55, c1 + (c2 - c1) * (u[..., None] / 0.55), c2 + (c3 - c2) * ((u[..., None] - 0.55) / 0.45))
        for (bx, by, r, cor, vel, fase) in ((0.2, 0.3, 0.35, (56, 189, 248), 0.13, 0.0), (0.8, 0.75, 0.4, (129, 140, 248), 0.09, 2.0), (0.55, 0.1, 0.25, (45, 212, 191), 0.11, 4.0)):
            cx = (bx + 0.08 * math.sin(t * vel + fase)) * w
            cy = (by + 0.08 * math.cos(t * vel * 1.3 + fase)) * h
            d2 = ((x - cx) ** 2 + (y - cy) ** 2) / (r * w) ** 2
            a = np.exp(-d2 * 2.2)[..., None] * 0.45
            base = base * (1 - a) + np.array(cor, np.float32) * a
        im = Image.fromarray(np.clip(base, 0, 255).astype(np.uint8)).resize((W, H), Image.BICUBIC)
        return im.convert("RGBA")

    # -- câmera
    def caixa(self, cam):
        cx, cy, z = cam
        vw = IW / z
        vh = min(IH, vw * FH / FW)
        cx = min(max(cx, vw / 2), IW - vw / 2)
        cy = min(max(cy, vh / 2), IH - vh / 2)
        return (cx - vw / 2, cy - vh / 2, cx + vw / 2, cy + vh / 2)

    def cam_em(self, s, f):
        cams = s["cam"]
        a, b = cams[0], cams[-1]
        k = suave3(f)
        return tuple(a[i] + (b[i] - a[i]) * k for i in range(3))

    def para_tela(self, caixa, x, y):
        x0, y0, x1, y1 = caixa
        return FX + (x - x0) / (x1 - x0) * FW, FY + (y - y0) / (y1 - y0) * FH

    def conteudo(self, s, t, de=None, k=1.0):
        dur = s["fim"] - s["inicio"]
        f = min(1.0, max(0.0, (t - s["inicio"]) / max(0.001, dur)))
        cam = self.cam_em(s, f)
        if de is not None:
            cam = tuple(de[i] + (cam[i] - de[i]) * k for i in range(3))
        cx = self.caixa(cam)
        im = self.img(s["img"]).resize((FW, FH), Image.BICUBIC, box=cx).convert("RGBA")
        camada = Image.new("RGBA", (FW, FH), (0, 0, 0, 0))
        self.extras(camada, s, f, t, cx)
        im.alpha_composite(camada)
        return im

    def extras(self, camada, s, f, t, cx):
        d = ImageDraw.Draw(camada)
        dur = s["fim"] - s["inicio"]
        loc = lambda x, y: (lambda p: (p[0] - FX, p[1] - FY))(self.para_tela(cx, x, y))
        # Destaques: moldura âmbar que aparece e pulsa de leve.
        for (r, f0, f1) in s.get("destaques", []):
            if not (f0 <= f <= f1 + 0.02):
                continue
            a = suave((f - f0) * dur / 0.35)
            x0, y0 = loc(r[0], r[1])
            x1, y1 = loc(r[2], r[3])
            pul = 1 + 0.03 * math.sin(t * 5)
            m = 10 * pul + (1 - a) * 30
            caixa = (x0 - m, y0 - m, x1 + m, y1 + m)
            brilho = Image.new("RGBA", camada.size, (0, 0, 0, 0))
            ImageDraw.Draw(brilho).rounded_rectangle(caixa, 14, outline=AMBAR + (int(120 * a),), width=12)
            camada.alpha_composite(brilho.filter(ImageFilter.GaussianBlur(8)))
            d.rounded_rectangle(caixa, 14, outline=AMBAR + (int(255 * a),), width=5)
        # Selo de confirmação.
        if "selo" in s:
            texto, (x, y), f0 = s["selo"]
            texto = self.rotulo(texto)
            if f >= f0:
                k = (f - f0) * dur / 0.45
                im = self.guardado(("selo", texto), lambda: pilula(texto, 34, VERDE + (255,), icone="ok"))
                px, py = loc(x, y)
                colar(camada, im, px, py - 40, alfa=suave(k * 2), escala=0.6 + 0.4 * mola(k))
        # Fichas (lista que aparece uma a uma), em coordenadas da janela.
        if "fichas" in s:
            itens, (x, y), f0 = s["fichas"]
            itens = self.rotulo(itens)
            for i, item in enumerate(itens):
                ti = (f - f0) * dur - i * 0.32
                if ti <= 0:
                    continue
                k = ti / 0.4
                im = self.guardado(("ficha", item), lambda item=item: pilula(item, 32, (255, 255, 255, 245), AZUL, peso=700))
                colar(camada, im, x * FW / IW + (1 - mola(k)) * 60, y * FH / IH + i * 82, alfa=suave(k * 1.5))
        # Cursor com clique.
        if "cursor" in s:
            pts = s["cursor"]
            for i in range(len(pts) - 1):
                if pts[i][0] <= f <= pts[i + 1][0]:
                    k = suave3((f - pts[i][0]) / max(1e-6, pts[i + 1][0] - pts[i][0]))
                    x = pts[i][1] + (pts[i + 1][1] - pts[i][1]) * k
                    y = pts[i][2] + (pts[i + 1][2] - pts[i][2]) * k
                    break
            else:
                x, y = pts[-1][1], pts[-1][2]
            for p in pts:
                if len(p) > 3 and p[3] == "clique":
                    dt = (f - p[0]) * dur
                    if 0 <= dt <= 0.6:
                        cx0, cy0 = loc(p[1], p[2])
                        r = 14 + dt * 90
                        d.ellipse((cx0 - r, cy0 - r, cx0 + r, cy0 + r), outline=AZUL + (int(255 * (1 - dt / 0.6)),), width=5)
            px, py = loc(x, y)
            self.cursor(camada, px, py)

    def cursor(self, camada, x, y):
        e = 1.35
        pts = [(0, 0), (0, 26), (6.5, 20), (11, 30), (15, 28.5), (10.5, 18.5), (19, 18.5)]
        pts = [(x + px * e, y + py * e) for px, py in pts]
        sombra = Image.new("RGBA", camada.size, (0, 0, 0, 0))
        ImageDraw.Draw(sombra).polygon([(a + 3, b + 4) for a, b in pts], fill=(0, 0, 0, 90))
        camada.alpha_composite(sombra.filter(ImageFilter.GaussianBlur(3)))
        d = ImageDraw.Draw(camada)
        d.polygon(pts, fill=(255, 255, 255, 255), outline=(17, 24, 39, 255), width=2)

    # -- cartões
    def cartao_urgente(self, base, t, s):
        dt = t - s["inicio"]
        c = self.cenas[0]
        respira = c["frases"][1]["inicio"]
        doc = self.guardado("doc", self.desenhar_doc)
        flut = math.sin(dt * 2.2) * 8
        tremor = 0 if t >= respira else math.sin(dt * 40) * 3 * suave((dt - 1.2) * 2)
        colar(base, doc, W / 2 + tremor, H / 2 - 30 + flut, alfa=suave(dt * 2), escala=0.85 + 0.15 * mola(dt * 1.6))
        if dt > 0.9:
            k = (dt - 0.9) / 0.35
            a = 1 - suave((t - respira) * 2.5) if t >= respira else 1
            nota = self.guardado("nota", lambda: pilula(self.rotulo("@urgente"), 54, (220, 38, 38, 255), peso=800, px=34, py=18, raio=14))
            nota = nota.rotate(-8, expand=True, resample=Image.BICUBIC)
            colar(base, nota, W / 2 + 190, H / 2 - 230 + flut, alfa=a * suave(k * 3), escala=1.6 - 0.6 * mola(k))
        if t >= respira:
            k = (t - respira) / 0.6
            ok = self.guardado("respira", lambda: pilula(self.rotulo("@respira"), 54, (255, 255, 255, 250), VERDE, peso=800, px=36, py=18, icone="ok"))
            colar(base, ok, W / 2, H / 2 + 300, alfa=suave(k * 1.5), escala=0.7 + 0.3 * mola(k))

    def desenhar_doc(self):
        im = Image.new("RGBA", (420, 520), (0, 0, 0, 0))
        sombra = Image.new("RGBA", im.size, (0, 0, 0, 0))
        ImageDraw.Draw(sombra).rounded_rectangle((40, 50, 380, 500), 26, fill=(0, 0, 0, 110))
        im.alpha_composite(sombra.filter(ImageFilter.GaussianBlur(14)))
        d = ImageDraw.Draw(im)
        d.rounded_rectangle((30, 30, 370, 480), 26, fill=(255, 255, 255, 255))
        d.polygon([(290, 30), (370, 110), (290, 110)], fill=(203, 213, 225, 255))
        d.rounded_rectangle((70, 80, 210, 130), 10, fill=(220, 38, 38, 255))
        f = fonte(34, 800)
        d.text((92, 84), "PDF", font=f, fill=(255, 255, 255))
        for i, w in enumerate((260, 230, 250, 180, 240, 200, 120)):
            d.rounded_rectangle((70, 170 + i * 40, 70 + w, 186 + i * 40), 8, fill=(203, 213, 225, 255))
        return im

    def cartao_logo(self, base, t, s):
        dt = t - s["inicio"]
        saida = 1 - suave((t - s["fim"] + 0.3) / 0.5)
        if saida <= 0:
            return
        colar(base, self.icone, W / 2, 330, alfa=suave(dt * 3) * saida, escala=0.5 + 0.5 * mola(dt * 1.8))
        tit = self.guardado("tit", lambda: self.texto(self.rot["titulo"], 72, 800))
        colar(base, tit, W / 2, 560 + (1 - suave((dt - 0.3) * 2.5)) * 30, alfa=suave((dt - 0.3) * 2.5) * saida)
        selos = self.rotulo("@selos")
        ims = [self.guardado(("selo-a", x), lambda x=x: pilula(x, 34, (255, 255, 255, 235), AZUL, peso=700)) for x in selos]
        larg = sum(i.width for i in ims) + 20 * (len(ims) - 1)
        x = W / 2 - larg / 2
        for i, im in enumerate(ims):
            k = (dt - 1.0 - i * 0.45) / 0.4
            colar(base, im, x + im.width / 2, 690, alfa=suave(k * 1.5) * saida, escala=0.7 + 0.3 * mola(k))
            x += im.width + 20

    def cartao_fim(self, base, t, s):
        dt = t - s["inicio"]
        colar(base, self.icone, W / 2, 300, alfa=suave(dt * 3), escala=0.5 + 0.5 * mola(dt * 1.8))
        tit = self.guardado("tit", lambda: self.texto(self.rot["titulo"], 72, 800))
        colar(base, tit, W / 2, 520, alfa=suave((dt - 0.3) * 2.5))
        c = self.cenas[-1]
        t1 = c["frases"][1]["inicio"]
        slogan = self.guardado("slogan", lambda: self.texto(self.rot["slogan"], 46, 500, (224, 242, 254)))
        colar(base, slogan, W / 2, 610, alfa=suave((t - t1) * 2.5))
        t2 = c["frases"][2]["inicio"]
        site = self.guardado("site", lambda: pilula(self.rot["site"], 40, (255, 255, 255, 250), AZUL, peso=700, px=36, py=18))
        k = (t - t2) / 0.5
        colar(base, site, W / 2, 740, alfa=suave(k * 1.5), escala=0.7 + 0.3 * mola(k))
        aviso = self.guardado("aviso", lambda: self.texto(self.rot["aviso_voz"], 24, 500, (191, 219, 254)))
        colar(base, aviso, W / 2, 1040, alfa=0.9 * suave(dt))

    def texto(self, txt, tam, peso, cor=(255, 255, 255)):
        f = fonte(tam, peso)
        b = f.getbbox(txt)
        im = Image.new("RGBA", (b[2] - b[0] + 40, b[3] - b[1] + 40), (0, 0, 0, 0))
        sombra = Image.new("RGBA", im.size, (0, 0, 0, 0))
        ImageDraw.Draw(sombra).text((20 - b[0] + 2, 20 - b[1] + 4), txt, font=f, fill=(2, 6, 23, 140))
        im.alpha_composite(sombra.filter(ImageFilter.GaussianBlur(5)))
        ImageDraw.Draw(im).text((20 - b[0], 20 - b[1]), txt, font=f, fill=cor)
        return im

    # -- títulos das cenas
    def titulos(self, base, t):
        for c in self.cenas:
            if not c["titulo"] or not (c["inicio"] - 0.5 <= t <= c["fim"]):
                continue
            n = self.numeros[c["id"]]
            dt = t - (c["inicio"] - 0.35)
            grande = self.guardado(("tg", c["id"]), lambda c=c, n=n: self.titulo_grande(n, c["titulo"]))
            if dt < 1.9:
                a = suave(dt / 0.3) * (1 - suave((dt - 1.45) / 0.4))
                veu = Image.new("RGBA", (W, H), (8, 20, 60, int(110 * a)))
                base.alpha_composite(veu)
                colar(base, grande, W / 2, H / 2 - 40, alfa=a, escala=0.85 + 0.15 * mola(dt / 0.5) + 0.04 * suave((dt - 1.45) / 0.4))
            if dt > 1.5:
                k = (dt - 1.5) / 0.45
                sai = 1 - suave((t - (c["fim"] - 0.45)) / 0.35)
                peq = self.guardado(("tp", c["id"]), lambda c=c, n=n: pilula(f"{n}/8  ·  {c['titulo']}", 30, AZUL + (245,), peso=700, px=26, py=12))
                colar(base, peq, FX - 12 + peq.width / 2 - (1 - mola(k)) * 40, FY / 2, alfa=suave(k * 1.5) * sai)

    def titulo_grande(self, n, titulo):
        f = fonte(76, 800)
        fn = fonte(34, 700)
        b = f.getbbox(titulo)
        tw = b[2] - b[0]
        w, h = max(tw, 260) + 140, 230
        im = Image.new("RGBA", (w + 60, h + 60), (0, 0, 0, 0))
        sombra = Image.new("RGBA", im.size, (0, 0, 0, 0))
        ImageDraw.Draw(sombra).rounded_rectangle((30, 40, 30 + w, 40 + h), 34, fill=(2, 6, 23, 120))
        im.alpha_composite(sombra.filter(ImageFilter.GaussianBlur(16)))
        d = ImageDraw.Draw(im)
        d.rounded_rectangle((30, 30, 30 + w, 30 + h), 34, fill=(255, 255, 255, 250))
        rot = self.rotulo("@de").format(n=n)
        rb = fn.getbbox(rot)
        d.rounded_rectangle((30 + w / 2 - (rb[2] + 40) / 2, 60, 30 + w / 2 + (rb[2] + 40) / 2, 112), 26, fill=AZUL + (255,))
        d.text((30 + w / 2 - rb[2] / 2, 64), rot, font=fn, fill=(255, 255, 255))
        d.text((30 + w / 2 - tw / 2 - b[0], 140 - b[1]), titulo, font=f, fill=(15, 23, 42))
        return im

    # -- legendas
    def legenda(self, base, t):
        for i, b in enumerate(self.blocos):
            if b["inicio"] - 0.05 <= t <= b["fim_tela"]:
                im = self.guardado(("leg", i), lambda b=b: self.caixa_legenda(b["linhas"]))
                a = suave((t - b["inicio"] + 0.05) / 0.12) * (1 - suave((t - b["fim_tela"] + 0.1) / 0.1))
                colar(base, im, W / 2, H - 22 - im.height / 2, alfa=a)

    def caixa_legenda(self, linhas):
        f = fonte(40, 600)
        alt = 54
        larg = int(max(f.getlength(l) for l in linhas)) + 56
        h = alt * len(linhas) + 26
        im = Image.new("RGBA", (larg, h), (0, 0, 0, 0))
        d = ImageDraw.Draw(im)
        d.rounded_rectangle((0, 0, larg - 1, h - 1), 16, fill=(15, 23, 42, 205))
        for i, l in enumerate(linhas):
            lw = f.getlength(l)
            d.text(((larg - lw) / 2, 12 + i * alt), l, font=f, fill=(255, 255, 255))
        return im

    # -- quadro
    def quadro(self, t):
        base = self.fundo(t)
        for s in self.tomadas:
            if "tipo" in s and s["inicio"] <= t <= s["fim"] + 0.4:
                camada = Image.new("RGBA", (W, H), (0, 0, 0, 0))
                getattr(self, s["tipo"])(camada, t, s)
                if s["tipo"] != "cartao_fim":
                    a = 1 - suave((t - s["fim"]) / 0.4)
                    camada.putalpha(camada.getchannel("A").point(lambda v, a=a: int(v * a)))
                base.alpha_composite(camada)
        janelas = [s for s in self.tomadas if "img" in s]
        primeiro, ultimo = janelas[0]["inicio"], janelas[-1]["fim"]
        if primeiro <= t <= ultimo + 0.6:
            # Tomada atual; a anterior se funde nela (imagem diferente) ou a câmera
            # desliza até o novo enquadramento (mesma imagem).
            i = max(k for k, s in enumerate(janelas) if s["inicio"] <= t or k == 0)
            s = janelas[i]
            ant = janelas[i - 1] if i > 0 and abs(janelas[i - 1]["fim"] - s["inicio"]) < 0.01 else None
            dt = t - s["inicio"]
            if ant and ant["img"] == s["img"] and dt < 0.8:
                janela = self.conteudo(s, t, de=self.cam_em(ant, 1.0), k=suave3(dt / 0.8))
            else:
                janela = self.conteudo(s, t)
                if ant and dt < 0.5:
                    janela = Image.blend(self.conteudo(ant, t), janela, suave(dt / 0.5))
            entrada = suave((t - primeiro) / 0.8)
            saida = 1 - suave((t - ultimo) / 0.6)
            if True:
                vis = min(entrada, saida)
                desloc = (1 - entrada) * 120
                j = Image.new("RGBA", (W, H), (0, 0, 0, 0))
                janela.putalpha(self.mascara)
                j.alpha_composite(self.sombra)
                j.alpha_composite(janela, (FX, FY))
                j.alpha_composite(self.borda)
                if desloc:
                    j = j.transform(j.size, Image.AFFINE, (1, 0, 0, 0, 1, -desloc), resample=Image.BILINEAR)
                if vis < 1:
                    j.putalpha(j.getchannel("A").point(lambda v: int(v * vis)))
                base.alpha_composite(j)
        self.titulos(base, t)
        self.legenda(base, t)
        return base.convert("RGB")


# ---------------------------------------------------------------- render
CONTEXTO = {}


def iniciar(idioma, embutir=True):
    rot, cenas, tomadas, audio, total = montar_linha(idioma)
    blocos = legendas(cenas)
    CONTEXTO["pintor"] = Pintor(rot, cenas, tomadas, blocos if embutir else [])


def render_trecho(args):
    idioma, embutir, q0, q1, destino = args
    if "pintor" not in CONTEXTO:
        iniciar(idioma, embutir)
    p = CONTEXTO["pintor"]
    cmd = [FFMPEG, "-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", f"{W}x{H}", "-r", str(FPS), "-i", "-",
           "-c:v", "libx264", "-preset", "medium", "-crf", "16", "-pix_fmt", "yuv420p", destino]
    pr = subprocess.Popen(cmd, stdin=subprocess.PIPE)
    for q in range(q0, q1):
        pr.stdin.write(p.quadro(q / FPS).tobytes())
    pr.stdin.close()
    pr.wait()
    return destino


def mixar(audio, total, destino):
    n = int(total * TAXA)
    voz = np.zeros(n, np.float32)
    for t, a in audio:
        i = int(t * TAXA)
        voz[i:i + len(a)] += a[: max(0, min(len(a), n - i))]
    voz *= 0.89 / (np.max(np.abs(voz)) + 1e-9)
    mus = musica.gerar(total)
    # Abaixa a música enquanto há fala (ataque 0,15 s, retorno 0,5 s).
    presenca = np.zeros(n, np.float32)
    for t, a in audio:
        i0, i1 = int((t - 0.15) * TAXA), int((t + len(a) / TAXA + 0.35) * TAXA)
        presenca[max(0, i0):min(n, i1)] = 1
    passo = 480
    blocos = presenca[: n // passo * passo].reshape(-1, passo).max(axis=1)
    env = np.empty_like(blocos)
    acc = 0.0
    for i, v in enumerate(blocos):
        k = 0.25 if v > acc else 0.03
        acc += (v - acc) * k
        env[i] = acc
    env = np.repeat(env, passo)
    env = np.concatenate([env, np.full(n - len(env), env[-1] if len(env) else 0)])
    ganho = 0.26 - 0.19 * env
    mix = voz + mus[:n] * ganho
    mix /= max(1.0, np.max(np.abs(mix)) / 0.97)
    with wave.open(destino, "wb") as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(TAXA)
        w.writeframes((mix * 32767).astype("<i2").tobytes())


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("idioma", nargs="?", default="pt-BR")
    ap.add_argument("--previa", type=float, nargs="*")
    ap.add_argument("--processos", type=int, default=6)
    # Para o site: a legenda vai só no .vtt, e o visitante a liga ou desliga no player.
    ap.add_argument("--sem-legendas", action="store_true", help="não desenha as legendas na imagem")
    a = ap.parse_args()
    embutir = not a.sem_legendas
    rot, cenas, tomadas, audio, total = montar_linha(a.idioma)
    blocos = legendas(cenas)
    saida = os.path.join(AQUI, "saida", a.idioma, *([] if embutir else ["site"]))
    os.makedirs(saida, exist_ok=True)
    if a.previa is not None:
        p = Pintor(rot, cenas, tomadas, blocos if embutir else [])
        for t in a.previa:
            p.quadro(t).save(os.path.join(saida, f"previa-{t:06.2f}.png"))
        print("total", round(total, 1), "s")
        return
    nome = f"apresentacao-{a.idioma}"
    gravar_legendas(blocos, os.path.join(saida, nome))
    json.dump({"total": total, "cenas": cenas}, open(os.path.join(saida, "linha.json"), "w", encoding="utf8"), ensure_ascii=False, indent=1)
    mixar(audio, total, os.path.join(saida, "audio.wav"))
    nq = int(total * FPS)
    partes = []
    passo = math.ceil(nq / a.processos)
    tarefas = [(a.idioma, embutir, i, min(nq, i + passo), os.path.join(saida, f"parte{k:02d}.mp4")) for k, i in enumerate(range(0, nq, passo))]
    with ProcessPoolExecutor(a.processos) as ex:
        for d in ex.map(render_trecho, tarefas):
            partes.append(d)
            print("pronto", os.path.basename(d), flush=True)
    lista = os.path.join(saida, "partes.txt")
    open(lista, "w").write("".join(f"file '{os.path.basename(d)}'\n" for d in partes))
    video = os.path.join(saida, nome + ".mp4")
    subprocess.run([FFMPEG, "-y", "-loglevel", "error", "-f", "concat", "-safe", "0", "-i", lista, "-i", os.path.join(saida, "audio.wav"),
                    "-c:v", "libx264", "-preset", "slow", "-crf", "21", "-pix_fmt", "yuv420p", "-profile:v", "high", "-level", "4.1",
                    "-af", "loudnorm=I=-16:TP=-1.5:LRA=11", "-c:a", "aac", "-b:a", "160k", "-ar", "48000",
                    "-movflags", "+faststart", "-metadata", f"title={rot['titulo']}", "-metadata:s:a:0", f"language={a.idioma[:2]}", video], check=True)
    # Capa (poster) para a página: o cartão com o logotipo.
    t_logo = cenas[0]["frases"][2]["inicio"] + 2.6
    Pintor(rot, cenas, tomadas, blocos if embutir else []).quadro(t_logo).save(os.path.join(saida, nome + ".jpg"), quality=88)
    for d in partes:
        os.remove(d)
    os.remove(lista)
    print(video, round(total, 1), "s")


if __name__ == "__main__":
    main()
