"""Default paketin 32x32 blok dokularini uretir (Pillow gerekir).

    python tools/doku/uret.py <cikis klasoru>

Dogal bloklarin dort varyanti vardir: <ad>.png, <ad>_v1.png .. <ad>_v3.png.
Hangisinin cizilecegini ve nasil dondurulecegini shader blogun yerinden secer
(render.rs varied_uv). Bu yuzden dondurulen dokularin kenarlari sakindir:
hangi kenar hangisine gelse dikis gorunmez. Isik hep sol ustten gelir.
"""
import math
import random
import sys
from pathlib import Path

from PIL import Image

N = 32
VARIANTS = 4


def clamp(v, a=0.0, b=1.0):
    return max(a, min(b, v))


def smooth(a, b, v):
    t = clamp((v - a) / (b - a))
    return t * t * (3 - 2 * t)


def grid(fn):
    return [[fn(x, y) for x in range(N)] for y in range(N)]


def noise(rng, cells):
    """Kenarlari birlesen yumusak gurultu, -1..1"""
    g = [[rng.uniform(-1, 1) for _ in range(cells)] for _ in range(cells)]

    def at(x, y):
        fx, fy = x * cells / N, y * cells / N
        i, j = int(fx), int(fy)
        u, v = smooth(0, 1, fx - i), smooth(0, 1, fy - j)
        c = lambda a, b: g[b % cells][a % cells]
        return (c(i, j) * (1 - u) + c(i + 1, j) * u) * (1 - v) + (c(i, j + 1) * (1 - u) + c(i + 1, j + 1) * u) * v

    return grid(at)


def calm(x, y, width=4.0, least=0.25):
    """Kenara yaklastikca azalan guc: donen dokular dikissiz birlesir"""
    d = min(x, y, N - 1 - x, N - 1 - y)
    return least + (1 - least) * smooth(-1, width, d)


def relief(h, power):
    """Yukseklikten isik: sol ust kenar acik, sag alt kenar koyu"""
    at = lambda x, y: h[y % N][x % N]
    return grid(lambda x, y: (at(x, y) * 2 - at(x - 1, y - 1) - at(x, y - 1)) * power)


def ramp(colors, t):
    """0..1 ton -> paletteki renk (ara ton yok: piksel sanati)"""
    return colors[int(clamp(t, 0, 0.9999) * len(colors))]


def paint(tone, colors):
    img = Image.new("RGBA", (N, N))
    for y in range(N):
        for x in range(N):
            img.putpixel((x, y), ramp(colors, tone[y][x]) + (255,))
    return img


def shades(dark, light, n):
    """Koyudan aciga n ton; koyular biraz soguk, aciklar biraz sicak kalir"""
    return [tuple(round(a + (b - a) * i / (n - 1)) for a, b in zip(dark, light)) for i in range(n)]


def points(rng, n, gap, margin=0):
    """Birbirine `gap`ten yakin olmayan noktalar"""
    out = []
    for _ in range(4000):
        if len(out) == n:
            break
        p = (rng.uniform(margin, N - margin), rng.uniform(margin, N - margin))
        if all(math.dist(p, q) > gap for q in out):
            out.append(p)
    return out


def pebble(tone, rng, cx, cy, rx, ry, up):
    """Yuvarlak kabartma: ustu acik, alti golgeli, altinda ince golge"""
    a = rng.uniform(0, math.pi)
    ca, sa = math.cos(a), math.sin(a)
    inside = set()
    for y in range(N):
        for x in range(N):
            dx, dy = x - cx, y - cy
            u, v = (dx * ca + dy * sa) / rx, (-dx * sa + dy * ca) / ry
            if u * u + v * v <= 1:
                inside.add((x, y))
                tone[y][x] = 0.5 + up * (0.55 - (dx + dy * 1.6) / (rx + ry) * 0.9)
    for x, y in list(inside):
        for q in ((x + 1, y + 1), (x, y + 1)):
            if q not in inside and 0 <= q[0] < N and 0 <= q[1] < N:
                tone[q[1]][q[0]] -= up * 0.75
    return inside


def crack(tone, rng, deep, steps, branch=0.12):
    """Ince catlak: koyu cizgi, sag altinda isik alan kenar"""
    x, y = rng.uniform(7, 24), rng.uniform(6, 12)
    turn = rng.uniform(0.9, 2.2)
    line, todo = [], [(x, y, turn, steps)]
    while todo:
        x, y, a, left = todo.pop()
        while left > 0 and 2 <= x < N - 2 and 2 <= y < N - 2:
            line.append((int(x), int(y), left / steps))
            a += rng.uniform(-0.55, 0.55)
            x, y, left = x + math.cos(a), y + math.sin(a), left - 1
            if rng.random() < branch and left > 4:
                todo.append((x, y, a + rng.choice([-1.0, 1.0]), left // 2))
    cells = {(x, y) for x, y, _ in line}
    for x, y, k in line:
        tone[y][x] -= deep * (0.55 + 0.45 * k)
        if (x + 1, y + 1) not in cells:
            tone[y + 1][x + 1] += deep * 0.38


def stone_tone(rng, cracks=True):
    """Tas: genis yassi yuzler, kucuk oyuklar, bir iki catlak"""
    seeds = [(x, y, rng.uniform(-1, 1), rng.uniform(-0.10, 0.10), rng.uniform(-0.10, 0.10)) for x, y in points(rng, 13, 6.5)]
    wobble, soft, grain = noise(rng, 8), noise(rng, 4), [[rng.uniform(-1, 1) for _ in range(N)] for _ in range(N)]

    def height(x, y):
        # Kenarlari birlesen Voronoi: her parca kendi yonune egik bir yuz
        best = None
        for sx, sy, h, gx, gy in seeds:
            dx = (x - sx + N / 2) % N - N / 2 + wobble[y][x] * 1.6
            dy = ((y - sy + N / 2) % N - N / 2) * 1.35
            d = dx * dx + dy * dy
            if best is None or d < best[0]:
                best = (d, h + dx * gx + dy * gy)
        return best[1]

    h = grid(height)
    lit = relief(h, 0.075)
    tone = grid(lambda x, y: 0.52 + (clamp(lit[y][x], -0.17, 0.13) + h[y][x] * 0.05 + soft[y][x] * 0.07) * calm(x, y) + grain[y][x] * 0.035)
    for x, y in points(rng, 4, 6, 3):
        x, y = int(x), int(y)
        tone[y][x] -= 0.20
        tone[y + 1][x] += 0.13
        if rng.random() < 0.6:
            tone[y][x + 1] -= 0.17
            tone[y + 1][x + 1] += 0.10
    if cracks:
        crack(tone, rng, 0.27, rng.randint(9, 15))
    return tone


STONE = shades((82, 84, 90), (160, 160, 158), 9)


def stone(k):
    # Her dort tastan birinde catlak yok: desen goze batmasin
    return paint(stone_tone(random.Random(100 + k), cracks=k != 0), STONE)


def ore(k, gem, seed):
    rng = random.Random(seed + k)
    tone = stone_tone(rng, cracks=False)
    img = paint(tone, STONE)
    dark = tuple(round(c * 0.60) for c in STONE[2])
    for cx, cy in points(rng, 4, 10.5, 6):
        blob = {(int(cx), int(cy))}
        for _ in range(rng.randint(13, 24)):
            x, y = rng.choice(sorted(blob))
            blob.add(rng.choice([(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)]))
        blob = {(x, y) for x, y in blob if 1 <= x < N - 1 and 1 <= y < N - 1}
        for x, y in blob:
            for q in ((x + 1, y), (x, y + 1), (x + 1, y + 1)):
                if q not in blob:
                    img.putpixel(q, dark + (255,))
        for x, y in blob:
            up, left = (x, y - 1) not in blob, (x - 1, y) not in blob
            down = (x, y + 1) not in blob
            i = 3 if up and left else 2 if up or left else 0 if down else 1
            img.putpixel((x, y), gem[i] + (255,))
    return img


def coal_ore(k):
    return ore(k, [(28, 28, 33), (40, 40, 46), (56, 56, 64), (88, 88, 98)], 200)


def iron_ore(k):
    return ore(k, [(150, 102, 72), (186, 134, 98), (214, 168, 130), (240, 208, 174)], 300)


def dirt(k):
    rng = random.Random(400 + k)
    a, b, h = noise(rng, 5), noise(rng, 11), noise(rng, 8)
    lit = relief(grid(lambda x, y: h[y][x] + b[y][x] * 0.7), 0.09)
    tone = grid(lambda x, y: 0.5 + (a[y][x] * 0.10 + clamp(lit[y][x], -0.2, 0.2)) * calm(x, y, 4, 0.5) + rng.uniform(-0.06, 0.06))
    for x, y in points(rng, 1 + k % 3, 9, 5):
        pebble(tone, rng, x, y, rng.uniform(2.0, 3.2), rng.uniform(1.5, 2.1), rng.uniform(0.15, 0.21))
    for x, y in points(rng, 16, 4, 2):
        x, y = int(x), int(y)
        for q in {(x, y), (x + rng.randint(0, 1), y + rng.randint(0, 1))}:
            tone[q[1]][q[0]] += rng.choice([-0.17, -0.13, 0.13])
    return paint(tone, shades((82, 52, 32), (160, 112, 72), 9))


def grass(k):
    rng = random.Random(500 + k)
    a, b = noise(rng, 4), noise(rng, 9)
    tone = grid(lambda x, y: 0.44 + (a[y][x] * 0.08 + b[y][x] * 0.06) * calm(x, y, 5, 0.4) + rng.uniform(-0.04, 0.04))
    # Kisa cimen tutamlari: ucu acik, dibi koyu
    for x, y in points(rng, 62, 2.6):
        x, y, tall = int(x), int(y), rng.randint(2, 4)
        lean, up = rng.choice([-1, 0, 0, 1]), rng.uniform(0.7, 1.0) * calm(x, y, 4, 0.7)
        for i in range(tall):
            px, py = (x + (lean if i >= 2 else 0)) % N, (y - i) % N
            tone[py][px] += (0.24 * i / (tall - 1) - 0.05) * up
        tone[(y + 1) % N][x] -= 0.15 * up
    return paint(tone, shades((54, 78, 34), (124, 150, 72), 9))


def sand(k):
    rng = random.Random(600 + k)
    a, b = noise(rng, 4), noise(rng, 7)
    lit = relief(grid(lambda x, y: a[y][x] * 1.3 + b[y][x] * 0.5), 0.13)
    tone = grid(lambda x, y: 0.52 + (clamp(lit[y][x], -0.16, 0.16) + a[y][x] * 0.06) * calm(x, y, 6, 0.3) + rng.uniform(-0.075, 0.075))
    for x, y in points(rng, 12, 4, 1):
        tone[int(y)][int(x)] += rng.choice([-0.2, 0.18])
    return paint(tone, shades((190, 170, 122), (232, 217, 174), 8))


def snow(k):
    rng = random.Random(700 + k)
    a, b = noise(rng, 3), noise(rng, 7)
    lit = relief(grid(lambda x, y: a[y][x] * 1.6 + b[y][x] * 0.5), 0.17)
    tone = grid(lambda x, y: 0.6 + (clamp(lit[y][x], -0.3, 0.25) + a[y][x] * 0.12) * calm(x, y, 6, 0.15) + rng.uniform(-0.05, 0.05))
    for x, y in points(rng, 6, 6, 2):
        tone[int(y)][int(x)] = 0.99
        tone[int(y) + 1][int(x)] -= 0.2
    return paint(tone, shades((212, 225, 240), (252, 254, 255), 7))


def leaves(k):
    rng = random.Random(800 + k)
    tone = grid(lambda x, y: 0.26 + rng.uniform(-0.05, 0.05))
    # Ust uste yapraklar: alttakiler koyu, usttekiler acik
    n = 96
    for i in range(n):
        cx, cy, a = rng.uniform(0, N), rng.uniform(0, N), rng.uniform(0, math.tau)
        ca, sa, long, wide = math.cos(a), math.sin(a), rng.uniform(2.6, 3.8), rng.uniform(1.4, 2.0)
        base = 0.32 + 0.24 * i / n + rng.uniform(-0.05, 0.05)
        cells = {}
        for dy in range(-4, 5):
            for dx in range(-4, 5):
                u, v = (dx * ca + dy * sa) / long, (-dx * sa + dy * ca) / wide
                if abs(v) <= 1 - u * u:
                    cells[(int(cx) + dx) % N, (int(cy) + dy) % N] = (dx, dy, v)
        for (x, y) in cells:
            q = ((x + 1) % N, (y + 1) % N)
            if q not in cells:
                tone[q[1]][q[0]] *= 0.74
        for (x, y), (dx, dy, v) in cells.items():
            # Orta damar acik, sag alt yari golgeli
            tone[y][x] = base - (dx + dy) * 0.020 + (0.05 if abs(v) < 0.22 else 0)
    return paint(tone, shades((18, 28, 13), (104, 138, 60), 12))


def cobblestone(k):
    # Kenara yakin taslar butun varyantlarda ayni: derzler komsu blokta surer
    shared, rng = random.Random(900), random.Random(910 + k)
    base = [(x * 8 + shared.uniform(1.6, 6.4) + (4 if y % 2 else 0), y * 8 + shared.uniform(2, 6)) for y in range(4) for x in range(4)]
    seeds = []
    for x, y in base:
        x %= N
        inner = 9 < x < N - 9 and 9 < y < N - 9
        jump = (rng.uniform(-1.8, 1.8), rng.uniform(-1.8, 1.8)) if inner else (0, 0)
        seeds.append((x + jump[0], y + jump[1], rng.uniform(-0.09, 0.09)))
    grain = noise(rng, 12)

    def cell(x, y):
        d = sorted(((((x - sx + N / 2) % N - N / 2) ** 2 + (((y - sy + N / 2) % N - N / 2) * 1.15) ** 2) ** 0.5, i) for i, (sx, sy, _) in enumerate(seeds))
        return d[1][0] - d[0][0], d[0][1]

    near = grid(cell)
    dome = grid(lambda x, y: smooth(0.3, 4.2, near[y][x][0]))
    lit = relief(dome, 0.42)

    def tone(x, y):
        gap, i = near[y][x]
        if gap < 1.15:
            return 0.04 + rng.uniform(0, 0.08)
        return 0.56 + seeds[i][2] + clamp(lit[y][x], -0.24, 0.26) + grain[y][x] * 0.05 + rng.uniform(-0.035, 0.035)

    t = grid(tone)
    for x, y in points(rng, 5, 7, 5):
        if near[int(y)][int(x)][0] > 3:
            t[int(y)][int(x)] -= 0.2
            t[int(y) + 1][int(x)] += 0.1
    return paint(t, shades((54, 55, 61), (150, 151, 153), 10))


WOOD = shades((92, 62, 34), (200, 160, 102), 10)


def board(rng, tone, x0, x1, y0, h):
    """Bir tahta: damarlar, ust kenari isikli, alti golgeli"""
    base, drift, phase = rng.uniform(-0.06, 0.06), rng.uniform(1.5, 3.5), rng.uniform(0, 9)
    knot = (rng.uniform(x0 + 4, x1 - 4), y0 + h / 2 - 0.5) if x1 - x0 > 12 and rng.random() < 0.5 else None
    for y in range(y0, y0 + h):
        for x in range(x0, x1):
            j = y - y0
            line = math.sin((j + math.sin(x * math.tau / N + phase) * 0.8) * drift + phase)
            t = 0.60 + base + line * 0.055 + rng.uniform(-0.03, 0.03)
            if knot:
                d = math.hypot((x - knot[0]) * 0.6, y - knot[1])
                t += -0.26 if d < 0.9 else 0.06 if d < 1.7 else -0.10 if d < 2.4 else 0
            t += 0.13 if j == 0 else -0.10 if j == h - 2 else 0
            tone[y][x] = 0.10 + rng.uniform(0, 0.06) if j == h - 1 else t


def planks_tone(rng):
    tone = grid(lambda x, y: 0.5)
    for row in range(4):
        # Ek yeri dokunun icinde; tahta iki yandan komsu bloga surer
        cut = rng.randint(6, 25)
        seed = rng.random()
        board(random.Random(seed), tone, 0, N, row * 8, 8)
        if rng.random() < 0.65:
            for y in range(row * 8, row * 8 + 7):
                tone[y][cut] = 0.12
                tone[y][cut + 1] += 0.09
            for x in (cut - 3, cut + 4):
                tone[row * 8 + 3][x] = 0.2
                tone[row * 8 + 4][x] += 0.1
    return tone


def planks(k):
    return paint(planks_tone(random.Random(1000 + k)), WOOD)


def bark(k):
    """Kabuk: dikey cikintilar. Ust ve alt kenar butun varyantlarda ayni"""
    shared, rng = random.Random(1100), random.Random(1110 + k)
    ridges, x = [], 0
    while x < N:
        w = shared.choice([3, 4, 4, 5])
        ridges.append((x, min(w, N - x), shared.uniform(-0.07, 0.07)))
        x += w
    if ridges[-1][1] < 3:
        last = ridges.pop()
        ridges[-1] = (ridges[-1][0], ridges[-1][1] + last[1], ridges[-1][2])
    bend = [(rng.uniform(0.4, 1.3), rng.uniform(0, 6)) for _ in ridges]
    tone = grid(lambda x, y: 0.1)
    for y in range(N):
        hold = math.sin(math.pi * y / (N - 1))
        shift = [round(a * hold * math.sin(y * 0.33 + p)) for a, p in bend]
        shift[0] = 0
        for i, (x0, w, c) in enumerate(ridges):
            left = x0 + shift[i]
            right = N if i + 1 == len(ridges) else ridges[i + 1][0] + shift[i + 1]
            for x in range(left, right):
                j, last = x - left, right - left - 1
                t = 0.52 + c + rng.uniform(-0.05, 0.05) + math.sin(y * math.tau * 2 / N + i * 2) * 0.03
                t += 0.16 if j == 0 else 0
                tone[y][x] = 0.07 + rng.uniform(0, 0.08) if j == last else t - (0.13 if j == last - 1 else 0)
    # Enine yariklar
    for x, y in points(rng, 11, 5, 3):
        x, y = int(x), int(y)
        for i in range(rng.randint(2, 3)):
            tone[y][x + i] -= 0.26
            tone[y + 1][x + i] += 0.14
    return paint(tone, shades((48, 34, 20), (142, 112, 72), 10))


def rings(k):
    rng = random.Random(1200 + k)
    wob, crackle = noise(rng, 4), rng.uniform(0, math.tau)
    cx, cy = 15.5 + rng.uniform(-1.2, 1.2), 15.5 + rng.uniform(-1.2, 1.2)
    skin = shades((48, 34, 20), (142, 112, 72), 10)
    heart = shades((150, 108, 60), (222, 184, 122), 8)
    img = Image.new("RGBA", (N, N))
    for y in range(N):
        for x in range(N):
            edge = min(x, y, N - 1 - x, N - 1 - y)
            corner = min(x, N - 1 - x) + min(y, N - 1 - y)
            if edge < 2 or corner < 6:
                c = ramp(skin, (0.5 if edge == 0 else 0.24) + rng.uniform(-0.12, 0.12))
            else:
                # Merkezde yuvarlak, disa dogru kareye yaklasan halkalar
                dx, dy = abs(x - cx), abs(y - cy)
                d = (dx ** 3 + dy ** 3) ** (1 / 3) + wob[y][x] * 0.8
                t = 0.62 + math.sin(d * 2.0) * 0.20 - (0.2 if d < 1.3 else 0) + rng.uniform(-0.04, 0.04)
                a = (math.atan2(y - cy, x - cx) - crackle + math.pi) % math.tau - math.pi
                if k % 2 and abs(a) * d < 0.6 and 1.5 < d < 9:
                    t = 0.06
                if edge == 2 or corner == 6:
                    t -= 0.24
                c = ramp(heart, t)
            img.putpixel((x, y), c + (255,))
    return img


def coal_block(k):
    rng = random.Random(1300 + k)
    seeds = [(x, y, rng.uniform(-0.16, 0.16)) for x, y in points(rng, 17, 5.5)]

    def cell(x, y):
        d = sorted(((((x - sx + N / 2) % N - N / 2) ** 2 + ((y - sy + N / 2) % N - N / 2) ** 2), i) for i, (sx, sy, _) in enumerate(seeds))
        return d[0][1]

    near = grid(cell)
    at = lambda x, y: near[y % N][x % N]

    def tone(x, y):
        t = 0.42 + seeds[at(x, y)][2] + rng.uniform(-0.05, 0.05)
        if at(x - 1, y) != at(x, y) or at(x, y - 1) != at(x, y):
            t += 0.32
        elif at(x + 1, y) != at(x, y) or at(x, y + 1) != at(x, y):
            t -= 0.3
        return t

    return paint(grid(tone), shades((22, 22, 27), (74, 74, 84), 8))


def net(up, side, down):
    """Tek dosyalik acinim (bkz. resource_packs/block_net.rs)"""
    img = Image.new("RGBA", (N * 3, N * 4))
    for (c, r), face in {(1, 0): up, (0, 1): side, (1, 1): side, (2, 1): side, (1, 2): side, (1, 3): down}.items():
        img.paste(face, (c * N, r * N))
    return img


def finer(img, bend=True):
    """Acinimin her hucresi ayri incelir: ayni yuzler ayni kalir (yanlari farkli
    blok oyunda yonlu sayilir)"""
    n = img.width if img.width == img.height else img.width // 3
    out = Image.new("RGBA", (img.width * 2, img.height * 2))
    for y in range(0, img.height, n):
        for x in range(0, img.width, n):
            out.paste(finer_face(img.crop((x, y, x + n, y + n)), bend), (x * 2, y * 2))
    return out


def finer_face(img, bend, amount=0.05):
    """16'lik elle cizilmis dokuyu 32'ye tasir: kosegen kenarlar incelir (EPX),
    yuzeye hafif damar, renk sinirlarina ince isik / golge gelir. Yerlesim ayni. `bend`
    kapali: ince saplar oldugu gibi kalir."""
    w, h = img.size
    at = lambda x, y: img.getpixel((clamp(x, 0, w - 1), clamp(y, 0, h - 1)))
    big = Image.new("RGBA", (w * 2, h * 2))
    for y in range(h):
        for x in range(w):
            p, a, b, c, d = at(x, y), at(x, y - 1), at(x + 1, y), at(x - 1, y), at(x, y + 1)
            big.putpixel((2 * x, 2 * y), a if bend and c == a and c != d and a != b else p)
            big.putpixel((2 * x + 1, 2 * y), b if bend and a == b and a != c and b != d else p)
            big.putpixel((2 * x, 2 * y + 1), c if bend and d == c and d != b and c != a else p)
            big.putpixel((2 * x + 1, 2 * y + 1), d if bend and b == d and b != a and d != c else p)
    # Yakin renkler ortalanir: eski dokunun alacali kumlanmasi yumusar
    rough = big.copy()
    for y in range(h * 2):
        for x in range(w * 2):
            c = rough.getpixel((x, y))
            near = [rough.getpixel((i, j)) for i in range(max(x - 3, 0), min(x + 4, w * 2)) for j in range(max(y - 3, 0), min(y + 4, h * 2))]
            near = [q for q in near if q[3] == c[3] and max(abs(q[i] - c[i]) for i in range(3)) < 26]
            big.putpixel((x, y), tuple(round(c[i] * 0.3 + sum(q[i] for q in near) / len(near) * 0.7) for i in range(3)) + (c[3],))
    rng, out = random.Random(w * h), big.copy()
    light = lambda c: c[0] * 0.3 + c[1] * 0.59 + c[2] * 0.11
    for y in range(h * 2):
        for x in range(w * 2):
            c = big.getpixel((x, y))
            if c[3] == 0:
                continue
            k = 1 + rng.uniform(-amount, amount)
            up, down = big.getpixel((x, max(y - 1, 0))), big.getpixel((x, min(y + 1, h * 2 - 1)))
            if up[3] and light(up) < light(c) - 14:
                k += 0.09
            if down[3] and light(down) < light(c) - 14:
                k -= 0.09
            out.putpixel((x, y), tuple(round(clamp(v * k, 0, 255)) for v in c[:3]) + (c[3],))
    return out


# 16'lik asillari tools/doku/asil klasorunde: yeniden uretince bozulmaz
DRAWN = ["bed", "chest", "crafting_table", "door", "door_upper", "farmland", "furnace", "leaf_sprig",
         "short_grass", "tall_grass", "wheat_stage0", "wheat_stage1", "wheat_stage2", "wheat_stage3"]

NATURAL = {
    "grass": grass, "stone": stone, "dirt": dirt, "sand": sand, "snow": snow, "leaves": leaves,
    "cobblestone": cobblestone, "planks": planks, "coal_ore": coal_ore, "iron_ore": iron_ore,
    "wood": lambda k: net(rings(k), bark(k), rings(k)),
}


def main():
    out = Path(sys.argv[1])
    for name, make in NATURAL.items():
        for k in range(VARIANTS):
            make(k).save(out / (f"{name}_v{k}.png" if k else f"{name}.png"), optimize=True)
    for name in DRAWN:
        img = Image.open(Path(__file__).parent / "asil" / f"{name}.png").convert("RGBA")
        finer(img, bend="grass" not in name and "wheat" not in name).save(out / f"{name}.png", optimize=True)
    coal_block(0).save(out / "coal_block.png", optimize=True)


if __name__ == "__main__":
    main()
