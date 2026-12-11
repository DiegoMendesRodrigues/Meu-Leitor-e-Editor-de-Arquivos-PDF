# SPDX-License-Identifier: GPL-3.0-or-later
# Gera o "Relatório de atividades 2026" do vídeo de apresentação com o ReportLab:
# uma linha de texto por objeto, para a cena de edição ficar legível.
# Uso: python gerar_relatorio.py [idioma]  (textos em textos_docs.py)
import io
import os
import sys

import numpy as np
from PIL import Image, ImageDraw, ImageFont
from reportlab.lib.colors import HexColor, white
from reportlab.lib.pagesizes import A4
from reportlab.lib.utils import ImageReader
from reportlab.pdfbase import pdfmetrics
from reportlab.pdfbase.ttfonts import TTFont
from reportlab.pdfgen import canvas

from textos_docs import DOCS

AQUI = os.path.dirname(os.path.abspath(__file__))
FONTES = os.path.join(AQUI, "../../src-tauri/fontes")
pdfmetrics.registerFont(TTFont("Lato", os.path.join(FONTES, "Lato-Regular.ttf")))
pdfmetrics.registerFont(TTFont("Lato-Bold", os.path.join(FONTES, "Lato-Bold.ttf")))

W, H = A4
AZUL = HexColor("#1d4ed8")
TEXTO = HexColor("#1f2937")
CINZA = HexColor("#6b7280")
BORDA = HexColor("#cbd5e1")
M = 56  # margem


def quebrar(texto, fonte, tam, largura):
    linhas, atual = [], ""
    for p in texto.split():
        t = (atual + " " + p).strip()
        if pdfmetrics.stringWidth(t, fonte, tam) <= largura:
            atual = t
        else:
            linhas.append(atual)
            atual = p
    return linhas + [atual]


class Doc:
    def __init__(self, caminho, tx):
        self.tx = tx
        self.c = canvas.Canvas(caminho, pagesize=A4)
        self.c.setTitle(tx["rel_titulo"])
        self.c.setAuthor(tx["org"])
        self.c.setSubject(tx["rel_assunto"])
        self.c.setCreator(tx["org"])
        self.n = 0
        self.y = H - M

    def pagina(self, rodape=True):
        if self.n:
            self.c.showPage()
        self.n += 1
        self.y = H - M
        if rodape and self.n > 1:
            self.c.setFont("Lato", 8.5)
            self.c.setFillColor(HexColor("#94a3b8"))
            self.c.drawString(M, 30, self.tx["rel_titulo"])
            self.c.drawRightString(W - M, 30, str(self.n))

    def titulo(self, t):
        self.y -= 18
        self.c.setFont("Lato-Bold", 16)
        self.c.setFillColor(AZUL)
        self.c.drawString(M, self.y, t)
        self.y -= 8
        self.c.setStrokeColor(HexColor("#dbeafe"))
        self.c.setLineWidth(2)
        self.c.line(M, self.y, W - M, self.y)
        self.y -= 22

    def par(self, t, tam=11.5, cor=TEXTO, fonte="Lato"):
        self.c.setFont(fonte, tam)
        self.c.setFillColor(cor)
        for linha in quebrar(t, fonte, tam, W - 2 * M):
            self.c.drawString(M, self.y, linha)
            self.y -= tam * 1.55
        self.y -= 8

    def tabela(self, linhas, larguras):
        alt = 24
        x0 = M
        for i, linha in enumerate(linhas):
            x = x0
            for j, cel in enumerate(linha):
                if i == 0:
                    self.c.setFillColor(HexColor("#eff6ff"))
                    self.c.rect(x, self.y - alt, larguras[j], alt, stroke=0, fill=1)
                self.c.setStrokeColor(BORDA)
                self.c.setLineWidth(0.8)
                self.c.rect(x, self.y - alt, larguras[j], alt, stroke=1, fill=0)
                self.c.setFillColor(TEXTO)
                self.c.setFont("Lato-Bold" if i == 0 else "Lato", 10.5)
                self.c.drawString(x + 8, self.y - alt + 8, cel)
                x += larguras[j]
            self.y -= alt
        self.y -= 18

    def destaque(self, t):
        linhas = quebrar(t, "Lato", 11, W - 2 * M - 28)
        alt = 16 * len(linhas) + 14
        self.c.setFillColor(HexColor("#f1f5f9"))
        self.c.rect(M, self.y - alt, W - 2 * M, alt, stroke=0, fill=1)
        self.c.setFillColor(HexColor("#3b82f6"))
        self.c.rect(M, self.y - alt, 4, alt, stroke=0, fill=1)
        self.c.setFillColor(TEXTO)
        self.c.setFont("Lato", 11)
        yy = self.y - 20
        for linha in linhas:
            self.c.drawString(M + 16, yy, linha)
            yy -= 16
        self.y -= alt + 16

    def salvar(self):
        self.c.save()


def foto(legenda):
    """Ilustração colorida (imagem de verdade no PDF, para a cena de edição de imagem)."""
    w, h = 1200, 440
    x = np.linspace(0, 1, w)[None, :, None]
    y = np.linspace(0, 1, h)[:, None, None]
    a = np.array([253, 230, 138]) * (1 - x) + np.array([196, 181, 253]) * x
    b = np.array([252, 165, 165])
    arr = a * (1 - 0.5 * y) + b * 0.5 * y
    im = Image.fromarray(arr.astype(np.uint8))
    d = ImageDraw.Draw(im)
    for i, (cx, cy, r, cor) in enumerate([(180, 300, 90, (59, 130, 246)), (420, 320, 70, (16, 185, 129)), (700, 290, 110, (244, 114, 182)), (980, 310, 80, (245, 158, 11))]):
        d.ellipse((cx - r, cy - r, cx + r, cy + r), fill=cor)
        d.ellipse((cx - r * 0.45, cy - r * 1.9, cx + r * 0.45, cy - r * 1.0), fill=cor)
    fonte = ImageFont.truetype(os.path.join(FONTES, "Lato-Bold.ttf"), 54)
    d.text((60, 50), legenda, font=fonte, fill=(124, 45, 18))
    buf = io.BytesIO()
    im.save(buf, "JPEG", quality=88)
    buf.seek(0)
    return ImageReader(buf)


def main(destino, tx):
    d = Doc(destino, tx)
    c = d.c
    # 1. Capa
    d.pagina(rodape=False)
    c.linearGradient(0, H, W, 0, (AZUL, HexColor("#0ea5e9")), extend=True)
    c.setFillColor(white)
    c.circle(M + 44, 520, 44, stroke=0, fill=1)
    c.setFillColor(AZUL)
    c.setFont("Lato-Bold", 36)
    c.drawCentredString(M + 44, 507, tx["sigla"])
    c.setFillColor(white)
    c.setFont("Lato-Bold", 38)
    c.drawString(M, 420, tx["capa"][0])
    c.drawString(M, 376, tx["capa"][1])
    c.setFont("Lato", 16)
    c.drawString(M, 330, tx["org"])
    c.setFont("Lato", 12)
    c.drawString(M, 304, tx["capa_local"])
    # 2. Apresentação
    d.pagina()
    d.titulo(tx["s1"])
    d.par(tx["p1"])
    d.par(tx["p2"])
    c.drawImage(foto(tx["foto"]), M, d.y - 175, width=W - 2 * M, height=175)
    d.y -= 175 + 26
    d.par(tx["p3"])
    # 3. Resultados
    d.pagina()
    d.titulo(tx["s2"])
    d.tabela(tx["tabela"], [220, 150, W - 2 * M - 370])
    base = d.y - 200
    for i, (v, cor, rot) in enumerate(zip((320, 610, 210, 100), ("#3b82f6", "#0ea5e9", "#8b5cf6", "#f59e0b"), tx["barras"])):
        x = M + 20 + i * 122
        alt = 180 * v / 610
        c.setFillColor(HexColor(cor))
        c.roundRect(x, base, 90, alt, 5, stroke=0, fill=1)
        c.setFillColor(white)
        c.setFont("Lato-Bold", 11)
        c.drawCentredString(x + 45, base + alt - 16, str(v))
        c.setFillColor(CINZA)
        c.setFont("Lato", 9.5)
        c.drawCentredString(x + 45, base - 16, rot)
    d.y = base - 46
    d.destaque(tx["nota2"])
    # 4. Finanças
    d.pagina()
    d.titulo(tx["s3"])
    d.par(tx["p4"])
    d.tabela(tx["fin"], [300, W - 2 * M - 300])
    d.titulo(tx["s3b"])
    d.par(tx["pessoa"] + tx["documento"] + ".")
    d.par(tx["conta"] + tx["dados_conta"] + ".")
    # 5. Próximos passos
    d.pagina()
    d.titulo(tx["s4"])
    d.par(tx["p5"])
    d.par(tx["p6"])
    d.destaque(tx["meta"])
    # 6. Agradecimentos
    d.pagina()
    d.titulo(tx["s5"])
    d.par(tx["p7"])
    d.y -= 60
    c.setStrokeColor(TEXTO)
    c.line(M, d.y, M + 200, d.y)
    d.y -= 18
    d.par(tx["assinatura"])
    d.salvar()


if __name__ == "__main__":
    idioma = sys.argv[1] if len(sys.argv) > 1 else "pt-BR"
    tx = DOCS[idioma]
    pasta = os.path.join(AQUI, "docs", idioma)
    os.makedirs(pasta, exist_ok=True)
    main(os.path.join(pasta, "relatorio.pdf"), tx)
    # A linha que a cena de edição corrige precisa ser a primeira do parágrafo.
    primeira = quebrar(tx["p2"], "Lato", 11.5, W - 2 * M)[0]
    print(idioma, "1ª linha:", primeira)
