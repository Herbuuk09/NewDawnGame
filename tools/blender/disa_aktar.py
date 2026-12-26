"""player.blend -> assets/models/player.bbmodel (+ textures/player.png)

    blender --background tools/blender/player.blend --python tools/blender/disa_aktar.py

Her nesne bagli oldugu kemigin (iskelet) grubuna ayri bir mesh olarak yazilir.
Oyun yuzlerin yonunu nesnenin ortasindan bulur: nesneler disbukey olmali
(girintili parcalari ayri nesnelere bol). Onizleme: sona `-- onizle <png>`.
"""
import bpy, base64, json, os, struct, sys, zlib
from mathutils import Vector

HERE = os.path.dirname(os.path.abspath(__file__))
MODELS = os.path.normpath(os.path.join(HERE, "..", "..", "assets", "models"))
arm = next(o for o in bpy.data.objects if o.type == "ARMATURE")
img = next(i for i in bpy.data.images if i.name.startswith("player"))
W, H = img.size
seq = 0
def uid():
    global seq
    seq += 1
    return f"b1e4de50-0000-4000-8000-{seq:012x}"
def num(v): return round(v, 4) + 0.0
# Blender (onu -Y) -> Blockbench pikseli (onu -Z)
def bb(v): return [num(-v.x * 16), num(v.z * 16), num(v.y * 16)]

deps = bpy.context.evaluated_depsgraph_get()
elements, tris = [], 0
owned = {}
for ob in sorted((o for o in bpy.data.objects if o.type == "MESH"), key=lambda o: o.name):
    ev = ob.evaluated_get(deps)
    me = ev.to_mesh()
    origin = ob.matrix_world.translation
    o = bb(origin)
    verts = {f"v{i}": [num(a - c) for a, c in zip(bb(ob.matrix_world @ v.co), o)] for i, v in enumerate(me.vertices)}
    uv = me.uv_layers.active.data
    faces = {}
    for p in me.polygons:
        loops = list(p.loop_indices)
        # Oyun en fazla 4 koseli yuz okur: buyukleri yelpaze gibi bol
        parts = [loops] if len(loops) <= 4 else [[loops[0], loops[i], loops[i + 1]] for i in range(1, len(loops) - 1)]
        for ls in parts:
            keys = [f"v{me.loops[l].vertex_index}" for l in ls]
            faces[f"f{len(faces)}"] = {
                "uv": {k: [num(uv[l].uv.x * W), num((1 - uv[l].uv.y) * H)] for k, l in zip(keys, ls)},
                "vertices": keys, "texture": 0}
            tris += len(ls) - 2
    ev.to_mesh_clear()
    e = {"name": ob.name.split(".")[-1], "color": 0, "origin": o, "rotation": [0, 0, 0], "export": True,
         "visibility": True, "locked": False, "render_order": "default", "allow_mirror_modeling": True,
         "vertices": verts, "faces": faces, "type": "mesh", "uuid": uid()}
    elements.append(e)
    owned.setdefault(ob.parent_bone or None, []).append(e["uuid"])

def group(b):
    return {"name": b.name, "origin": bb(arm.matrix_world @ b.head_local), "color": 0, "uuid": uid(), "export": True,
            "mirror_uv": False, "isOpen": True, "locked": False, "visibility": True, "autouv": 0,
            "children": owned.get(b.name, []) + [group(c) for c in b.children]}
outliner = [group(b) for b in arm.data.bones if b.parent is None] + owned.get(None, [])

# PNG: pikseller aynen (renk yonetimi karismasin)
px = [max(0, min(255, round(v * 255))) for v in img.pixels[:]]
rows = b"".join(b"\0" + bytes(px[(H - 1 - y) * W * 4:(H - y) * W * 4]) for y in range(H))
def chunk(t, d): return struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d))
png = (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", W, H, 8, 6, 0, 0, 0))
       + chunk(b"IDAT", zlib.compress(rows, 9)) + chunk(b"IEND", b""))
doc = {"meta": {"format_version": "4.10", "model_format": "free", "box_uv": False}, "name": "player",
       "model_identifier": "", "resolution": {"width": W, "height": H}, "elements": elements, "outliner": outliner,
       "textures": [{"name": "player.png", "path": "", "folder": "", "namespace": "", "id": "0", "width": W, "height": H,
                     "uv_width": W, "uv_height": H, "particle": False, "render_mode": "default", "render_sides": "auto",
                     "visible": True, "internal": True, "saved": True, "uuid": uid(),
                     "source": "data:image/png;base64," + base64.b64encode(png).decode()}]}
with open(os.path.join(MODELS, "player.bbmodel"), "w", encoding="utf-8", newline="\n") as f:
    json.dump(doc, f, separators=(",", ":"))
with open(os.path.join(MODELS, "textures", "player.png"), "wb") as f:
    f.write(png)
print("YAZILDI", len(elements), "parca", tris, "ucgen")

if "onizle" in sys.argv:
    import math
    out = sys.argv[sys.argv.index("onizle") + 1]
    s = bpy.context.scene
    s.render.engine, s.cycles.samples, s.cycles.device = "CYCLES", 24, "CPU"
    s.render.resolution_x, s.render.resolution_y = 1100, 900
    s.view_settings.view_transform = "Standard"
    w = bpy.data.worlds.new("w"); s.world = w; w.use_nodes = True
    w.node_tree.nodes["Background"].inputs[0].default_value = (.55, .65, .8, 1)
    sun = bpy.data.objects.new("sun", bpy.data.lights.new("sun", "SUN")); sun.data.energy = 2.6
    sun.rotation_euler = (math.radians(45), 0, math.radians(-30)); s.collection.objects.link(sun)
    # Onden ve arkadan yan yana: kopya
    cam = bpy.data.objects.new("cam", bpy.data.cameras.new("cam")); s.collection.objects.link(cam); s.camera = cam
    cam.data.type, cam.data.ortho_scale = "ORTHO", 2.5
    for i, a in enumerate((28, 205)):
        d = Vector((math.sin(math.radians(a)), -math.cos(math.radians(a)), .28)).normalized()
        cam.location = Vector((0, 0, .95)) + d * 6
        cam.rotation_euler = (-d).to_track_quat("-Z", "Y").to_euler()
        s.render.filepath = f"{out}_{i}.png"
        bpy.ops.render.render(write_still=True)
