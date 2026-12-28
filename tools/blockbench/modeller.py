"""Canli modellerinin ilk halini Blockbench dosyasi (.bbmodel) olarak kurar.

    python tools/blockbench/modeller.py cow            # dosya yoksa yazar
    python tools/blockbench/modeller.py cow --uzerine-yaz

ASIL DOSYA assets/models/<ad>.bbmodel'dir: Blockbench'te acilir, duzenlenir,
kaydedilir. Bu betik yalnizca sifirdan baslatmak icindir; --uzerine-yaz elle
yapilan butun duzenlemeleri siler.

Olcu: 1 birim = 1 voxel = 1 piksel, 25 birim = 1 blok (model kimligi
"olcek25"). Her yuzun dokuda kendi pikselleri vardir: birini boyamak baska yeri
degistirmez. Asagidaki koordinatlar voxel sirasi (iki uc dahil), oyun
ekseninde: x canlinin solu, y yukari, z ileri.
"""
import base64, json, os, struct, sys, zlib

OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "assets", "models")
FLAT, SOFT, CLOTH, STRAND = (100,) * 5, (94, 97, 100, 100, 103), (88, 94, 100, 100, 106), (82, 91, 100, 108, 122)

def h2(s): return tuple(int(s[i:i + 2], 16) for i in (0, 2, 4))
def mul(c, p): return tuple(min(255, max(0, round(v * p / 100))) for v in c)

class Model:
    def __init__(s, name, colors, seed):
        # rol: (renk, tonlar[, maske rengi])
        s.name, s.colors, s.seed, s.bones, s.cubes = name, colors, seed, [], []
    def bone(s, name, pivot, parent=None): s.bones.append((name, pivot, parent)); return name
    def cube(s, bone, name, x, y, z, role, **art):
        """x, y, z: (ilk, son) voxel. art: yuz -> [(u, v, en, boy, rol)] ya da satir dizisi;
        yuzler disaridan bakana gore, sol ustten. `at`: f(x, y, z) -> rol ya da None (butun yuzlerde).
        `grow`: Blockbench "inflate" (eklemde ust uste binen yuzler titremesin)."""
        grow = art.pop("grow", 0)
        s.cubes.append(dict(grow=grow, bone=bone, name=name, lo=(x[0], y[0], z[0]), hi=(x[1], y[1], z[1]), role=role, art=art))
    def pair(s, bones, name, x, y, z, role, **art):
        """Sol parca ve sagdaki aynasi"""
        swap = {"sol": "sag", "sag": "sol"}
        for i, b in enumerate(bones):
            a = art
            if i:
                a = {}
                for k, v in art.items():
                    if k == "at": a[k] = (lambda f: lambda X, Y, Z: f(-1 - X, Y, Z))(v)
                    elif k == "grow": a[k] = v
                    else:
                        w = (z[1] - z[0] + 1) if k in swap else (x[1] - x[0] + 1)
                        a[swap.get(k, k)] = [(w - u - W, V, W, H, r) for u, V, W, H, r in v]
            s.cube(b, name, x if not i else (-1 - x[1], -1 - x[0]), y, z, role, **a)

    def noise(s, x, y):
        h = (x * 374761393 + y * 668265263 + s.seed * 1274126177) & 0xffffffff
        h = ((h ^ (h >> 13)) * 1274126177) & 0xffffffff
        return (h ^ (h >> 16)) % 5

    def build(s):
        # Yuzler: ad -> (Blockbench adi, eksen, yon, piksel -> voxel)
        def face(c, f):
            (x0, y0, z0), (x1, y1, z1) = c["lo"], c["hi"]
            W, H, D = x1 - x0 + 1, y1 - y0 + 1, z1 - z0 + 1
            return {"on": ("north", W, H, (0, 0, 1), lambda u, v: (x0 + u, y1 - v, z1)),
                    "arka": ("south", W, H, (0, 0, -1), lambda u, v: (x1 - u, y1 - v, z0)),
                    "sag": ("east", D, H, (-1, 0, 0), lambda u, v: (x0, y1 - v, z0 + u)),
                    "sol": ("west", D, H, (1, 0, 0), lambda u, v: (x1, y1 - v, z1 - u)),
                    "ust": ("up", W, D, (0, 1, 0), lambda u, v: (x1 - u, y1, z1 - v)),
                    "alt": ("down", W, D, (0, -1, 0), lambda u, v: (x1 - u, y0, z0 + v))}[f]
        full = {}
        for c in s.cubes:
            g = full.setdefault(c["bone"], set())
            g.update((x, y, z) for x in range(c["lo"][0], c["hi"][0] + 1) for y in range(c["lo"][1], c["hi"][1] + 1) for z in range(c["lo"][2], c["hi"][2] + 1))
        rects = []
        for i, c in enumerate(s.cubes):
            c["faces"] = {}
            for f in ("on", "arka", "sag", "sol", "ust", "alt"):
                bb, w, h, n, at = face(c, f)
                # Ayni kemigin baska parcalariyla tamamen ortulu yuz cizilmez
                if all(tuple(a + b for a, b in zip(at(u, v), n)) in full[c["bone"]] for u in range(w) for v in range(h)):
                    c["faces"][bb] = None
                else: rects.append((h, w, i, f))
        # Raf raf yerlestirme: en yuksek once
        rects.sort(key=lambda r: (-r[0], -r[1], r[2], r[3]))
        for W, H in ((64, 32), (64, 64), (128, 64), (128, 128), (256, 128), (256, 256)):
            x = y = shelf = 0; pos = []
            for h, w, i, f in rects:
                if x + w > W: x, y, shelf = 0, y + shelf, 0
                shelf = max(shelf, h)
                pos.append((x, y)); x += w
            if y + shelf <= H: break
        else: raise SystemExit("doku sigmadi")
        img, mask = [[(0, 0, 0, 0)] * W for _ in range(H)], [[(0, 0, 0, 0)] * W for _ in range(H)]
        for (h, w, i, f), (px, py) in zip(rects, pos):
            c = s.cubes[i]
            bb, _, _, _, at = face(c, f)
            c["faces"][bb] = [px, py, px + w, py + h]
            for v in range(h):
                for u in range(w):
                    p = at(u, v)
                    role = c["role"]
                    if "at" in c["art"]: role = c["art"]["at"](*p) or role
                    a = c["art"].get(f, ())
                    if a and isinstance(a[0], str): role = s.key.get(a[v][u]) or role
                    else:
                        for U, V, aw, ah, r in a:
                            if U <= u < U + aw and V <= v < V + ah: role = r
                    col, tones, *m = s.colors[role]
                    t = tones[s.noise(px + u, py + v)]
                    # Boyanmis golge: buyuk yan yuzlerin alti koyu, ust kenari acik
                    if f not in ("ust", "alt") and tones is not FLAT and h >= 5:
                        t = t * (92 if v == h - 1 else 96 if v == h - 2 else 104 if v == 0 else 100) / 100
                    img[py + v][px + u] = (*mul(col, t), 255)
                    if m: mask[py + v][px + u] = (*m[0], 255)
        return s.doc(W, H, img, mask if any(len(c) > 2 for c in s.colors.values()) else None)

    def doc(s, W, H, img, mask):
        n = [0]
        base = zlib.crc32(s.name.encode())
        def uid(): n[0] += 1; return f"{base:08x}-0000-4000-8000-{n[0]:012x}"
        def png(rows):
            chunk = lambda t, d: struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d))
            raw = b"".join(b"\0" + bytes(v for p in r for v in p) for r in rows)
            return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", W, H, 8, 6, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(raw, 9)) + chunk(b"IEND", b"")
        elements, own = [], {}
        for c in s.cubes:
            (x0, y0, z0), (x1, y1, z1) = c["lo"], c["hi"]
            e = {"name": c["name"], "box_uv": False, "rescale": False, "locked": False, "render_order": "default", "allow_mirror_modeling": True,
                 "from": [-x1 - 1, y0, -z1 - 1], "to": [-x0, y1 + 1, -z0], "inflate": c["grow"], "autouv": 0, "color": len(own) % 8,
                 "origin": [-(x0 + x1 + 1) / 2, y0, -(z0 + z1 + 1) / 2],
                 "faces": {f: {"uv": r or [0, 0, 0, 0], "texture": 0 if r else None} for f, r in c["faces"].items()}, "type": "cube", "uuid": uid()}
            elements.append(e); own.setdefault(c["bone"], []).append(e["uuid"])
        def group(name, p):
            return {"name": name, "origin": [-p[0], p[1], -p[2]], "color": 0, "uuid": uid(), "export": True, "mirror_uv": False, "isOpen": True,
                    "locked": False, "visibility": True, "autouv": 0,
                    "children": own.get(name, []) + [group(a, q) for a, q, par in s.bones if par == name]}
        def texture(i, name, rows):
            return {"path": "", "name": name, "folder": "", "namespace": "", "id": str(i), "width": W, "height": H, "uv_width": W, "uv_height": H,
                    "particle": False, "layers_enabled": False, "render_mode": "default", "render_sides": "auto", "visible": True, "internal": True,
                    "saved": True, "uuid": uid(), "source": "data:image/png;base64," + base64.b64encode(png(rows)).decode()}
        tex = [texture(0, s.name + ".png", img)]
        # Maske adi oyunda aranir (src/mobs/models.rs MASK_TEXTURE)
        if mask: tex.append(texture(1, "renk_maskesi.png", mask))
        faces = sum(r is not None for c in s.cubes for r in c["faces"].values())
        print(f"{s.name}: {len(elements)} kup, {faces * 2} ucgen, doku {W}x{H}")
        return {"meta": {"format_version": "4.10", "model_format": "free", "box_uv": False}, "name": s.name, "model_identifier": "olcek25",
                "resolution": {"width": W, "height": H}, "elements": elements, "outliner": [group(a, p) for a, p, par in s.bones if par is None], "textures": tex}

def player():
    skin, hair, coat = h2("e3b48c"), h2("7a5230"), h2("5b6443")
    # Maske renkleri: oyuncunun sectigi renk bu bolgelere uygulanir
    SK, HA, CO, PA, SH, EY = (255, 0, 0), (0, 255, 0), (0, 0, 255), (255, 255, 0), (255, 0, 255), (0, 255, 255)
    m = Model("player", {
        "skin": (skin, SOFT, SK), "dark": (mul(skin, 87), SOFT, SK), "cheek": ((229, 163, 122), SOFT, SK), "mouth": ((150, 86, 70), FLAT, SK),
        "hair": (hair, STRAND, HA), "brow": (mul(hair, 70), FLAT, HA), "coat": (coat, CLOTH, CO), "hem": (mul(coat, 76), CLOTH, CO),
        "pants": (h2("4a3f35"), CLOTH, PA), "boot": (h2("5a3820"), CLOTH, SH), "eye": (h2("4b7a52"), FLAT, EY), "pupil": (h2("2a4530"), FLAT, EY),
        "white": (h2("f4efe6"), FLAT), "leather": (h2("6b4226"), CLOTH), "flap": (h2("8a5934"), CLOTH), "stitch": (h2("b9824f"), SOFT),
        "metal": (h2("d1ab55"), SOFT), "sole": (h2("2a1d15"), CLOTH), "scarf": (h2("d9702c"), CLOTH), "fringe": (h2("f0a050"), CLOTH),
        "knit": (h2("b85a22"), CLOTH), "cream": (h2("d8cbb0"), SOFT), "button": (h2("8f8064"), FLAT), "roll": (h2("b9552a"), CLOTH), "page": (h2("efe5cb"), SOFT)}, 7)
    m.key = {"d": "dark", "c": "cheek", "m": "mouth", "b": "brow", "e": "eye", "p": "pupil", "w": "white"}
    LL, LR = m.bone("leg_left", (2.86, 18, 0)), m.bone("leg_right", (-2.86, 18, 0))
    # Alt parcalar: diz one, dirsek arkaya yakin kenardan doner (bukulunce bosluk acilmaz)
    shins = m.bone("shin_left", (3.5, 9, 3), LL), m.bone("shin_right", (-3.5, 9, 3), LR)
    B = m.bone("body", (0, 18, 0))
    AL, AR = m.bone("arm_left", (8.125, 33.5, 0), B), m.bone("arm_right", (-8.125, 33.5, 0), B)
    fores = m.bone("forearm_left", (9, 25, -2), AL), m.bone("forearm_right", (-9, 25, -2), AR)
    m.bone("hand_right", (-9, 18, 0), fores[1])  # avucun ortasi: esya buradan tutulur
    H = m.bone("head", (0, 34.5, 0), B)
    legs, arms = (LL, LR), (AL, AR)
    m.pair(legs, "pantolon", (1, 5), (9, 19), (-3, 2), "pants")
    m.pair(shins, "paca", (1, 5), (8, 8), (-3, 2), "pants", grow=-.1)
    m.pair(shins, "bot", (1, 5), (1, 7), (-3, 2), "boot", at=lambda x, y, z: "leather" if y == 7 else None)
    m.pair(shins, "bot_burnu", (1, 5), (1, 2), (3, 4), "boot", ust=[(1, 1, 3, 1, "stitch")])
    m.pair(shins, "taban", (1, 5), (0, 0), (-3, 4), "sole")
    m.pair(legs, "etek", (0, 6), (9, 17), (-4, 3), "coat", at=lambda x, y, z: "hem" if y == 9 or (z == 3 and x == 0) else None)
    m.cube(LL, "defter", (3, 6), (12, 17), (4, 5), "flap", on=[(0, 0, 1, 6, "leather"), (2, 2, 1, 2, "metal")], sol=[(1, 0, 1, 6, "page")], alt=[(0, 0, 4, 1, "page")])
    m.pair(arms, "kol", (7, 10), (25, 32), (-2, 1), "coat", sol=[(1, 3, 2, 3, "scarf")])
    m.pair(fores, "on_kol", (7, 10), (20, 24), (-2, 1), "coat", at=lambda x, y, z: "hem" if y < 23 else None, grow=-.1)
    m.pair(fores, "el", (7, 10), (16, 19), (-2, 1), "skin", on=[(1, 3, 1, 1, "dark"), (3, 3, 1, 1, "dark")])
    m.pair(fores, "basparmak", (7, 7), (17, 18), (2, 2), "dark")
    m.cube(B, "govde", (-7, 6), (20, 32), (-3, 2), "coat", on=[(5, 0, 4, 13, "cream"), (6, 4, 1, 1, "button"), (6, 7, 1, 1, "button"), (6, 10, 1, 1, "button")])
    # Yaka: ic kenari koyu, ustunde canta askisi
    m.pair((B, B), "yaka", (2, 6), (20, 32), (3, 3), "coat", at=lambda x, y, z: "hem" if x == 2 else "leather" if 4 <= x <= 5 else None)
    m.cube(B, "rozet", (-5, -4), (26, 27), (4, 4), "metal")
    m.cube(B, "kemer", (-7, 6), (18, 19), (-4, 3), "leather")
    m.cube(B, "toka", (-1, 0), (18, 19), (4, 4), "metal")
    m.cube(B, "boyun", (-3, 2), (35, 35), (-2, 1), "dark")
    ribs = lambda x, y, z: "knit" if (x + z) % 3 == 0 and y < 34 else None
    m.cube(B, "atki", (-7, 6), (32, 34), (-5, 4), "scarf", at=ribs)
    m.cube(B, "atki_ucu", (1, 3), (25, 33), (5, 5), "scarf", at=lambda x, y, z: "fringe" if y < 27 else "knit" if y in (28, 30) else None)
    m.cube(B, "canta", (-6, 5), (20, 29), (-9, -4), "leather")
    m.cube(B, "canta_kapagi", (-6, 5), (25, 29), (-10, -10), "flap", arka=[(1, 4, 10, 1, "stitch")])
    m.pair((B, B), "canta_cebi", (1, 4), (20, 23), (-10, -10), "flap", arka=[(0, 0, 4, 1, "stitch")])
    m.cube(B, "canta_tokasi", (-1, 0), (24, 25), (-11, -11), "metal")
    m.cube(B, "uyku_tulumu", (-8, 7), (30, 33), (-9, -6), "roll", at=lambda x, y, z: "leather" if x in (-5, 4) else None,
           sol=[(1, 1, 2, 2, "fringe")], sag=[(1, 1, 2, 2, "fringe")])
    m.cube(H, "kafa", (-6, 5), (35, 45), (-6, 5), "skin", on=[
        "............", "............", ".bbb....bbb.", "............", "..we....ew..", "..wp....pw..", "..we....ew..",
        ".cc......cc.", ".cc......cc.", "....mmmm....", "dddddddddddd"])
    m.pair((H, H), "kulak", (6, 6), (39, 41), (-1, 0), "dark")
    m.cube(H, "burun", (-1, 0), (38, 39), (6, 6), "dark")
    m.cube(H, "sac_ust", (-7, 6), (45, 47), (-7, 5), "hair")
    m.cube(H, "sac_arka", (-7, 6), (37, 44), (-7, -5), "hair")
    m.pair((H, H), "sac_yan", (6, 6), (42, 44), (-4, 3), "hair")
    m.pair((H, H), "favori", (6, 6), (40, 41), (2, 2), "hair")
    m.cube(H, "percem", (-7, 6), (45, 46), (6, 6), "hair")
    for n, x, y in (("1", (-6, -5), 42), ("2", (-4, -2), 44), ("3", (0, 2), 44), ("4", (4, 5), 42)): m.cube(H, "percem_" + n, x, (y, 44), (6, 6), "hair")
    for n, x, z in (("1", (-5, -2), (0, 4)), ("2", (0, 3), (2, 5)), ("3", (3, 5), (-4, 0)), ("4", (-3, 1), (-5, -2))): m.cube(H, "tutam_" + n, x, (48, 48), z, "hair")
    return m

def cow():
    m = Model("cow", {"brown": (h2("6b4529"), CLOTH), "white": (h2("ece7dc"), SOFT), "dark": (h2("4a2e1b"), CLOTH), "snout": (h2("dba89a"), SOFT),
                      "nostril": (h2("8a5a52"), FLAT), "horn": (h2("dbd4b8"), SOFT), "tip": (h2("8d8468"), SOFT), "hoof": (h2("2e211a"), SOFT),
                      "eye": (h2("120d0b"), FLAT), "shine": (h2("ffffff"), FLAT), "pink": (h2("d99a90"), SOFT)}, 3)
    m.key = {"w": "white", "d": "dark", "e": "eye", "s": "shine"}
    B = m.bone("body", (0, 13, 0)); H = m.bone("head", (0, 26, 15))
    front, back = (m.bone("leg_fl", (4.5, 13, 10.5)), m.bone("leg_fr", (-4.5, 13, 10.5))), (m.bone("leg_bl", (4.5, 13, -10.5)), m.bone("leg_br", (-4.5, 13, -10.5)))
    fshin = m.bone("shin_fl", (4.5, 6, 13), front[0]), m.bone("shin_fr", (-4.5, 6, 13), front[1])
    bshin = m.bone("shin_bl", (4.5, 6, -8), back[0]), m.bone("shin_br", (-4.5, 6, -8), back[1])
    T = m.bone("tail", (0, 28, -15), B)
    ears = m.bone("ear_left", (5, 27.5, 18), H), m.bone("ear_right", (-5, 27.5, 18), H)
    # Benekler govdeyi sarar: (merkez, yaricap), kenarlari puruzlu
    spots = [((8, 23, 3), (6, 6, 6)), ((-8, 20, -8), (6, 7, 5)), ((-6, 28, 9), (7, 4, 5)), ((5, 28, -11), (5, 6, 4)), ((0, 12, 0), (9, 4, 12))]
    def patch(x, y, z):
        for c, r in spots:
            d = sum(((a + .5 - b) / q) ** 2 for a, b, q in zip((x, y, z), c, r))
            if d + (m.noise(x * 7 + z, y * 5 + z * 3) - 2) * .06 < 1: return "white"
        return "dark" if y == 28 and -2 <= x <= 1 else None
    m.cube(B, "govde", (-8, 7), (13, 28), (-15, 14), "brown", at=patch)
    m.cube(B, "meme", (-3, 2), (11, 12), (-10, -5), "pink")
    m.cube(T, "kuyruk", (-1, 0), (17, 27), (-16, -16), "brown")
    m.cube(T, "kuyruk_ucu", (-2, 1), (13, 16), (-17, -16), "dark")
    leg = lambda x, y, z: "hoof" if y < 3 else "white" if y < 6 + (x + z) % 2 else None
    for up, low, z in ((front, fshin, (8, 12)), (back, bshin, (-13, -9))):
        m.pair(up, "bacak", (2, 6), (6, 12), z, "brown", at=leg)
        m.pair(low, "alt_bacak", (2, 6), (0, 5), z, "brown", at=leg, grow=-.1)
    m.cube(H, "kafa", (-5, 4), (21, 31), (15, 23), "brown", on=[
        "....ww....", "...wwww...", "....ww....", "ee..ww..ee", "se..ww..es", "....ww....", "...wwww...", "..wwwwww..", "..........", "..........", ".........."])
    m.cube(H, "burun", (-4, 3), (21, 25), (24, 25), "snout", on=[(1, 1, 1, 2, "nostril"), (6, 1, 1, 2, "nostril"), (2, 4, 4, 1, "nostril")])
    m.pair(ears, "kulak", (5, 8), (26, 28), (17, 18), "brown", on=[(1, 1, 2, 1, "snout")])
    m.pair((H, H), "boynuz", (5, 6), (30, 31), (18, 19), "horn")
    m.pair((H, H), "boynuz_ucu", (6, 6), (32, 34), (18, 19), "horn", at=lambda x, y, z: "tip" if y == 34 else None)
    m.cube(H, "percem", (-3, 2), (32, 32), (17, 22), "dark")
    m.cube(H, "percem_on", (-2, 1), (30, 32), (24, 24), "dark")
    return m

def sheep():
    m = Model("sheep", {"wool": (h2("ece8de"), (91, 95, 99, 102, 104)), "shade": (h2("d3cdbf"), SOFT), "face": (h2("5a514b"), CLOTH), "dark": (h2("3d3632"), SOFT),
                        "white": (h2("ffffff"), FLAT), "eye": (h2("0d0b0b"), FLAT), "nose": (h2("d86bb8"), FLAT), "inner": (h2("b98a86"), SOFT)}, 11)
    m.key = {"w": "white", "e": "eye", "n": "nose", "d": "dark"}
    B = m.bone("body", (0, 12, 0)); H = m.bone("head", (0, 24, 12))
    front, back = (m.bone("leg_fl", (4, 11, 8)), m.bone("leg_fr", (-4, 11, 8))), (m.bone("leg_bl", (4, 11, -9)), m.bone("leg_br", (-4, 11, -9)))
    fshin = m.bone("shin_fl", (4, 5, 10), front[0]), m.bone("shin_fr", (-4, 5, 10), front[1])
    bshin = m.bone("shin_bl", (4, 5, -7), back[0]), m.bone("shin_br", (-4, 5, -7), back[1])
    T = m.bone("tail", (0, 23, -15), B)
    ears = m.bone("ear_left", (4, 24, 16.5), H), m.bone("ear_right", (-4, 24, 16.5), H)
    # Yun bukleleri: piksel sirasinda kivrimlar
    curl = lambda x, y, z: "shade" if ((x + 2 * y + z) % 7 == 0 and (x - y + z) % 3 != 0) or y <= 11 else None
    m.cube(B, "govde", (-8, 7), (11, 26), (-13, 12), "wool", at=curl)
    m.cube(B, "yun_ust", (-6, 5), (27, 28), (-11, 10), "wool", at=curl)
    m.pair((B, B), "yun_yan", (8, 9), (13, 24), (-11, 10), "wool", at=curl)
    m.cube(B, "yun_arka", (-6, 5), (13, 24), (-15, -14), "wool", at=curl)
    m.cube(B, "yun_gogus", (-6, 5), (13, 22), (13, 13), "wool", at=curl)
    m.cube(T, "kuyruk", (-2, 1), (17, 22), (-17, -16), "wool", at=curl)
    leg = lambda x, y, z: "dark" if y < 2 else None
    for pr, low, z in ((front, fshin, 6), (back, bshin, -11)):
        m.pair(pr, "bacak", (2, 5), (5, 10), (z, z + 3), "face", at=leg)
        m.pair(low, "alt_bacak", (2, 5), (0, 4), (z, z + 3), "face", at=leg, grow=-.1)
        m.pair(pr, "bacak_yunu", (1, 6), (7, 10), (z - 1, z + 4), "wool", at=curl)
    m.cube(H, "yuz", (-4, 3), (18, 27), (14, 21), "face", on=[
        "........", "........", "........", "ew....we", "ew....we", "........", "...nn...", "..dnnd..", "...dd...", "...nn..."])
    m.cube(H, "yun_basi", (-5, 4), (25, 29), (12, 19), "wool", at=curl)
    m.cube(H, "yun_percem", (-3, 2), (26, 28), (20, 22), "wool", at=curl)
    m.pair(ears, "kulak", (4, 7), (23, 24), (15, 17), "face", on=[(0, 0, 3, 1, "inner")])
    m.pair(ears, "kulak_ucu", (7, 8), (20, 22), (15, 17), "face", on=[(0, 0, 1, 2, "inner")])
    return m

def chicken():
    m = Model("chicken", {"white": (h2("f3f0ea"), SOFT), "feather": (h2("d9d4ca"), SOFT), "orange": (h2("ff7a0a"), SOFT), "beak2": (h2("d95f00"), FLAT),
                          "red": (h2("cf2b2b"), SOFT), "eye": (h2("0a0a0a"), FLAT)}, 5)
    m.key = {}
    B = m.bone("body", (0, 5, 0)); H = m.bone("head", (0, 10, 3)); L = (m.bone("leg_left", (1.5, 4, -.5)), m.bone("leg_right", (-1.5, 4, -.5)))
    T = m.bone("tail", (0, 9, -5), B)
    rows = lambda x, y, z: "feather" if y % 2 == 0 and (z + y // 2) % 3 != 0 else None
    m.cube(B, "govde", (-3, 2), (4, 9), (-5, 3), "white", at=lambda x, y, z: "feather" if y == 4 else None)
    m.pair((m.bone("wing_left", (3, 9, 0), B), m.bone("wing_right", (-3, 9, 0), B)), "kanat", (3, 3), (5, 8), (-4, 1), "white", at=rows)
    m.cube(T, "kuyruk", (-2, 1), (8, 11), (-7, -6), "white", at=lambda x, y, z: "feather" if (x + y) % 3 == 0 else None)
    m.cube(T, "kuyruk_ucu", (-1, 0), (10, 13), (-8, -8), "feather")
    m.pair(L, "bacak", (1, 1), (1, 3), (-1, -1), "orange"); m.pair(L, "ayak", (1, 2), (0, 0), (-1, 1), "orange", ust=[(0, 0, 1, 1, "beak2")])
    m.cube(H, "kafa", (-2, 1), (9, 14), (2, 5), "white", sol=[(1, 1, 1, 2, "eye")], sag=[(2, 1, 1, 2, "eye")], on=[(0, 1, 1, 2, "eye"), (3, 1, 1, 2, "eye")])
    m.cube(H, "gaga", (-1, 0), (11, 12), (6, 7), "orange", on=[(0, 1, 2, 1, "beak2")])
    m.cube(H, "sakal", (-1, 0), (9, 10), (6, 6), "red")
    m.cube(H, "ibik", (-1, 0), (15, 15), (2, 5), "red"); m.cube(H, "ibik_1", (-1, 0), (16, 16), (3, 3), "red"); m.cube(H, "ibik_2", (-1, 0), (16, 16), (5, 5), "red")
    return m

def skeleton():
    # Oyuncuyla ayni gruplar ve pivotlar: ceset pozlari ikisinde de calisir
    m = Model("skeleton", {"bone": (h2("d9d2ba"), SOFT), "shade": (h2("a89f86"), SOFT), "joint": (h2("c4bba0"), SOFT), "hole": (h2("2b2620"), FLAT), "tooth": (h2("efe9d6"), FLAT)}, 11)
    m.key = {"h": "hole", "t": "tooth"}
    LL, LR = m.bone("leg_left", (2.86, 18, 0)), m.bone("leg_right", (-2.86, 18, 0))
    shins = m.bone("shin_left", (3.5, 9, 0), LL), m.bone("shin_right", (-3.5, 9, 0), LR)
    B = m.bone("body", (0, 18, 0))
    AL, AR = m.bone("arm_left", (8.125, 33.5, 0), B), m.bone("arm_right", (-8.125, 33.5, 0), B)
    fores = m.bone("forearm_left", (8, 25, 0), AL), m.bone("forearm_right", (-8, 25, 0), AR)
    H = m.bone("head", (0, 34.5, 0), B)
    legs, arms = (LL, LR), (AL, AR)
    m.pair(legs, "uyluk", (3, 4), (10, 18), (-1, 0), "bone")
    m.pair(legs, "diz", (2, 4), (8, 9), (-1, 1), "joint")
    m.pair(shins, "kaval", (3, 4), (1, 7), (-1, 0), "bone")
    m.pair(shins, "ayak", (2, 4), (0, 0), (-2, 4), "joint")
    m.pair(arms, "ust_kol", (8, 9), (26, 32), (-1, 0), "bone")
    m.pair(arms, "omuz", (6, 9), (33, 34), (-1, 1), "joint")
    m.pair(fores, "dirsek", (8, 9), (25, 25), (-1, 1), "joint")
    m.pair(fores, "on_kol", (8, 9), (19, 24), (-1, 0), "bone")
    m.pair(fores, "el", (7, 9), (16, 18), (-1, 0), "joint")
    m.cube(B, "lecen", (-5, 4), (18, 20), (-2, 1), "bone", on=[(2, 1, 2, 1, "hole"), (6, 1, 2, 1, "hole")])
    m.cube(B, "omurga", (-1, 0), (21, 35), (-2, -1), "shade")
    # Kaburgalar: her sira arkadan one kivrilir, onde gogus kemigi
    for i, y in enumerate((24, 26, 28, 30)):
        w = 5 if i else 4
        m.cube(B, f"kaburga_arka_{i}", (-w - 1, w), (y, y), (-3, -3), "bone")
        m.pair((B, B), f"kaburga_yan_{i}", (w, w), (y, y), (-2, 2), "bone")
        m.cube(B, f"kaburga_on_{i}", (-w - 1, w), (y, y), (3, 3), "bone")
    m.cube(B, "gogus", (-1, 0), (24, 31), (4, 4), "joint")
    m.cube(B, "koprucuk", (-6, 5), (32, 32), (-2, 2), "bone")
    m.cube(H, "kafatasi", (-6, 5), (38, 46), (-6, 5), "bone", on=[
        "............", "............", "............", "..hhh..hhh..", "..hhh..hhh..", "..hhh..hhh..", ".....hh.....", ".....hh.....", "............"])
    m.cube(H, "cene", (-5, 4), (35, 37), (-2, 4), "shade", on=["t.t.tt.t.t", "..........", ".........."])
    return m

def zombie():
    # Gecici model: oyuncuyla ayni gruplar ve pivotlar, yirtik giysi
    m = Model("zombie", {"skin": (h2("6f9455"), CLOTH), "dark": (h2("557242"), SOFT), "rot": (h2("7d3b34"), SOFT), "shirt": (h2("3f6470"), CLOTH), "tear": (h2("2d4851"), CLOTH),
                         "pants": (h2("453c5c"), CLOTH), "shoe": (h2("38332f"), CLOTH), "eye": (h2("e8d35a"), FLAT), "hole": (h2("1f2a1a"), FLAT), "tooth": (h2("d8d2b4"), FLAT)}, 13)
    m.key = {"d": "dark", "h": "hole", "e": "eye", "t": "tooth", "r": "rot"}
    LL, LR = m.bone("leg_left", (2.86, 18, 0)), m.bone("leg_right", (-2.86, 18, 0))
    shins = m.bone("shin_left", (3.5, 9, 3), LL), m.bone("shin_right", (-3.5, 9, 3), LR)
    B = m.bone("body", (0, 18, 0))
    AL, AR = m.bone("arm_left", (8.125, 33.5, 0), B), m.bone("arm_right", (-8.125, 33.5, 0), B)
    fores = m.bone("forearm_left", (9, 25, -2), AL), m.bone("forearm_right", (-9, 25, -2), AR)
    H = m.bone("head", (0, 34.5, 0), B)
    legs, arms = (LL, LR), (AL, AR)
    # Yirtik kenar: komsu sutunlar farkli yukseklikte biter
    ragged = lambda low, cloth: lambda x, y, z: cloth if y >= low + (x * 5 + z * 3) % 3 else None
    m.pair(legs, "pantolon", (1, 5), (9, 19), (-3, 2), "pants")
    m.pair(shins, "bacak", (1, 5), (3, 8), (-3, 2), "skin", at=ragged(5, "pants"), grow=-.1)
    m.pair(shins, "ayakkabi", (1, 5), (0, 2), (-3, 4), "shoe")
    m.pair(arms, "kol", (7, 10), (25, 33), (-2, 1), "skin", at=ragged(27, "shirt"))
    m.pair(fores, "on_kol", (7, 10), (16, 24), (-2, 1), "skin", at=lambda x, y, z: "dark" if y < 18 else None, grow=-.1)
    m.cube(B, "govde", (-7, 6), (18, 34), (-3, 2), "shirt", at=lambda x, y, z: "tear" if y == 18 or (x + y) % 7 == 0 else None, on=[(3, 9, 3, 3, "rot"), (4, 10, 1, 1, "hole"), (9, 3, 2, 2, "skin")])
    m.cube(H, "kafa", (-6, 5), (35, 46), (-6, 5), "skin", on=[
        "dd.ddd.dd.dd", "............", "............", "..hhh..hhh..", "..heh..heh..", "..hhh..hhh..", ".....dd.....", "r...........",
        "rr.hhhhhh...", "...hththh...", "...hhhhhh...", "dddddddddddd"])
    m.pair((H, H), "kulak", (6, 6), (40, 42), (-1, 0), "dark")
    return m

if __name__ == "__main__":
    all_ = {"player": player, "cow": cow, "sheep": sheep, "chicken": chicken, "skeleton": skeleton, "zombie": zombie}
    names = [a for a in sys.argv[1:] if a in all_]
    if not names: raise SystemExit("Kullanim: modeller.py player|cow|sheep|chicken|skeleton|zombie ... [--uzerine-yaz]")
    for n in names:
        path = os.path.normpath(os.path.join(OUT, n + ".bbmodel"))
        if os.path.exists(path) and "--uzerine-yaz" not in sys.argv: print(n, "zaten var (silmek icin --uzerine-yaz)"); continue
        with open(path, "w", encoding="utf-8", newline="\n") as f: json.dump(all_[n]().build(), f, ensure_ascii=False, separators=(",", ":"))
