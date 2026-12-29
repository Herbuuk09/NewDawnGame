"""Aclik simgeleri: karnini sivazlayan oyuncu (Pillow gerekir).

    python tools/doku/aclik.py assets/ui/hud_icons.png

Ust bilgi seridinin (32x32 simgeler) ilk besini korur, sonuna dort aclik hali
yazar: tok, normal, ac, cok ac. Cerceve otekilerle ayni.
"""
import sys

from PIL import Image

N, FIRST = 32, 5
OUTLINE = (24, 18, 20)
HAIR, HAIR2, HAIR3 = (122, 78, 42), (156, 104, 58), (88, 54, 30)
SKIN, SKIN2, SKIN3 = (236, 187, 146), (214, 160, 120), (250, 212, 176)
PALE = ((206, 196, 170), (178, 166, 142), (224, 216, 194))
COAT, COAT2, COAT3 = (88, 108, 62), (112, 134, 80), (62, 78, 44)
SHIRT, SHIRT2 = (232, 220, 188), (204, 188, 152)
SCARF, SCARF2 = (240, 120, 40), (200, 88, 28)
STRAP, GOLD, BROW, MOUTH, EYE = (116, 66, 34), (236, 190, 80), (78, 48, 28), (140, 62, 54), (44, 92, 56)
# Zemin: ust ve alt renk
SKY = [((70, 150, 92), (150, 212, 120)), ((62, 118, 168), (140, 196, 214)), ((186, 98, 40), (242, 178, 84)), ((96, 22, 34), (190, 62, 50))]


def figure(level):
    """Oyuncunun gobekten yukarisi, seffaf zeminde"""
    img = Image.new("RGBA", (N, N))

    def box(x, y, w, h, c):
        for j in range(y, y + h):
            for i in range(x, x + w):
                if 0 <= i < N and 0 <= j < N:
                    img.putpixel((i, j), c + (255,))

    skin, skin2, skin3 = PALE if level == 3 else (SKIN, SKIN2, SKIN3)
    # Govde, acik yakadan gorunen gomlek, atki
    box(8, 17, 16, 15, COAT)
    box(8, 17, 2, 15, COAT2)
    box(22, 17, 2, 15, COAT3)
    wide = 1 if level == 0 else 0
    box(13 - wide, 17, 6 + 2 * wide, 12, SHIRT)
    box(18 + wide, 17, 1, 12, SHIRT2)
    if level == 0:
        # Dolu gobek
        box(11, 21, 10, 7, SHIRT)
        box(20, 21, 1, 7, SHIRT2)
        box(11, 27, 10, 1, SHIRT2)
    box(8, 29, 16, 2, STRAP)
    box(14, 29, 4, 2, GOLD)
    # Kollar
    box(5, 18, 4, 7, COAT2)
    box(5, 18, 1, 7, COAT)
    box(23, 18, 4, 7, COAT)
    box(26, 18, 1, 7, COAT3)
    # Karni sivazlayan el
    box(6, 23, 7, 4, COAT2)
    box(6, 26, 7, 1, COAT3)
    box(12, 22, 6, 5, skin)
    box(12, 22, 6, 1, skin3)
    box(12, 26, 6, 1, skin2)
    box(17, 23, 1, 3, skin2)
    box(14, 24, 3, 1, skin2)
    if level >= 2:
        box(19, 25, 7, 4, COAT)
        box(19, 28, 7, 1, COAT3)
        box(15, 25, 5, 4, skin)
        box(15, 25, 5, 1, skin3)
        box(15, 28, 5, 1, skin2)
        box(16, 27, 3, 1, skin2)
    else:
        box(23, 25, 4, 7, COAT)
        box(26, 25, 1, 7, COAT3)
    # Kafa; actikca one duser
    y = (0, 0, 1, 2)[level]
    box(9, 15 + y, 14, 3, SCARF)
    box(9, 17 + y, 14, 1, SCARF2)
    box(10, 5 + y, 12, 11, skin)
    box(10, 14 + y, 12, 1, skin2)
    box(21, 7 + y, 1, 8, skin2)
    box(9, 3 + y, 14, 4, HAIR)
    box(11, 2 + y, 10, 1, HAIR2)
    box(10, 3 + y, 7, 1, HAIR2)
    box(9, 6 + y, 1, 5, HAIR)
    box(22, 5 + y, 1, 7, HAIR3)
    box(10, 7 + y, 3, 1, HAIR)
    box(15, 7 + y, 2, 1, HAIR)
    box(20, 7 + y, 2, 2, HAIR3)
    eye = 10 + y
    if level == 0:
        # Keyifli: gozler kapali, gulumsuyor
        for x in (11, 17):
            box(x, eye + 1, 1, 1, BROW)
            box(x + 1, eye, 2, 1, BROW)
            box(x + 3, eye + 1, 1, 1, BROW)
        box(13, 13, 1, 1, MOUTH)
        box(14, 14, 4, 1, MOUTH)
        box(18, 13, 1, 1, MOUTH)
        box(10, 12, 2, 1, (240, 140, 116))
        box(20, 12, 2, 1, (240, 140, 116))
    else:
        for x, white in ((12, 0), (18, 1)):
            box(x, eye, 2, 2, (250, 248, 240))
            box(x + (1 - white), eye, 1, 2, EYE)
        if level == 1:
            box(11, eye - 1, 3, 1, BROW)
            box(18, eye - 1, 3, 1, BROW)
            box(14, 14, 4, 1, MOUTH)
        else:
            # Kaslar ice dogru kalkik, agiz asagi
            box(11, eye, 1, 1, BROW)
            box(12, eye - 1, 2, 1, BROW)
            box(20, eye, 1, 1, BROW)
            box(18, eye - 1, 2, 1, BROW)
            box(14, 13 + y, 4, 1, MOUTH)
            box(13, 14 + y, 1, 1, MOUTH)
            box(18, 14 + y, 1, 1, MOUTH)
            if level == 3:
                box(14, 14 + y, 4, 1, (84, 28, 30))
                box(12, eye + 2, 2, 1, (150, 136, 120))
                box(18, eye + 2, 2, 1, (150, 136, 120))
    out = img.copy()
    for y in range(N):
        for x in range(N):
            near = ((x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1))
            if not img.getpixel((x, y))[3] and any(0 <= a < N and 0 <= b < N and img.getpixel((a, b))[3] for a, b in near):
                out.putpixel((x, y), OUTLINE + (255,))
    return out


def icon(frame, level):
    """`frame`: cercevesi alinacak hazir simge (gunduz)"""
    img = Image.new("RGBA", (N, N))
    top, low = SKY[level]
    man = figure(level)
    for y in range(N):
        # Otekiler gibi kademeli zemin
        t = int(y / N * 8) / 7
        for x in range(N):
            base = frame.getpixel((x, y))
            if base[3] == 0:
                continue
            edge = min(x, y, N - 1 - x, N - 1 - y)
            corner = min(x, N - 1 - x) + min(y, N - 1 - y)
            if edge < 1 or corner < 6:
                img.putpixel((x, y), base)
                continue
            c = man.getpixel((x, y))
            behind = not c[3]
            if behind:
                c = tuple(round(a + (b - a) * t) for a, b in zip(top, low))
            c = c[:3]
            if behind and (edge == 1 or corner == 6):
                # Ic kenar: ust sol acik, alt sag koyu
                k = 60 if x + y < N - 1 else -40
                c = tuple(max(0, min(255, v + k)) for v in c)
            img.putpixel((x, y), c + (255,))
    if level >= 2:
        # Guruldama
        for side in (0, 1):
            for j in range(3 + (level == 3)):
                x = 2 + j % 2
                img.putpixel((x if side == 0 else N - 1 - x, 24 + j), (255, 232, 120, 255))
    return img


def main():
    path = sys.argv[1]
    old = Image.open(path).convert("RGBA")
    strip = Image.new("RGBA", (N * (FIRST + 4), N))
    strip.paste(old.crop((0, 0, N * FIRST, N)), (0, 0))
    day = old.crop((N * 2, 0, N * 3, N))
    for level in range(4):
        strip.paste(icon(day, level), (N * (FIRST + level), 0))
    strip.save(path, optimize=True)


if __name__ == "__main__":
    main()
