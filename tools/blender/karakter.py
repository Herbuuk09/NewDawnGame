"""Oyuncu karakterini Blender'da kurar ve player.blend olarak kaydeder.

    blender --background --factory-startup --python tools/blender/karakter.py

Olcu blok (1 birim = 1 blok). Blender'da onu -Y, yukari +Z, karakterin solu +X.
Kemik adlari ve yerleri oyunun animasyonlariyla ayni (src/character.rs).
Elle duzenledikten sonra disa_aktar.py ile oyuna alinir.
"""
import bpy, os, math
from mathutils import Vector, Matrix, Euler

HERE = os.path.dirname(os.path.abspath(__file__))
bpy.ops.wm.read_factory_settings(use_empty=True)
scene = bpy.context.scene

# ---- Palet: src/mobs/builtin.rs player_palette ile ayni sira ve renkler
SKIN, HAND, NOSE, HAIR, BROW, SHIRT, CUFF, PANTS, SHOES, EYES, WHITE, BELT, BUCKLE, MOUTH, SOLE, HAIR_LIGHT = range(16)
NAMES = ["skin", "hand", "nose", "hair", "brow", "shirt", "cuff", "pants", "shoes", "eyes", "eye_white", "belt",
         "buckle", "mouth", "sole", "hair_light"]
def dark(c, f): return tuple(min(255, round(v * f)) for v in c)
skin, hair, shirt, pants, shoes, eyes = (230, 184, 143), (36, 26, 20), (230, 122, 46), (92, 87, 61), (77, 46, 26), (61, 122, 77)
PALETTE = [skin, dark(skin, .93), dark(skin, .9), hair, dark(hair, .9), shirt, (173, 92, 35), pants, shoes, eyes,
           (255, 255, 255), (66, 43, 26), (217, 184, 89), (140, 77, 66), (209, 199, 179), dark(hair, 1.7)]

img = bpy.data.images.new("player", 16, 16, alpha=True)
px = [1.0] * (16 * 16 * 4)
for i, c in enumerate(PALETTE):
    for y in range(4):
        for x in range(4):
            # Blender'da ilk satir alttadir
            k = ((15 - (i // 4 * 4 + y)) * 16 + i % 4 * 4 + x) * 4
            px[k:k + 4] = [c[0] / 255, c[1] / 255, c[2] / 255, 1.0]
img.pixels = px
img.pack()
mat = bpy.data.materials.new("palet")
mat.use_nodes = True
nt = mat.node_tree
tex = nt.nodes.new("ShaderNodeTexImage")
tex.image, tex.interpolation = img, "Closest"
bsdf = next(n for n in nt.nodes if n.type == "BSDF_PRINCIPLED")
bsdf.inputs["Roughness"].default_value = 0.85
nt.links.new(tex.outputs["Color"], bsdf.inputs["Base Color"])

# ---- Iskelet (oyun ekseni: x sol, y yukari, z ileri)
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

# ---- Parca: pahli, istenirse alta / uste dogru daralan, dondurulebilen kutu
count = 0
def part(bone, lo, hi, color, bevel=0.0, seg=1, top=(1, 1), bottom=(1, 1), rot=(0, 0, 0)):
    """lo / hi kemige gore (oyun ekseni). top / bottom: ust / alt yuzun (x, z) olcegi."""
    global count
    count += 1
    origin = Vector(BONES[bone][0])
    c = (Vector(lo) + Vector(hi)) / 2
    h = (Vector(hi) - Vector(lo)) / 2
    verts = []
    for y in (-1, 1):
        s = top if y > 0 else bottom
        for x, z in ((-1, -1), (1, -1), (1, 1), (-1, 1)):
            verts.append(Vector((x * h.x * s[0], y * h.y, z * h.z * s[1])))
    r = Euler([math.radians(a) for a in rot]).to_matrix()
    me = bpy.data.meshes.new(NAMES[color])
    me.from_pydata([B(v) for v in verts], [], [(0, 1, 2, 3), (4, 7, 6, 5), (0, 4, 5, 1), (1, 5, 6, 2), (2, 6, 7, 3), (3, 7, 4, 0)])
    ob = bpy.data.objects.new(f"{bone}.{count:02d}.{NAMES[color]}", me)
    scene.collection.objects.link(ob)
    bpy.context.view_layer.objects.active = ob
    ob.select_set(True)
    bpy.ops.object.mode_set(mode="EDIT")
    bpy.ops.mesh.select_all(action="SELECT")
    bpy.ops.mesh.normals_make_consistent(inside=False)
    bpy.ops.object.mode_set(mode="OBJECT")
    # Kucuk ayrintilarda pah gorunmez, ucgen harcar
    if bevel > .008:
        m = ob.modifiers.new("pah", "BEVEL")
        m.width, m.segments, m.limit_method = bevel, seg, "NONE"
        bpy.ops.object.modifier_apply(modifier="pah")
    # Donme oyun ekseninde; mesh'e islenir
    q = Matrix(((1, 0, 0), (0, 0, -1), (0, 1, 0)))
    ob.data.transform((q @ r @ q.transposed()).to_4x4())
    ob.location = B(origin + c)
    uv = me.uv_layers.new(name="uv")
    for l in uv.data:
        l.uv = ((color % 4 * 4 + 2) / 16, 1 - (color // 4 * 4 + 2) / 16)
    me.materials.append(mat)
    ob.parent, ob.parent_type, ob.parent_bone = arm, "BONE", bone
    bpy.context.view_layer.update()
    ob.matrix_world = Matrix.Translation(B(origin + c))
    ob.select_set(False)

for side, n in ((1, "left"), (-1, "right")):
    # ---- Bacak: pantolon, dizde bolum, kivrik paca, bagcikli bot
    b = "leg_" + n
    part(b, (-.108, -.36, -.112), (.108, .015, .112), PANTS, .022, 1, bottom=(.94, .94))
    part(b, (-.100, -.575, -.104), (.100, -.33, .104), PANTS, .018, 1)
    part(b, (-.112, -.575, -.116), (.112, -.515, .116), PANTS, .014, 1)
    part(b, (-.100, -.665, -.108), (.100, -.555, .100), SHOES, .014, 1)
    part(b, (-.106, -.690, -.116), (.106, -.600, .178), SHOES, .030, 1, top=(.94, .86))
    part(b, (-.112, -.720, -.122), (.112, -.672, .186), SOLE, .012, 1)
    part(b, (-.045, -.612, .080), (.045, -.594, .128), BUCKLE, .005, 1, rot=(14, 0, 0))
    part(b, (-.045, -.585, .092), (.045, -.569, .112), BUCKLE, .005, 1)

    # ---- Kol: ceket kolu, sivanmis kol agzi, onkol, el ve basparmak
    b = "arm_" + n
    part(b, (-.105, -.300, -.108), (.105, .040, .108), SHIRT, .036, 2, bottom=(.93, .93))
    part(b, (-.110, -.350, -.110), (.110, -.275, .110), CUFF, .018, 1)
    part(b, (-.084, -.565, -.084), (.084, -.320, .084), SKIN, .020, 1, bottom=(.90, .90))
    part(b, (-.086, -.660, -.090), (.086, -.545, .090), HAND, .026, 1, bottom=(.90, .92))
    part(b, (-.030 - side * .050, -.635, .070), (.030 - side * .050, -.550, .122), HAND, .014, 1, rot=(-12, 0, 0))
    # Omuzda arma
    part(b, (side * .104 - .008, -.170, -.045), (side * .104 + .008, -.080, .045), WHITE)
    part(b, (side * .108 - .008, -.150, -.025), (side * .108 + .008, -.100, .025), CUFF)

# ---- Govde: acik ceket, beyaz tisort, yaka, kapuson, cepler, kemer
b = "body"
part(b, (-.226, .020, -.124), (.226, .390, .124), SHIRT, .026, 1, bottom=(.95, .95))
part(b, (-.236, .330, -.134), (.236, .655, .134), SHIRT, .042, 2, top=(.90, .86))
part(b, (-.062, .060, .100), (.062, .610, .138), WHITE, .008, 1)
for s in (1, -1):
    x = s * .078
    part(b, (x - .020, .055, .100), (x + .020, .600, .149), CUFF, .008, 1)
    part(b, (s * .155 - .050, .395, .110), (s * .155 + .050, .420, .150), CUFF, .008, 1)
    part(b, (s * .155 - .045, .300, .105), (s * .155 + .045, .400, .142), SHIRT, .008, 1)
    part(b, (s * .150 - .055, .110, .100), (s * .150 + .055, .128, .136), CUFF, .006, 1, rot=(0, 0, s * 24))
    # Yaka
    part(b, (s * .105 - .055, .585, -.020), (s * .105 + .055, .685, .140), SHIRT, .020, 1, rot=(0, 0, s * -14))
part(b, (-.150, .590, -.150), (.150, .690, -.060), SHIRT, .026, 1)
part(b, (-.150, .430, -.212), (.150, .650, -.105), SHIRT, .044, 1, bottom=(.70, .70))
part(b, (-.100, .560, -.200), (.100, .662, -.130), CUFF, .020, 1)
part(b, (-.080, .600, -.075), (.080, .730, .075), SKIN, .020, 1)
part(b, (-.234, .000, -.132), (.234, .068, .132), BELT, .012, 1)
part(b, (-.044, .008, .120), (.044, .062, .150), BUCKLE, .008, 1)
part(b, (-.024, .022, .140), (.024, .048, .155), BELT, .004, 1)
part(b, (.140, -.020, .080), (.215, .062, .158), BELT, .012, 1)

# ---- Kafa
b = "head"
part(b, (-.208, .030, -.205), (.208, .440, .200), SKIN, .045, 2, bottom=(.90, .92))
for s in (1, -1):
    part(b, (s * .215 - .020, .165, -.035), (s * .215 + .020, .255, .035), SKIN, .012, 1)
    x = s * .094
    part(b, (x - .050, .178, .180), (x + .050, .256, .206), WHITE, .006, 1)
    i = x - s * .010
    part(b, (i - .028, .178, .190), (i + .028, .252, .211), EYES, .005, 1)
    part(b, (i - .013, .192, .200), (i + .013, .232, .2145), HAIR, .003, 1)
    part(b, (i + .006, .226, .205), (i + .020, .242, .217), WHITE)
    part(b, (x - .058, .276, .185), (x + .058, .300, .216), BROW, .006, 1, rot=(0, 0, s * 5))
part(b, (-.028, .125, .185), (.028, .198, .236), NOSE, .010, 1, top=(.65, .45))
part(b, (-.055, .082, .180), (.055, .098, .2045), MOUTH, .003, 1)

# ---- Sac: kafayi saran kutle, yana taranmis percem, tutamlar
part(b, (-.230, .345, -.232), (.230, .480, .190), HAIR, .050, 2, top=(.90, .90))
part(b, (-.228, .110, -.240), (.228, .400, -.110), HAIR, .032, 1, bottom=(.84, .60))
for s in (1, -1):
    part(b, (s * .214 - .022, .235, -.180), (s * .214 + .022, .400, .110), HAIR, .012, 1)
    part(b, (s * .212 - .018, .165, .050), (s * .212 + .018, .300, .110), HAIR, .010, 1, bottom=(.6, .5))
for x, y, w, l, a, c in ((-.160, .388, .056, .115, -12, HAIR), (-.075, .392, .064, .130, -22, HAIR_LIGHT),
                         (.030, .394, .066, .126, -26, HAIR), (.130, .398, .060, .110, -30, HAIR_LIGHT),
                         (.195, .390, .040, .120, -10, HAIR)):
    part(b, (x - w, y - l / 2, .150), (x + w, y + l / 2, .246), c, .018, 1, bottom=(.45, .60), rot=(0, 0, a))
for x, z, w, l, a, t, c in ((-.110, .060, .070, .100, 20, 14, HAIR), (.040, .090, .075, .110, -18, 16, HAIR_LIGHT),
                            (.130, -.030, .065, .095, -26, 0, HAIR), (-.040, -.080, .080, .105, 12, -14, HAIR_LIGHT),
                            (-.140, -.110, .060, .085, 26, -18, HAIR), (.090, -.150, .065, .085, -16, -24, HAIR)):
    part(b, (x - w, .435, z - w), (x + w, .435 + l, z + w), c, .020, 1, top=(.35, .45), rot=(t, 0, a))

bpy.ops.wm.save_as_mainfile(filepath=os.path.join(HERE, "player.blend"), compress=True)
print("KURULDU", count, "parca")
