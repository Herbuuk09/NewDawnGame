"""Voxel karakter konseptleri: 5 tasarim, onden ve arkadan.

    blender --background --factory-startup --python tools/blender/konsept/konseptler.py

Yanina konsept_on.png, konsept_arka.png ve konseptler.blend yazar.
Eksen: x karakterin solu, y yukari, z ileri. 1 voxel = 0.04 blok.
"""
import bpy, os, math, random
from mathutils import Vector

HERE = os.path.dirname(os.path.abspath(__file__))
bpy.ops.wm.read_factory_settings(use_empty=True)
scene = bpy.context.scene
S = 0.04

def rgb(h): return tuple(int(h[i:i + 2], 16) / 255 for i in (0, 2, 4))
def lin(c): return tuple(v / 12.92 if v <= .04045 else ((v + .055) / 1.055) ** 2.4 for v in c)

class Vox:
    def __init__(s): s.v = {}
    def box(s, x0, x1, y0, y1, z0, z1, c, both=False):
        for x in range(x0, x1 + 1):
            for y in range(y0, y1 + 1):
                for z in range(z0, z1 + 1):
                    s.v[x, y, z] = c
                    if both: s.v[-1 - x, y, z] = c
    def m(s, *a): s.box(*a, both=True)
    def cut(s, x0, x1, y0, y1, z0, z1):
        for x in range(x0, x1 + 1):
            for y in range(y0, y1 + 1):
                for z in range(z0, z1 + 1):
                    s.v.pop((x, y, z), None); s.v.pop((-1 - x, y, z), None)
    def paint(s, x0, x1, y0, y1, z0, z1, c, both=True):
        """Yalnizca dolu voxelleri boyar"""
        for (x, y, z) in list(s.v):
            if y0 <= y <= y1 and z0 <= z <= z1 and (x0 <= x <= x1 or both and x0 <= -1 - x <= x1): s.v[x, y, z] = c

def legs(v, pants, boot, sole, boot_top=6):
    v.m(1, 5, 0, 17, -3, 2, pants)
    v.m(1, 5, 0, boot_top, -3, 2, boot)
    v.m(1, 5, 1, 2, 3, 4, boot)
    v.m(1, 5, 0, 0, -3, 4, sole)
    v.m(0, 5, 15, 18, -3, 2, pants)

def torso(v, c): v.m(0, 6, 18, 33, -3, 2, c); v.cut(6, 6, 33, 33, -3, 2)

def arm_down(v, side, sleeve, fore, hand, split=24):
    def b(y0, y1, c, g=0):
        x0, x1 = 7 - g, 10 + g
        if side < 0: x0, x1 = -1 - x1, -1 - x0
        v.box(x0, x1, y0, y1, -2 - g, 1 + g, c)
    b(split, 32, sleeve); b(18, split - 1, fore); b(14, 17, hand)
def arm_front(v, side, sleeve, fore, hand):
    """Dirsekten one bukulu kol; el z = 8..11, y = 22..25"""
    x0, x1 = (7, 10) if side > 0 else (-11, -8)
    v.box(x0, x1, 22, 32, -2, 1, sleeve)
    v.box(x0, x1, 22, 25, 2, 7, fore)
    v.box(x0, x1, 22, 25, 8, 11, hand)

def head(v, skin, iris, brow, mouth):
    v.m(0, 2, 34, 34, -2, 1, skin)
    v.m(0, 5, 35, 46, -6, 5, skin)
    v.cut(5, 5, 35, 35, 5, 5)
    v.m(6, 6, 39, 41, -1, 0, skin)
    v.paint(3, 3, 39, 41, 5, 5, rgb("f4efe6"))
    v.paint(2, 2, 39, 41, 5, 5, iris)
    v.paint(2, 4, 43, 43, 5, 5, brow)
    v.m(0, 0, 38, 39, 6, 6, tuple(c * .93 for c in skin))
    v.paint(0, 1, 36, 36, 5, 5, mouth)

def hair(v, c, hi, seed, fringe=2, back=37):
    r = random.Random(seed)
    v.m(0, 6, 46, 48, -7, 5, c)
    v.cut(6, 6, 48, 48, -7, 5)
    v.m(0, 6, back, 46, -7, -5, c)
    v.m(6, 6, 42, 46, -7, 3, c)
    for x in range(-6, 6):
        for y in range(46 - r.randint(0, fringe), 48): v.v[x, y, 6] = c
        for z in range(-7, 6):
            if r.random() < .38: v.v[x, 49, z] = c
    for k in list(v.v):
        if v.v[k] == c and r.random() < .22: v.v[k] = hi

SKIN1, SKIN2, SKIN3 = rgb("e3b48c"), rgb("a8713f"), rgb("c98f62")
MOUTH = rgb("8f4f44")

def kasif():
    """1 Kasif: uzun kanvas palto, turuncu atki, uyku tulumlu canta, defter"""
    v = Vox(); coat, dk, sc = rgb("5b6443"), rgb("444b32"), rgb("d9702c")
    lea, met = rgb("6b4226"), rgb("d1ab55")
    legs(v, rgb("4a3f35"), rgb("5a3820"), rgb("2a1d15"), 7)
    torso(v, coat)
    v.m(0, 6, 9, 20, -4, 2, coat); v.cut(0, 0, 9, 17, 1, 2)          # palto etegi
    v.m(2, 6, 9, 19, 3, 3, coat); v.paint(2, 2, 9, 30, 2, 3, dk)
    v.paint(0, 6, 9, 9, -4, 3, dk)
    v.m(0, 1, 22, 31, 2, 2, rgb("d8cbb0"))
    v.m(0, 7, 19, 20, -4, 3, lea); v.box(-1, 0, 19, 20, 4, 4, met)
    for y in (26,): v.m(3, 5, y, y + 2, 3, 3, dk)
    arm_down(v, -1, coat, dk, SKIN1, 21)
    arm_front(v, 1, coat, dk, SKIN1)
    # Acik defter
    v.box(5, 12, 26, 26, 6, 12, lea); v.box(6, 11, 27, 27, 7, 11, rgb("efe5cb"))
    v.paint(8, 8, 27, 27, 7, 11, rgb("bda988"), False)
    head(v, SKIN1, rgb("4b7a52"), rgb("6d4a2a"), MOUTH)
    hair(v, rgb("7a5230"), rgb("946a41"), 3, 3)
    v.m(0, 6, 33, 35, -4, 4, sc); v.box(2, 4, 24, 33, 4, 4, sc); v.paint(2, 4, 24, 25, 4, 4, rgb("f0a050"), False)
    # Canta ve uyku tulumu
    v.m(0, 5, 20, 31, -9, -4, lea); v.m(0, 5, 27, 31, -10, -10, rgb("7f5230")); v.box(-1, 0, 26, 27, -11, -11, met)
    v.m(0, 7, 32, 35, -9, -6, rgb("b9552a")); v.m(4, 4, 32, 35, -10, -5, lea)
    v.m(4, 5, 21, 33, 3, 3, lea)
    return v

def arkeolog():
    """2 Arkeolog: genis kenarli sapka, yelek, firca, toz bandanasi"""
    v = Vox(); shirt, vest, dk = rgb("e6d9bd"), rgb("a5793f"), rgb("7d5829")
    hat, band = rgb("8a5a30"), rgb("3f2716")
    legs(v, rgb("8d7a58"), rgb("4d3020"), rgb("231812"), 9)
    v.m(0, 6, 16, 17, -3, 2, rgb("8d7a58"))
    torso(v, shirt)
    v.m(2, 6, 18, 32, 3, 3, vest); v.m(0, 6, 18, 32, -4, -4, vest); v.m(7, 7, 18, 23, -4, 3, vest)
    for y in (20, 26): v.m(3, 6, y, y + 3, 4, 4, dk); v.m(3, 6, y + 3, y + 3, 4, 4, rgb("c0935a"))
    v.m(0, 7, 16, 17, -4, 3, band); v.box(-1, 0, 16, 17, 4, 4, rgb("cfd3d6"))
    v.m(0, 5, 32, 35, -4, 4, rgb("2f7f86")); v.m(0, 3, 30, 31, 4, 4, rgb("2f7f86")); v.m(0, 1, 28, 29, 4, 4, rgb("2f7f86"))
    arm_down(v, 1, shirt, SKIN2, rgb("6b4a2c"), 25); v.box(6, 11, 24, 25, -3, 2, rgb("cfc09e"))
    arm_front(v, -1, shirt, SKIN2, rgb("6b4a2c"))
    # Firca
    v.box(-10, -9, 23, 31, 9, 10, rgb("c98a45")); v.box(-11, -8, 32, 33, 8, 11, rgb("b7bcc0")); v.box(-11, -8, 34, 37, 8, 11, rgb("efe2c0"))
    # Mala ve halat
    v.box(8, 8, 8, 15, 0, 1, rgb("9aa3aa")); v.box(8, 8, 13, 16, 0, 1, rgb("b5532a"))
    v.box(-9, -8, 9, 16, -3, 1, rgb("c7a368")); v.cut(8, 7, 0, 0, 0, 0)
    head(v, SKIN2, rgb("5a3a1c"), rgb("241610"), MOUTH)
    hair(v, rgb("2a1a12"), rgb("3a261a"), 8, 0, 36)
    v.cut(0, 7, 47, 50, -8, 7)
    v.m(0, 9, 46, 46, -10, 9, hat); v.cut(9, 9, 46, 46, 8, 9); v.cut(9, 9, 46, 46, -10, -9)
    v.m(9, 9, 47, 47, -5, 4, hat)
    v.m(0, 6, 47, 51, -7, 6, hat); v.m(0, 6, 47, 48, -7, 6, band); v.cut(0, 0, 51, 51, -4, 4); v.cut(6, 6, 51, 51, -7, 6)
    return v

def toplayici():
    """3 Kalinti Toplayici: kapusonlu pelerin, solunum maskesi, hurda omuzluk"""
    v = Vox(); cl, dk, pat = rgb("56504a"), rgb("3d3834"), rgb("8c4a2f")
    met, lens, wrap = rgb("8b9296"), rgb("ffb13b"), rgb("b8a684")
    legs(v, rgb("37393d"), rgb("33261d"), rgb("191412"), 5)
    v.m(1, 5, 6, 10, -3, 2, wrap); v.paint(1, 5, 7, 7, -3, 2, rgb("94835f")); v.paint(1, 5, 9, 9, -3, 2, rgb("94835f"))
    torso(v, dk)
    v.m(0, 6, 18, 19, -4, 3, rgb("6a4326"))
    v.box(-7, -3, 14, 19, 3, 5, rgb("6a4326")); v.box(-7, -3, 18, 19, 5, 5, rgb("845634"))
    arm_down(v, 1, dk, wrap, rgb("2b2622"), 23); arm_front(v, -1, dk, wrap, rgb("2b2622"))
    # Pelerin
    v.m(0, 8, 8, 33, -6, -4, cl); v.m(8, 11, 24, 33, -5, 2, cl); v.m(3, 11, 27, 33, 2, 3, cl); v.m(0, 6, 31, 34, -5, 4, cl)
    r = random.Random(5)
    for x in range(-9, 9):
        for y in range(8, 8 + r.randint(0, 5)):
            for z in (-6, -5, -4): v.v.pop((x, y, z), None)
    v.box(-5, 0, 16, 22, -7, -7, pat); v.box(3, 6, 25, 28, -7, -7, rgb("6d7350"))
    # Hurda omuzluk
    v.box(8, 12, 29, 34, -5, 3, met); v.box(12, 12, 25, 29, -4, 2, met); v.box(8, 12, 31, 31, 4, 4, rgb("5e656a")); v.box(13, 13, 30, 32, -2, 0, rgb("a8562f"))
    # Fener
    v.box(-10, -9, 20, 21, 9, 10, met); v.box(-11, -8, 14, 14, 8, 11, rgb("3a3a3a")); v.box(-10, -9, 15, 18, 9, 10, "GLOW"); v.box(-11, -8, 19, 19, 8, 11, rgb("3a3a3a"))
    for x in (-11, -8):
        for z in (8, 11): v.box(x, x, 15, 18, z, z, rgb("3a3a3a"))
    head(v, SKIN3, rgb("3a3a3a"), dk, MOUTH)
    # Kapuson ve maske
    v.m(0, 6, 35, 48, -7, 4, cl); v.m(0, 5, 49, 49, -6, 3, cl); v.m(5, 6, 35, 48, 5, 6, cl); v.m(0, 6, 46, 49, 5, 7, cl); v.cut(6, 6, 49, 49, -7, 7)
    v.m(0, 4, 35, 45, 5, 5, rgb("23201e"))
    v.m(1, 3, 40, 43, 6, 6, rgb("6b6f72")); v.m(1, 3, 41, 42, 7, 7, lens); v.m(0, 0, 41, 41, 6, 6, rgb("6b6f72"))
    v.m(0, 2, 35, 39, 6, 7, rgb("4c4a47")); v.m(0, 1, 36, 38, 8, 8, rgb("2a2826")); v.m(3, 5, 35, 37, 6, 8, met); v.paint(3, 5, 36, 36, 8, 8, rgb("4c4a47"))
    return v

def parkurcu():
    """4 Parkurcu: gun batimi ceket, dizlik, bantli eller, sirtta katli kanat"""
    v = Vox(); jac, dk, blk = rgb("e8762c"), rgb("a83e26"), rgb("2c2a33")
    cream, teal = rgb("f3e3bd"), rgb("2b9c98")
    legs(v, blk, cream, rgb("e8762c"), 4)
    v.paint(1, 5, 5, 6, -3, 2, SKIN3); v.paint(1, 5, 3, 3, -3, 4, teal)
    v.m(1, 5, 10, 12, 3, 3, rgb("55525f")); v.m(2, 4, 10, 12, 4, 4, cream)
    v.paint(5, 5, 7, 17, -1, -1, jac)
    torso(v, cream)
    v.paint(0, 6, 18, 20, -3, 2, cream)
    v.m(2, 6, 21, 33, 3, 3, jac); v.m(0, 6, 21, 33, -4, -4, jac); v.m(6, 6, 21, 32, -4, 3, jac)
    v.paint(2, 2, 21, 33, 3, 3, dk); v.paint(0, 6, 21, 22, -4, 3, dk)
    v.m(0, 6, 17, 18, -4, 3, blk); v.box(-1, 0, 17, 18, 4, 4, teal)
    arm_down(v, -1, jac, SKIN3, SKIN3, 25); arm_front(v, 1, jac, SKIN3, SKIN3)
    v.box(-12, -7, 25, 26, -3, 2, dk); v.box(7, 10, 22, 25, 6, 9, cream); v.paint(7, 10, 15, 18, -2, 1, cream)
    v.paint(7, 10, 30, 31, -2, 1, cream); v.box(7, 10, 26, 26, 9, 11, SKIN3)
    v.m(3, 6, 32, 35, -4, 3, jac); v.m(0, 5, 31, 35, -7, -4, jac); v.m(0, 3, 34, 35, -6, -5, dk)
    # Katli kanat
    v.m(3, 4, 14, 33, -8, -5, teal); v.m(5, 8, 17, 34, -7, -6, teal); v.m(8, 9, 20, 36, -6, -6, cream)
    v.m(5, 5, 15, 35, -8, -8, rgb("4a4f55")); v.m(0, 3, 22, 24, -8, -5, rgb("4a4f55"))
    head(v, SKIN3, rgb("2f6f8f"), rgb("1f1a20"), MOUTH)
    hair(v, rgb("26202a"), rgb("3c3142"), 21, 1, 40)
    v.m(0, 4, 49, 50, -5, 3, rgb("26202a")); v.m(0, 2, 51, 51, -4, 1, rgb("3c3142"))
    v.m(0, 6, 44, 45, -7, 6, teal); v.m(6, 6, 44, 45, -7, 5, teal); v.box(2, 3, 37, 45, -9, -8, teal); v.box(0, 1, 40, 45, -8, -8, teal)
    return v

def dagci():
    """5 Dagci: kurklu parka, kar gozlugu, kalin eldiven, sirtta buz baltasi"""
    v = Vox(); par, dk, fur = rgb("c98b2b"), rgb("8f5d1c"), rgb("a08d78")
    nav, met = rgb("2f3b52"), rgb("aeb7be")
    legs(v, nav, rgb("6b4a30"), rgb("231a14"), 7); v.m(1, 5, 7, 8, -4, 3, fur); v.m(6, 6, 7, 8, -3, 2, fur)
    torso(v, par)
    v.m(0, 7, 13, 33, -5, 3, par); v.cut(7, 7, 24, 33, -5, 3); v.cut(0, 0, 13, 15, 2, 3)
    v.m(0, 7, 13, 14, -5, 3, fur); v.cut(0, 0, 13, 14, 2, 3)
    v.paint(0, 0, 15, 33, 3, 3, rgb("33405a")); v.m(0, 7, 20, 21, -6, 4, rgb("3a2a20")); v.box(-1, 0, 20, 21, 5, 5, met)
    v.m(3, 6, 16, 18, 4, 4, dk); v.m(2, 5, 26, 29, 4, 4, dk); v.paint(0, 6, 23, 24, 3, 3, rgb("33405a"))
    for s in (1, -1):
        arm_down(v, s, par, par, nav, 24)
        a, b = (7, 11) if s > 0 else (-12, -8)
        v.box(a, b, 19, 32, -3, 2, par); v.box(a, b, 18, 19, -3, 2, fur); v.box(a, b, 13, 17, -3, 2, nav)
        v.box(a, b, 25, 26, -3, 2, rgb("33405a"))
    head(v, SKIN1, rgb("3f6b8c"), rgb("8c4a22"), MOUTH)
    # Sakal, kapuson, kurk, gozluk
    v.m(0, 5, 35, 37, 6, 6, rgb("a85a2a")); v.m(5, 6, 35, 40, 3, 5, rgb("a85a2a")); v.m(1, 3, 37, 37, 6, 6, rgb("c07038")); v.paint(0, 1, 36, 36, 6, 6, MOUTH)
    v.m(0, 7, 35, 49, -8, 3, par); v.m(0, 5, 50, 50, -7, 2, par); v.cut(7, 7, 48, 49, -8, 3)
    v.m(6, 7, 34, 48, 4, 6, fur); v.m(0, 6, 47, 49, 4, 6, fur); v.m(0, 6, 33, 34, 3, 5, fur)
    r = random.Random(2)
    for k in list(v.v):
        if v.v[k] == fur and k[1] > 30 and r.random() < .3: v.v[k] = rgb("7f6d5b")
    v.m(0, 5, 42, 46, 6, 6, rgb("2b2b30")); v.m(1, 4, 43, 45, 7, 7, rgb("58b7d6")); v.paint(3, 3, 45, 45, 7, 7, rgb("d9f3fb"))
    v.m(0, 0, 38, 39, 7, 7, SKIN1)
    # Canta, halat, buz baltasi
    v.m(0, 5, 17, 31, -10, -6, nav); v.m(0, 5, 29, 31, -11, -11, rgb("41506d")); v.m(2, 3, 19, 28, -11, -11, rgb("41506d"))
    v.box(-8, -7, 12, 36, -9, -8, rgb("b98146")); v.box(-13, -3, 36, 37, -9, -8, met); v.box(-14, -13, 34, 36, -9, -8, met)
    v.box(6, 8, 18, 26, -10, -6, rgb("b04a35")); v.box(7, 8, 21, 23, -9, -7, nav)
    return v

FACES = [((1, 0, 0), [(1, 0, 0), (1, 1, 0), (1, 1, 1), (1, 0, 1)]), ((-1, 0, 0), [(0, 0, 0), (0, 0, 1), (0, 1, 1), (0, 1, 0)]),
         ((0, 1, 0), [(0, 1, 0), (0, 1, 1), (1, 1, 1), (1, 1, 0)]), ((0, -1, 0), [(0, 0, 0), (1, 0, 0), (1, 0, 1), (0, 0, 1)]),
         ((0, 0, 1), [(0, 0, 1), (1, 0, 1), (1, 1, 1), (0, 1, 1)]), ((0, 0, -1), [(0, 0, 0), (0, 1, 0), (1, 1, 0), (1, 0, 0)])]

def material(name, glow=False):
    m = bpy.data.materials.new(name); m.use_nodes = True
    nt = m.node_tree; b = next(n for n in nt.nodes if n.type == "BSDF_PRINCIPLED")
    if glow:
        b.inputs["Base Color"].default_value = (1, .55, .15, 1)
        b.inputs["Emission Color"].default_value = (1, .45, .1, 1); b.inputs["Emission Strength"].default_value = 9
        return m
    a = nt.nodes.new("ShaderNodeVertexColor"); a.layer_name = "renk"
    b.inputs["Roughness"].default_value = .8
    nt.links.new(a.outputs["Color"], b.inputs["Base Color"])
    return m
MAT, GLOW = material("voxel"), material("isik", True)

def build(name, vox):
    r = random.Random(1); verts, faces, cols, mats, idx = [], [], [], [], {}
    for (x, y, z), c in vox.v.items():
        glow = c == "GLOW"
        f = 1 + r.uniform(-.055, .055)
        col = (1, .6, .2, 1) if glow else (*lin(tuple(min(1, k * f) for k in c)), 1)
        for n, q in FACES:
            if (x + n[0], y + n[1], z + n[2]) in vox.v: continue
            f_ = []
            for d in q:
                p = (x + d[0], y + d[1], z + d[2])
                if p not in idx: idx[p] = len(verts); verts.append((p[0] * S, -p[2] * S, p[1] * S))
                f_.append(idx[p])
            faces.append(f_); cols.append(col); mats.append(int(glow))
    me = bpy.data.meshes.new(name); me.from_pydata(verts, [], faces)
    me.materials.append(MAT); me.materials.append(GLOW)
    at = me.color_attributes.new("renk", "FLOAT_COLOR", "CORNER")
    for p, c, k in zip(me.polygons, cols, mats):
        p.material_index = k
        for l in p.loop_indices: at.data[l].color = c
    ob = bpy.data.objects.new(name, me); scene.collection.objects.link(ob)
    print(name, len(vox.v), "voxel,", len(faces), "yuz")
    return ob

GAP = 1.42
obs = []
for i, f in enumerate((kasif, arkeolog, toplayici, parkurcu, dagci)):
    o = build(f.__name__, f()); o.location.x = (i - 2) * GAP; obs.append(o)

# ---- Sahne
bpy.ops.mesh.primitive_plane_add(size=60)
g = bpy.data.materials.new("zemin"); g.use_nodes = True
next(n for n in g.node_tree.nodes if n.type == "BSDF_PRINCIPLED").inputs["Base Color"].default_value = (*lin(rgb("3b2a33")), 1)
bpy.context.object.data.materials.append(g)
w = bpy.data.worlds.new("w"); scene.world = w; w.use_nodes = True
w.node_tree.nodes["Background"].inputs[0].default_value = (*lin(rgb("5b4450")), 1); w.node_tree.nodes["Background"].inputs[1].default_value = .8
def area(loc, power, size, col):
    l = bpy.data.lights.new("a", "AREA"); l.energy, l.size, l.color = power, size, col
    o = bpy.data.objects.new("a", l); o.location = loc; scene.collection.objects.link(o)
    o.rotation_euler = (Vector((0, 0, .9)) - Vector(loc)).to_track_quat("-Z", "Y").to_euler()
area((-5, -6, 5.5), 620, 3, (1, .90, .78)); area((6, -4, 3), 190, 4, (.75, .85, 1)); area((2, 6, 5), 520, 3, (1, .62, .38))
cam = bpy.data.objects.new("cam", bpy.data.cameras.new("cam")); scene.collection.objects.link(cam); scene.camera = cam
cam.data.lens = 80; cam.location = (0, -15.6, 2.7)
cam.rotation_euler = (Vector((0, 0, .98)) - cam.location).to_track_quat("-Z", "Y").to_euler()
scene.render.engine = "CYCLES"; scene.cycles.samples = 48; scene.cycles.use_denoising = True
try:
    p = bpy.context.preferences.addons["cycles"].preferences; p.compute_device_type = "OPTIX"; p.get_devices()
    for d in p.devices: d.use = d.type == "OPTIX"
    scene.cycles.device = "GPU"
except Exception as e: print("CPU", e)
scene.view_settings.view_transform = "Standard"
scene.render.resolution_x, scene.render.resolution_y = 2400, 860
for name, a in (("on", 28), ("arka", 180 + 28)):
    for o in obs: o.rotation_euler.z = math.radians(a)
    scene.render.filepath = os.path.join(HERE, f"konsept_{name}.png"); bpy.ops.render.render(write_still=True)
for o in obs: o.rotation_euler.z = 0
bpy.ops.wm.save_as_mainfile(filepath=os.path.join(HERE, "konseptler.blend"), compress=True)
