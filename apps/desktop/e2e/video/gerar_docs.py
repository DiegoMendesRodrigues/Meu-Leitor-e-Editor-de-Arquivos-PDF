# SPDX-License-Identifier: GPL-3.0-or-later
# Gera os documentos de exemplo do vídeo: carta digitalizada (só imagem) e ficha com campos de formulário.
# Uso: python gerar_docs.py [idioma]  (textos em textos_docs.py)
import random, sys, os
from textos_docs import DOCS
from PIL import Image, ImageDraw, ImageFont, ImageFilter
import numpy as np
IDIOMA = sys.argv[1] if len(sys.argv) > 1 else "pt-BR"
TX = DOCS[IDIOMA]
aqui = os.path.join(os.path.dirname(os.path.abspath(__file__)), "docs", IDIOMA)
os.makedirs(aqui, exist_ok=True)
random.seed(27)
np.random.seed(27)
F = "C:/Windows/Fonts/"
# ---------- carta digitalizada ----------
W, H = 1654, 2339  # A4 a 200 dpi
img = Image.new("L", (W, H), 246)
d = ImageDraw.Draw(img)
fonte = ImageFont.truetype(F + "times.ttf", 40)
negrito = ImageFont.truetype(F + "timesbd.ttf", 46)
y = 180
d.text((160, y), TX["of_org"], font=negrito, fill=30); y += 70
d.text((160, y), TX["of_end"], font=fonte, fill=60); y += 140
d.text((160, y), TX["of_num"], font=negrito, fill=25); y += 90
d.text((160, y), TX["of_data"], font=fonte, fill=30); y += 110
d.text((160, y), TX["of_dest"], font=fonte, fill=30); y += 110
par = TX["of_corpo"]
for linha in par:
    d.text((160, y), linha, font=fonte, fill=random.randint(20, 45)); y += 58
y += 120
d.line((160, y, 760, y), fill=40, width=3); y += 16
d.text((160, y), TX["assinatura"], font=fonte, fill=30)
img = img.rotate(0.7, resample=Image.BICUBIC, fillcolor=246)
arr = np.array(img).astype(np.float32)
arr += np.random.normal(0, 7, arr.shape)
grad = np.linspace(0, 14, W)[None, :]
arr -= grad
img = Image.fromarray(np.clip(arr, 0, 255).astype(np.uint8)).filter(ImageFilter.GaussianBlur(0.6))
img.convert("RGB").save(os.path.join(aqui, "oficio-digitalizado.pdf"), resolution=200, quality=80)

# ---------- ficha com campos (AcroForm) ----------
def esc(s): return s.replace("\\", "\\\\").replace("(", "\\(").replace(")", "\\)")
def txt(x, y, s, tam=11, f="F1", cor="0.12 0.16 0.22"):
    return f"BT {cor} rg /{f} {tam} Tf {x} {y} Td ({esc(s)}) Tj ET\n"
campos = list(zip(["nome", "email", "telefone", "area", "disponibilidade"], TX["fi_campos"], [650, 590, 530, 470, 410]))
c = "0.11 0.31 0.85 rg 0 762 595 80 re f\n"
c += txt(50, 800, TX["fi_titulo"], 22, "F2", "1 1 1")
c += txt(50, 778, TX["fi_sub"], 11, "F1", "0.86 0.92 1")
c += txt(50, 715, TX["fi_intro"], 10, "F1", "0.39 0.45 0.55")
for nome, rot, y in campos:
    c += txt(50, y + 30, rot, 10, "F2", "0.2 0.25 0.33")
    c += f"0.8 0.84 0.88 RG 1 w 50 {y} 495 24 re S\n"
c += txt(50, 370, TX["fi_termo_tit"], 10, "F2", "0.2 0.25 0.33")
c += "0.8 0.84 0.88 RG 1 w 50 340 14 14 re S\n"
c += txt(72, 343, TX["fi_termo"], 10)
c += txt(50, 270, TX["fi_data"], 10, "F2", "0.2 0.25 0.33") + "0.8 0.84 0.88 RG 1 w 50 236 160 24 re S\n"
objs = []
def add(o): objs.append(o); return len(objs)
cat = add(None); pages = add(None)
f1 = add("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>")
f2 = add("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>")
cont = c.encode("cp1252")
stream = add(b"<< /Length %d >>\nstream\n" % len(cont) + cont + b"\nendstream")
page = len(objs) + 1
ids = []
widgets = []
for nome, rot, y in campos:
    widgets.append(f"<< /Type /Annot /Subtype /Widget /FT /Tx /T ({nome}) /TU ({esc(rot)}) /Rect [50 {y} 545 {y+24}] /F 4 /P {page} 0 R /DA (/Helv 11 Tf 0 g) /MK << >> >>")
widgets.append(f"<< /Type /Annot /Subtype /Widget /FT /Btn /T (termo) /TU ({esc(TX["fi_termo_tu"])}) /Rect [50 340 64 354] /F 4 /P {page} 0 R /DA (/ZaDb 0 Tf 0 g) /MK << /CA (4) >> /AS /Off /V /Off >>")
widgets.append(f"<< /Type /Annot /Subtype /Widget /FT /Tx /T (data) /TU ({esc(TX["fi_data"])}) /Rect [50 236 210 260] /F 4 /P {page} 0 R /DA (/Helv 11 Tf 0 g) /MK << >> >>")
pg = add(None)
for w in widgets: ids.append(add(w))
helv = add("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>")
zadb = add("<< /Type /Font /Subtype /Type1 /BaseFont /ZapfDingbats >>")
annots = " ".join(f"{i} 0 R" for i in ids)
objs[pg-1] = f"<< /Type /Page /Parent {pages} 0 R /MediaBox [0 0 595 842] /Resources << /Font << /F1 {f1} 0 R /F2 {f2} 0 R >> >> /Contents {stream} 0 R /Annots [{annots}] >>"
objs[pages-1] = f"<< /Type /Pages /Kids [{pg} 0 R] /Count 1 >>"
objs[cat-1] = f"<< /Type /Catalog /Pages {pages} 0 R /AcroForm << /Fields [{annots}] /NeedAppearances true /DA (/Helv 0 Tf 0 g) /DR << /Font << /Helv {helv} 0 R /ZaDb {zadb} 0 R >> >> >> /Lang ({IDIOMA}) >>"
out = bytearray(b"%PDF-1.7\n%\xe2\xe3\xcf\xd3\n"); offs = []
for i, o in enumerate(objs, 1):
    offs.append(len(out)); b = o if isinstance(o, bytes) else o.encode("cp1252")
    out += f"{i} 0 obj\n".encode() + b + b"\nendobj\n"
x = len(out)
out += f"xref\n0 {len(objs)+1}\n0000000000 65535 f \n".encode() + b"".join(f"{o:010d} 00000 n \n".encode() for o in offs)
out += f"trailer\n<< /Size {len(objs)+1} /Root {cat} 0 R >>\nstartxref\n{x}\n%%EOF\n".encode()
open(os.path.join(aqui, "ficha-voluntario.pdf"), "wb").write(out)
print("ok")
