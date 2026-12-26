"""Oyuncu karakterini (Kasif, voxel) Blender'da kurar ve player.blend olarak kaydeder.

    blender --background --factory-startup --python tools/blender/karakter.py

1 voxel = 0.04 blok. Oyun ekseni: x karakterin solu, y yukari, z ileri
(Blender'da onu -Y, yukari +Z). Kemik adlari ve yerleri oyunun
animasyonlariyla ayni (src/character.rs). Her voxel yuzu dokuda bir piksele
denk gelir; dokunun rolleri ve tonlari src/mobs/builtin.rs `player_skin_rgba`
ile AYNI olmali (test denetler), yoksa oyuncu renkleri uygulanmaz.
Elle duzenledikten sonra disa_aktar.py ile oyuna alinir.
"""
import bpy, os
from mathutils import Vector, Matrix

HERE = os.path.dirname(os.path.abspath(__file__))
bpy.ops.wm.read_factory_settings(use_empty=True)
scene = bpy.context.scene
S = 0.04

# ---- Piksel dokusu: 8x8 hucre, her hucre 16x16 piksel, her rol bir hucre
NAMES = ["skin", "skin_dark", "cheek", "hair", "brow", "coat", "coat_dark", "pants", "boots", "eyes", "white", "leather",
         "leather_light", "metal", "mouth", "sole", "scarf", "scarf_light", "cream", "roll", "page"]
(SKIN, SKIN_DARK, CHEEK, HAIR, BROW, COAT, COAT_DARK, PANTS, BOOTS, EYES, WHITE, LEATHER,
 LEATHER_LIGHT, METAL, MOUTH, SOLE, SCARF, SCARF_LIGHT, CREAM, ROLL, PAGE) = range(21)
skin, hair, coat, pants, shoes, eyes = (227, 180, 140), (122, 82, 48), (91, 100, 67), (74, 63, 53), (90, 56, 32), (75, 122, 82)
def pct(c, p): return tuple(min(255, (v * q + 50) // 100) for v, q in zip(c, p))
COLORS = [skin, pct(skin, (88, 86, 84)), pct(skin, (101, 90, 86)), hair, pct(hair, (72, 72, 72)), coat, pct(coat, (76, 76, 76)),
          pants, shoes, eyes, (244, 239, 230), (107, 66, 38), (138, 89, 52), (209, 171, 85), pct(skin, (66, 48, 50)),
          (42, 29, 21), (217, 112, 44), (240, 160, 80), (216, 203, 176), (185, 85, 42), (239, 229, 203)]
FLAT, SOFT, CLOTH, STRAND = (100,) * 5, (91, 96, 100, 100, 104), (86, 93, 100, 100, 108), (80, 90, 100, 110, 128)
TONES = [SOFT, SOFT, SOFT, STRAND, FLAT, CLOTH, CLOTH, CLOTH, CLOTH, FLAT, FLAT, CLOTH, CLOTH, SOFT, FLAT, CLOTH, CLOTH, CLOTH,
         SOFT, CLOTH, SOFT]
CELL, SIDE = 16, 128
def tone(role, x, y):
    h = (x * 374761393 + y * 668265263 + role * 1274126177) & 0xffffffff
    h = ((h ^ (h >> 13)) * 1274126177) & 0xffffffff
    return TONES[role][(h ^ (h >> 16)) % 5]
px = [1.0] * (SIDE * SIDE * 4)
for r, c in enumerate(COLORS):
    for y in range(CELL):
        for x in range(CELL):
            # Blender'da ilk satir alttadir
            k = ((SIDE - 1 - (r // 8 * CELL + y)) * SIDE + r % 8 * CELL + x) * 4
            px[k:k + 4] = [v / 255 for v in pct(c, (tone(r, x, y),) * 3)] + [1.0]
img = bpy.data.images.new("player", SIDE, SIDE, alpha=True)
img.pixels = px
img.pack()
mat = bpy.data.materials.new("doku")
mat.use_nodes = True
nt = mat.node_tree
tex = nt.nodes.new("ShaderNodeTexImage")
tex.image, tex.interpolation = img, "Closest"
bsdf = next(n for n in nt.nodes if n.type == "BSDF_PRINCIPLED")
bsdf.inputs["Roughness"].default_value = 0.85
nt.links.new(tex.outputs["Color"], bsdf.inputs["Base Color"])

# ---- Iskelet
def B(v): return Vector((v[0], -v[2], v[1]))
LEG, BODY, ARM_Y = 0.72, 0.66, 0.62
BONES = {
    "leg_left": ((0.1144, LEG, 0), None), "leg_right": ((-0.1144, LEG, 0), None),
    "body": ((0, LEG, 0), None),
    "arm_left": ((0.325, LEG + ARM_Y, 0), "body"), "arm_right": ((-0.325, LEG + ARM_Y, 0), "body"),
    "hand_right": ((-0.325, LEG + ARM_Y - 0.60, 0.12), "arm_right"),
    "head": ((0, LEG + BODY, 0), "body"),
}
arm = bpy.data.objects.new("iskelet", bpy.data.armatures.new("iskelet"))
scene.collection.objects.link(arm)
bpy.context.view_layer.objects.active = arm
bpy.ops.object.mode_set(mode="EDIT")
for name, (p, parent) in BONES.items():
    b = arm.data.edit_bones.new(name)
    b.head = B(p)
    b.tail = b.head + Vector((0, 0, 0.12 if name in ("body", "head") else -0.12))
    if parent: b.parent = arm.data.edit_bones[parent]
bpy.ops.object.mode_set(mode="OBJECT")

# ---- Voxeller: her kemigin kendi izgarasi (ayri hareket ederler)
class Vox(dict):
    def box(s, x0, x1, y0, y1, z0, z1, c):
        for x in range(x0, x1 + 1):
            for y in range(y0, y1 + 1):
                for z in range(z0, z1 + 1):
                    if c is None: s.pop((x, y, z), None)
                    else: s[x, y, z] = c
    def both(s, x0, x1, y0, y1, z0, z1, c):
        """Iki yana simetrik"""
        s.box(x0, x1, y0, y1, z0, z1, c); s.box(-1 - x1, -1 - x0, y0, y1, z0, z1, c)
    def side(s, sd, x0, x1, *a):
        """sd = 1 sol, -1 sag"""
        s.box(*((x0, x1) if sd > 0 else (-1 - x1, -1 - x0)), *a)
G = {b: Vox() for b in ("leg_left", "leg_right", "body", "arm_left", "arm_right", "head")}

for sd, n in ((1, "left"), (-1, "right")):
    v = G["leg_" + n]
    v.side(sd, 1, 5, 0, 19, -3, 2, PANTS)
    v.side(sd, 1, 5, 0, 7, -3, 2, BOOTS)
    v.side(sd, 1, 5, 1, 2, 3, 4, BOOTS)
    v.side(sd, 1, 5, 7, 7, -3, 2, LEATHER)
    v.side(sd, 1, 5, 0, 0, -3, 4, SOLE)
    # Paltonun etegi bacakla birlikte sallanir
    v.side(sd, 0, 6, 10, 17, -4, 3, COAT)
    v.side(sd, 0, 6, 9, 9, -4, 3, COAT_DARK)
    v.side(sd, 0, 0, 9, 17, 2, 3, None)
    v.side(sd, 1, 1, 9, 17, 3, 3, COAT_DARK)
    v = G["arm_" + n]
    v.side(sd, 7, 10, 23, 32, -2, 1, COAT)
    v.side(sd, 7, 10, 20, 22, -2, 1, COAT_DARK)
    v.side(sd, 7, 10, 16, 19, -2, 1, SKIN)
    v.side(sd, 7, 7, 17, 18, 2, 2, SKIN_DARK)
    v.side(sd, 10, 10, 28, 30, -1, 0, SCARF)
# Kalcada kapali defter
v = G["leg_left"]
v.box(3, 6, 12, 17, 4, 5, LEATHER_LIGHT); v.box(4, 6, 12, 12, 4, 4, PAGE); v.box(6, 6, 13, 16, 4, 4, PAGE); v.box(5, 5, 12, 17, 5, 5, LEATHER)

v = G["body"]
v.both(0, 6, 18, 32, -3, 2, COAT)
v.both(0, 1, 20, 31, 2, 2, CREAM)
v.both(2, 6, 20, 32, 3, 3, COAT); v.both(2, 2, 20, 32, 3, 3, COAT_DARK)
v.both(0, 6, 18, 19, -4, 3, LEATHER); v.box(-1, 0, 18, 19, 4, 4, METAL)
v.both(4, 5, 20, 32, 4, 4, LEATHER)
v.box(-5, -4, 26, 27, 4, 4, METAL)
v.both(0, 2, 32, 34, -2, 1, SKIN_DARK)
# Atki
v.both(0, 6, 32, 34, -5, 4, SCARF); v.both(6, 6, 32, 34, 4, 4, None); v.both(6, 6, 32, 34, -5, -5, None)
v.box(1, 3, 25, 32, 5, 5, SCARF); v.box(1, 3, 25, 26, 5, 5, SCARF_LIGHT); v.box(1, 3, 32, 34, 5, 5, SCARF)
# Sirt cantasi ve uyku tulumu
v.both(0, 5, 20, 29, -9, -4, LEATHER); v.both(0, 5, 25, 29, -10, -10, LEATHER_LIGHT); v.box(-1, 0, 24, 25, -11, -11, METAL)
v.both(1, 4, 20, 23, -10, -10, LEATHER_LIGHT)
v.both(0, 7, 30, 33, -9, -6, ROLL); v.both(4, 4, 30, 33, -10, -10, LEATHER); v.both(4, 4, 34, 34, -9, -6, LEATHER); v.both(7, 7, 31, 32, -8, -7, SCARF_LIGHT)

v = G["head"]
v.both(0, 5, 35, 45, -6, 5, SKIN)
v.both(5, 5, 35, 35, 5, 5, None)
v.both(6, 6, 39, 41, -1, 0, SKIN_DARK)
v.both(0, 4, 35, 35, 5, 5, SKIN_DARK)
v.both(3, 3, 39, 41, 5, 5, WHITE); v.both(2, 2, 39, 41, 5, 5, EYES)
v.both(2, 4, 43, 43, 5, 5, BROW)
v.both(3, 4, 37, 38, 5, 5, CHEEK)
v.both(0, 0, 38, 39, 6, 6, SKIN_DARK)
v.both(0, 1, 36, 36, 5, 5, MOUTH)
# Sac: arkasi uzun, onde yana taranmis percem, ustte tutamlar
v.both(0, 6, 45, 47, -7, 5, HAIR); v.both(6, 6, 47, 47, -7, 5, None)
v.both(0, 6, 37, 45, -7, -5, HAIR); v.both(0, 4, 36, 36, -7, -6, HAIR)
v.both(6, 6, 42, 45, -7, 3, HAIR); v.both(6, 6, 40, 41, 2, 2, HAIR)
v.box(-7, 6, 45, 46, 6, 6, HAIR); v.box(-5, 4, 47, 47, 6, 6, HAIR)
for x0, x1, y in ((-6, -5, 43), (-4, -2, 44), (0, 2, 44), (1, 1, 43), (4, 5, 42)): v.box(x0, x1, y, 44, 6, 6, HAIR)
for x0, x1, z0, z1 in ((-5, -2, 0, 4), (0, 3, 2, 5), (3, 5, -4, 0), (-3, 1, -5, -2), (-6, -5, -5, -3)): v.box(x0, x1, 48, 48, z0, z1, HAIR)

# ---- Izgara -> kutular (her nesne disbukey bir kutu; gorunmeyen yuzler atilir)
N6 = ((1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1))
def cells(lo, hi): return ((x, y, z) for x in range(lo[0], hi[0] + 1) for y in range(lo[1], hi[1] + 1) for z in range(lo[2], hi[2] + 1))
def boxes(v):
    inner = {k for k in v if all((k[0] + a, k[1] + b, k[2] + c) in v for a, b, c in N6)}
    used = set()
    for k in sorted(v, key=lambda k: (k[1], k[2], k[0])):
        if k in used or k in inner: continue
        c = v[k]
        best = None
        for order in ((0, 1, 2), (1, 0, 2), (2, 1, 0), (0, 2, 1), (1, 2, 0), (2, 0, 1)):
            lo, hi = list(k), list(k)
            for ax in order:
                for end, d in ((hi, 1), (lo, -1)):
                    while hi[ax] - lo[ax] < CELL - 1:
                        a, b = lo[:], hi[:]
                        a[ax] = b[ax] = end[ax] + d
                        if not all(q in v and q not in used and (q in inner or v[q] == c) for q in cells(a, b)): break
                        end[ax] += d
            n = sum(q not in inner for q in cells(lo, hi))
            if best is None or n > best[0]: best = (n, lo, hi)
        _, lo, hi = best
        used.update(cells(lo, hi))
        yield c, lo, hi

count = 0
for bone, v in G.items():
    for c, lo, hi in boxes(v):
        a, b = [q * S for q in lo], [(q + 1) * S for q in hi]
        mid = Vector([(p + q) / 2 for p, q in zip(a, b)])
        corner = [(x, y, z) for x in (0, 1) for y in (0, 1) for z in (0, 1)]
        verts = [B(Vector([(a, b)[k[i]][i] for i in range(3)]) - mid) for k in corner]
        faces, uvs = [], []
        for n in N6:
            ax = next(i for i in range(3) if n[i])
            la, ha = lo[:], hi[:]
            la[ax] = ha[ax] = (hi if n[ax] > 0 else lo)[ax]
            if all((q[0] + n[0], q[1] + n[1], q[2] + n[2]) in v for q in cells(la, ha)): continue
            # Yuzun yatay (u) ve dikey (w) eksenleri; bir voxel = bir piksel
            u, w = {0: (2, 1), 1: (0, 2), 2: (0, 1)}[ax]
            f = [i for i, k in enumerate(corner) if k[ax] == (n[ax] > 0)]
            f.sort(key=lambda i: (0, 1, 3, 2)[corner[i][u] + 2 * corner[i][w]])
            p = [verts[i] for i in f]
            if (p[1] - p[0]).cross(p[2] - p[0]).dot(B(n)) < 0: f.reverse()
            size = {u: hi[u] - lo[u] + 1, w: hi[w] - lo[w] + 1}
            off = {i: min((lo[i] + 5 * ax) % CELL, CELL - size[i]) for i in (u, w)}
            def at(i, ax_, cell):
                e = corner[i][ax_]
                return cell * CELL + off[ax_] + (size[ax_] - .02 if e else .02)
            faces.append(f)
            uvs += [(at(i, u, c % 8) / SIDE, 1 - at(i, w, c // 8) / SIDE) for i in f]
        if not faces: continue
        count += 1
        me = bpy.data.meshes.new(NAMES[c])
        me.from_pydata(verts, [], faces)
        for l, q in zip(me.uv_layers.new(name="uv").data, uvs): l.uv = q
        me.materials.append(mat)
        ob = bpy.data.objects.new(f"{bone}.{count:03d}.{NAMES[c]}", me)
        scene.collection.objects.link(ob)
        ob.parent, ob.parent_type, ob.parent_bone = arm, "BONE", bone
        bpy.context.view_layer.update()
        ob.matrix_world = Matrix.Translation(B(mid))

bpy.ops.wm.save_as_mainfile(filepath=os.path.join(HERE, "player.blend"), compress=True)
print("KURULDU", count, "kutu")
