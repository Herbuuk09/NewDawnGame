"""Oyunun logosundan butun boylari uretir (Pillow ister).

    python tools/logo.py siyah_zeminli.png    logo.png'yi bastan uretir: siyah saydam olur
    python tools/logo.py                      yalnizca ikonlari assets/logo.png'den yeniler

Cikanlar (assets/): logo.png, icon.png (1024 kare), icon.ico ve pencerenin ham
RGBA ikonlari.
"""
import sys
from pathlib import Path

from PIL import Image, ImageChops

ASSETS = Path(__file__).resolve().parent.parent / "assets"
# Bundan karanligi zemin, bundan parlagi butunuyle dolu sayilir
KARANLIK, PARLAK = 14, 214
# Kucuk ikonda butun logo okunmaz: yalnizca gunes ve isinlarin govdesi kalir
GUNES = (0.5, 0.391)  # merkezi, logonun enine ve boyuna oranla
YARICAP = {16: 0.22, 24: 0.24, 32: 0.27, 48: 0.32, 64: 0.33}  # boya oranla


def siyahi_sil(resim):
    """Siyah zemine boyanmis rengi geri alir: renk / parlaklik, parlaklik saydamlik olur"""
    renkli = resim.convert("RGB")
    en_parlak = ImageChops.lighter(ImageChops.lighter(*renkli.split()[:2]), renkli.split()[2])
    sonuc = Image.new("RGBA", renkli.size)
    piksel = []
    ham = renkli.tobytes()
    for i, p in enumerate(en_parlak.tobytes()):
        r, g, b = ham[i * 3:i * 3 + 3]
        a = min(max((p - KARANLIK) / (PARLAK - KARANLIK), 0.0), 1.0)
        k = 1.0 / max(p / PARLAK, 0.25) if p < PARLAK else 1.0
        # Kenarin rengi zeminle karismis olsa da altin kalsin
        piksel.append((min(int(r * k), 255), min(int(g * k), 255), min(int(b * k), 255), round(a * 255)) if a > 0 else (240, 165, 8, 0))
    sonuc.putdata(piksel)
    x0, y0, x1, y1 = sonuc.getchannel("A").point(lambda v: 255 if v > 20 else 0).getbbox()
    return sonuc.crop((x0 - 4, y0 - 4, x1 + 4, y1 + 4))


def kucult(resim, boy):
    """Saydam kenarlar kararmadan kucultur (renk saydamlikla carpilarak)"""
    return resim.convert("RGBa").resize((boy, boy), Image.LANCZOS).convert("RGBA")


def kare(logo, pay=0.02):
    """Butun logo, saydam karenin ortasinda"""
    kenar = round(max(logo.size) * (1 + 2 * pay))
    k = Image.new("RGBA", (kenar, kenar), (240, 165, 8, 0))
    k.paste(logo, ((kenar - logo.width) // 2, (kenar - logo.height) // 2))
    return k


def ikon(logo, boy):
    if boy > 64:
        return kucult(kare(logo), boy)
    x, y, r = GUNES[0] * logo.width, GUNES[1] * logo.height, YARICAP[boy] * logo.height
    k = kucult(logo.crop(tuple(round(v) for v in (x - r, y - r, x + r, y + r))), boy)
    # Ince isinlar kuculurken silinir: dolgunlastirilir
    k.putalpha(k.getchannel("A").point(lambda v: min(round((v / 255) ** 0.7 * 255 * 1.1), 255)))
    return k


def main():
    if len(sys.argv) > 1:
        siyahi_sil(Image.open(sys.argv[1])).save(ASSETS / "logo.png", optimize=True)
    logo = Image.open(ASSETS / "logo.png").convert("RGBA")
    kucult(kare(logo), 1024).save(ASSETS / "icon.png", optimize=True)
    boylar = [256, 128, 64, 48, 32, 24, 16]
    resimler = [ikon(logo, b) for b in boylar]
    resimler[0].save(ASSETS / "icon.ico", sizes=[(b, b) for b in boylar], append_images=resimler[1:])
    for b in (16, 32, 64):
        (ASSETS / f"icon_{b}.rgba").write_bytes(ikon(logo, b).tobytes())


if __name__ == "__main__":
    main()
