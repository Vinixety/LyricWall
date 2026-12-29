"""Builds the study room in Blender (pip install bpy) and renders its layers.

    python room.py <wide|tall> <layer> <out.png> [scale%] [samples]

Layers: plate (the room without the tonearm), bare (also no cover on the stand), light
(white card where covers go), arm (tonearm only, transparent), shadow (the room with
only the arm's shadow), full (everything, for looking at it).
"""
import json, math, sys
import bpy
from mathutils import Matrix, Vector

view, layer, out = sys.argv[1:4]
scale = int(sys.argv[4]) if len(sys.argv) > 4 else 100
samples = int(sys.argv[5]) if len(sys.argv) > 5 else 64

bpy.ops.wm.read_factory_settings(use_empty=True)
S = bpy.context.scene
C = bpy.context.collection

# ------------------------------------------------------------------ materials

def srgb(h):
    c = [int(h[i:i + 2], 16) / 255 for i in (0, 2, 4)]
    return [(v / 12.92 if v <= 0.04045 else ((v + 0.055) / 1.055) ** 2.4) for v in c] + [1]

def mat(name, color="808080", rough=0.5, metal=0.0, coat=0.0, spec=0.5):
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    b = m.node_tree.nodes["Principled BSDF"]
    b.inputs["Base Color"].default_value = srgb(color)
    b.inputs["Roughness"].default_value = rough
    b.inputs["Metallic"].default_value = metal
    b.inputs["Coat Weight"].default_value = coat
    b.inputs["Specular IOR Level"].default_value = spec
    return m, m.node_tree, b

def wood(name, dark, mid, light, along=0, rough=0.34, scale=1.0, coat=0.25, streaks=0.62, spec=0.5):
    """Long fibres along one axis, with darker streaks and pores."""
    m, t, b = mat(name, mid, rough, 0, coat, spec)
    n, l = t.nodes, t.links
    co = n.new("ShaderNodeTexCoord")
    def noise(sx, sy, sz, detail, distort):
        mp = n.new("ShaderNodeMapping")
        v = [sx, sy, sz]
        if along == 1:
            v = [sy, sx, sz]
        mp.inputs["Scale"].default_value = [q * scale for q in v]
        nz = n.new("ShaderNodeTexNoise")
        nz.inputs["Scale"].default_value = 1
        nz.inputs["Detail"].default_value = detail
        nz.inputs["Roughness"].default_value = 0.62
        nz.inputs["Distortion"].default_value = distort
        l.new(co.outputs["Object"], mp.inputs["Vector"])
        l.new(mp.outputs["Vector"], nz.inputs["Vector"])
        return nz.outputs["Fac"]
    broad = noise(0.9, 11, 11, 5, 0.9)
    fine = noise(5, 190, 190, 4, 0.1)
    pores = noise(16, 520, 520, 2, 0.0)
    def math_(op, a, x):
        k = n.new("ShaderNodeMath"); k.operation = op
        l.new(a, k.inputs[0])
        if isinstance(x, (int, float)): k.inputs[1].default_value = x
        else: l.new(x, k.inputs[1])
        return k.outputs[0]
    mixv = math_("ADD", math_("MULTIPLY", broad, streaks), math_("MULTIPLY", fine, 1 - streaks))
    r = n.new("ShaderNodeValToRGB")
    e = r.color_ramp.elements
    e[0].position, e[0].color = 0.33, srgb(dark)
    e[1].position, e[1].color = 0.68, srgb(light)
    k = e.new(0.50); k.color = srgb(mid)
    l.new(mixv, r.inputs["Fac"])
    l.new(r.outputs["Color"], b.inputs["Base Color"])
    l.new(math_("ADD", math_("MULTIPLY", fine, 0.22), rough - 0.10), b.inputs["Roughness"])
    bump = n.new("ShaderNodeBump")
    bump.inputs["Strength"].default_value = 0.10
    bump.inputs["Distance"].default_value = 0.0006
    l.new(math_("ADD", math_("MULTIPLY", fine, 0.6), math_("MULTIPLY", pores, 0.5)), bump.inputs["Height"])
    l.new(bump.outputs["Normal"], b.inputs["Normal"])
    return m

def glow(name, color, power):
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    b = m.node_tree.nodes["Principled BSDF"]
    b.inputs["Base Color"].default_value = [0, 0, 0, 1]
    b.inputs["Emission Color"].default_value = srgb(color)
    b.inputs["Emission Strength"].default_value = power
    return m

# ------------------------------------------------------------------ shapes

def add(mesh, name, m, loc=(0, 0, 0), rot=(0, 0, 0), parent=None):
    o = bpy.data.objects.new(name, mesh)
    C.objects.link(o)
    o.location, o.rotation_euler = loc, rot
    if m: mesh.materials.append(m)
    if parent: o.parent = parent
    return o

def bevel(o, w, seg=4):
    b = o.modifiers.new("b", "BEVEL"); b.width, b.segments = w, seg; b.limit_method = "ANGLE"
    for p in o.data.polygons: p.use_smooth = True
    return o

def box(name, size, m, loc=(0, 0, 0), rot=(0, 0, 0), parent=None, round=0.0):
    x, y, z = [s / 2 for s in size]
    v = [(sx * x, sy * y, sz * z) for sz in (-1, 1) for sx, sy in ((-1, -1), (1, -1), (1, 1), (-1, 1))]
    f = [(3, 2, 1, 0), (4, 5, 6, 7), (0, 1, 5, 4), (1, 2, 6, 5), (2, 3, 7, 6), (3, 0, 4, 7)]
    me = bpy.data.meshes.new(name); me.from_pydata(v, [], f)
    o = add(me, name, m, loc, rot, parent)
    return bevel(o, round) if round else o

def lathe(name, profile, m, loc=(0, 0, 0), rot=(0, 0, 0), parent=None, n=160, ribs=0, depth=0.0):
    """Spins (radius, height) points around the z axis."""
    v, f = [], []
    for i in range(n):
        a = math.tau * i / n
        for r, z in profile:
            k = r * (1 + depth * math.cos(ribs * a)) if ribs and r > 0.02 else r
            v.append((k * math.cos(a), k * math.sin(a), z))
    p = len(profile)
    for i in range(n):
        for j in range(p - 1):
            a, b = i * p + j, ((i + 1) % n) * p + j
            f.append((a, b, b + 1, a + 1))
    me = bpy.data.meshes.new(name); me.from_pydata(v, [], f)
    me.validate()
    for q in me.polygons: q.use_smooth = True
    o = add(me, name, m, loc, rot, parent)
    try:
        s = o.modifiers.new("n", "EDGE_SPLIT"); s.split_angle = math.radians(35)
    except Exception: pass
    return o

def tube(name, pts, r, m, parent=None, loc=(0, 0, 0)):
    c = bpy.data.curves.new(name, "CURVE"); c.dimensions = "3D"
    c.bevel_depth, c.bevel_resolution, c.use_fill_caps = r, 8, True
    s = c.splines.new("BEZIER"); s.bezier_points.add(len(pts) - 1)
    for b, p in zip(s.bezier_points, pts):
        b.co = p; b.handle_left_type = b.handle_right_type = "AUTO"
    o = bpy.data.objects.new(name, c); C.objects.link(o)
    o.data.materials.append(m); o.location = loc
    if parent: o.parent = parent
    return o

def empty(name, loc=(0, 0, 0), rot=(0, 0, 0)):
    o = bpy.data.objects.new(name, None); C.objects.link(o)
    o.location, o.rotation_euler = loc, rot
    return o

# ------------------------------------------------------------------ where things are (metres; the app uses the same numbers)

WALL = 0.50
STAND = dict(x=-0.405, y=0.21, yaw=math.radians(9), lean=math.radians(9))
COVER = 0.315
DECK = dict(x=0.035, y=0.15, yaw=math.radians(-2))
DISC = dict(x=-0.052, y=0.0, z=0.1005, r=0.1505, label=0.0505)       # inside the deck
PIVOT = dict(x=0.150, y=0.105, z=0.128)                              # inside the deck
LAMP = dict(x=0.505, y=0.32)
PILE = dict(x=0.455, y=0.005, size=COVER)
if view == "tall":
    # Upright screens: the same things, one in front of the other.
    STAND.update(x=-0.105, y=0.33)
    DECK.update(x=0.012, y=-0.035)
    LAMP.update(x=0.215, y=0.36)
    PILE.update(x=0.03, y=-0.44)

# ------------------------------------------------------------------ room

desk = wood("desk", "3d1a10", "632b1b", "7c3f28", rough=0.62, coat=0.0, scale=2.6, streaks=0.42, spec=0.28)
box("Desk", (6, 1.6, 0.05), desk, (0, WALL - 0.8, -0.025))

plaster, t, b = mat("wall", "dccab0", 0.92, spec=0.2)
nz = t.nodes.new("ShaderNodeTexNoise"); nz.inputs["Scale"].default_value = 38; nz.inputs["Detail"].default_value = 6
bp = t.nodes.new("ShaderNodeBump"); bp.inputs["Strength"].default_value = 0.05; bp.inputs["Distance"].default_value = 0.004
t.links.new(nz.outputs["Fac"], bp.inputs["Height"]); t.links.new(bp.outputs["Normal"], b.inputs["Normal"])
box("Wall", (8, 0.1, 5), plaster, (0, WALL + 0.05, 1.5))

# Picture on the wall: hills under a pale moon, glowing softly from behind.
frame_wood = wood("framewood", "1c0d08", "2f170d", "45230f", rough=0.4)
FX, FZ, FW, FH = (0.205 if view == "wide" else 0.9), 0.605, 0.42, 0.40
for sx, sz, w, h in ((0, 0.5, FW, 0.02), (0, -0.5, FW, 0.02), (-0.5, 0, 0.02, FH - 0.02), (0.5, 0, 0.02, FH - 0.02)):
    box("Frame", (w, 0.028, h), frame_wood, (FX + sx * (FW - 0.02), WALL - 0.030, FZ + sz * (FH - 0.02)), round=0.002)
box("Mat", (FW - 0.03, 0.004, FH - 0.03), mat("matboard", "cfc4b2", 0.9)[0], (FX, WALL - 0.026, FZ))
art, t, b = mat("art", "7c6a55", 0.6)
co = t.nodes.new("ShaderNodeTexCoord"); sep = t.nodes.new("ShaderNodeSeparateXYZ")
t.links.new(co.outputs["Object"], sep.inputs["Vector"])
box("Print", (FW - 0.13, 0.002, FH - 0.13), art, (FX, WALL - 0.0295, FZ))
def flat(name, pts, color, y):
    me = bpy.data.meshes.new(name); me.from_pydata([(x, 0, z) for x, z in pts], [], [tuple(range(len(pts)))])
    add(me, name, mat(name, color, 0.7)[0], (FX, y, FZ))
pw, ph = (FW - 0.13) / 2, (FH - 0.13) / 2
flat("moon", [(-0.045 + 0.030 * math.cos(a * math.tau / 48), 0.050 + 0.030 * math.sin(a * math.tau / 48)) for a in range(48)], "d9c7a6", WALL - 0.0306)
for k, (h, c) in enumerate(((0.000, "5b5148"), (-0.040, "3c3632"), (-0.085, "201d1c"))):
    top = [(-pw + 2 * pw * i / 40, h + 0.018 * math.sin(i * 0.23 + k * 2.1) + 0.010 * math.sin(i * 0.51 + k)) for i in range(41)]
    flat(f"hill{k}", [(-pw, -ph)] + [(pw, -ph)] + top[::-1], c, WALL - 0.0308 - k * 0.0002)
led = glow("led", "ffab6c", 9.0)
for sx in (-1, 1):
    box("Led", (0.004, 0.004, FH - 0.06), led, (FX + sx * (FW / 2 - 0.018), WALL - 0.010, FZ))
box("Led", (FW - 0.06, 0.004, 0.004), led, (FX, WALL - 0.010, FZ - FH / 2 + 0.018))

# ------------------------------------------------------------------ cover stand

oak = wood("oak", "4a2412", "74401f", "935a30", rough=0.42)
stand = empty("stand", (STAND["x"], STAND["y"], 0), (0, 0, STAND["yaw"]))
ledge = 0.021
box("Ledge", (0.345, 0.075, 0.016), oak, (0, 0.010, 0.008), parent=stand, round=0.003)
box("Lip", (0.345, 0.011, 0.024), oak, (0, -0.022, 0.012), parent=stand, round=0.003)
back = empty("back", (0, -0.008, 0.0165), (-STAND["lean"], 0, 0)); back.parent = stand
box("Rest", (0.05, 0.012, 0.22), oak, (0, 0.016, 0.11), parent=back, round=0.003)
grey, t, b = mat("sleeve", "6f6a66", 0.45)
white = mat("white", "f2f2f2", 0.75)[0]
grow = 1.05 if layer == "light" else 1.0
sleeve = box("Sleeve", (COVER * grow, 0.004, COVER * grow), white if layer == "light" else grey, (0, 0.002, COVER / 2), parent=back, round=0.0008)
if layer == "bare":
    bpy.data.objects.remove(sleeve)
if layer == "light":
    # Paper where the finished records pile up.
    box("Sheet", (0.75, 0.60, 0.001), white, (PILE["x"], PILE["y"] - 0.02, 0.006))

# ------------------------------------------------------------------ record player

deck = empty("deck", (DECK["x"], DECK["y"], 0), (0, 0, DECK["yaw"]))
walnut = wood("walnut", "20100a", "3a1f12", "54301c", rough=0.45)
cream = mat("cream", "d8c9ad", 0.42, coat=0.15)[0]
rubber = mat("rubber", "0c0b0b", 0.6)[0]
alu, t, b = mat("alu", "c8c4bd", 0.26, 1.0)
brass = mat("brass", "b98a48", 0.24, 1.0)[0]
dark = mat("dark", "121112", 0.35, 0.2)[0]
for sx in (-1, 1):
    for sy in (-1, 1):
        lathe("Foot", [(0, 0), (0.017, 0), (0.017, 0.012), (0, 0.012)], rubber, (sx * 0.17, sy * 0.125, 0), parent=deck)
box("Base", (0.430, 0.340, 0.046), walnut, (0, 0, 0.035), parent=deck, round=0.003)
box("Top", (0.434, 0.344, 0.018), cream, (0, 0, 0.0665), parent=deck, round=0.004)
prof = [(0, 0.0755), (0.143, 0.0755), (0.143, 0.078)]
for i in range(4):
    z = 0.078 + i * 0.0050
    prof += [(0.1500, z), (0.1512, z + 0.0008), (0.1512, z + 0.0034), (0.1500, z + 0.0042), (0.1484, z + 0.0046)]
prof += [(0.1484, 0.0985), (0, 0.0985)]
lathe("Platter", prof, alu, (DISC["x"], DISC["y"], 0), parent=deck, n=256)

vinyl, t, b = mat("vinyl", "070606", 0.30, spec=0.6)
n, l = t.nodes, t.links
co = n.new("ShaderNodeTexCoord"); ln = n.new("ShaderNodeVectorMath"); ln.operation = "LENGTH"
sp = n.new("ShaderNodeSeparateXYZ"); cb = n.new("ShaderNodeCombineXYZ")
l.new(co.outputs["Object"], sp.inputs[0]); l.new(sp.outputs[0], cb.inputs[0]); l.new(sp.outputs[1], cb.inputs[1])
l.new(cb.outputs[0], ln.inputs[0])
nz = n.new("ShaderNodeTexNoise"); nz.noise_dimensions = "1D"; nz.inputs["Scale"].default_value = 620; nz.inputs["Detail"].default_value = 3
l.new(ln.outputs["Value"], nz.inputs["W"])
mp = n.new("ShaderNodeMapRange"); mp.inputs["To Min"].default_value = 0.17; mp.inputs["To Max"].default_value = 0.40
l.new(nz.outputs["Fac"], mp.inputs["Value"]); l.new(mp.outputs[0], b.inputs["Roughness"])
b.inputs["Anisotropic"].default_value = 0.85
tg = n.new("ShaderNodeTangent"); tg.direction_type = "RADIAL"; tg.axis = "Z"
l.new(tg.outputs[0], b.inputs["Tangent"])
z = DISC["z"]
R = DISC["r"]
lathe("Record", [(0, z), (0.0525, z), (0.0535, z - 0.0003), (0.0585, z - 0.0003), (0.0590, z), (R - 0.004, z), (R - 0.001, z - 0.0004), (R, z - 0.0012), (R - 0.001, z - 0.0020), (0, z - 0.0020)],
      vinyl, (DISC["x"], DISC["y"], 0), parent=deck, n=256)
lathe("Label", [(0, z + 0.0002), (DISC["label"] * (1.04 if layer == "light" else 1), z + 0.0002)], white if layer == "light" else mat("label", "8a8178", 0.6)[0], (DISC["x"], DISC["y"], 0), parent=deck)
if layer != "light":
    lathe("Spindle", [(0.0034, z), (0.0034, z + 0.008), (0.0024, z + 0.0100), (0, z + 0.0104)], alu, (DISC["x"], DISC["y"], 0), parent=deck)

lathe("Knob", [(0.0, 0.0905), (0.0105, 0.0905), (0.0115, 0.0895), (0.0120, 0.0755)], brass, (0.172, -0.128, 0), parent=deck)
lathe("Button", [(0.0, 0.0785), (0.0045, 0.0785), (0.0048, 0.0755)], dark, (0.138, -0.132, 0), parent=deck)

px, py, pz = PIVOT["x"], PIVOT["y"], PIVOT["z"]
lathe("Collar", [(0, 0.100), (0.0215, 0.100), (0.0225, 0.099), (0.0225, 0.0755)], dark, (px, py, 0), parent=deck)
lathe("Post", [(0, 0.121), (0.0135, 0.121), (0.0145, 0.120), (0.0145, 0.100)], alu, (px, py, 0), parent=deck)

# The arm points at the middle of the grooves; the app turns it from there.
dx, dy = DISC["x"] - px, DISC["y"] - py
dist, reach, play = math.hypot(dx, dy), 0.212, 0.105
turn = math.acos((dist ** 2 + reach ** 2 - play ** 2) / (2 * dist * reach))
aim = math.atan2(dy, dx) + turn
arm = empty("arm", (px, py, pz), (0, 0, aim)); arm.parent = deck
parts = []
dip = DISC["z"] + 0.0085 - pz
parts.append(tube("ArmTube", [(-0.052, 0, 0.0015), (0.0, 0, 0.0), (0.09, 0.003, dip * 0.40), (0.165, 0.006, dip * 0.82), (reach - 0.020, 0.0018, dip)], 0.0036, brass, arm))
parts.append(lathe("Hub", [(0, 0.0125), (0.0085, 0.0125), (0.0095, 0.0115), (0.0095, -0.0065), (0, -0.0065)], alu, (0, 0, 0), parent=arm))
w = lathe("Weight", [(0, -0.017), (0.0145, -0.017), (0.0155, -0.016), (0.0155, 0.016), (0.0145, 0.017), (0, 0.017)], brass, (-0.048, 0, 0.0015), (0, math.pi / 2, 0), parent=arm)
parts.append(w)
parts.append(box("Shell", (0.034, 0.0145, 0.0045), dark, (reach - 0.008, 0, dip), (0, 0, math.radians(-14)), parent=arm, round=0.001))
parts.append(box("Cartridge", (0.021, 0.0135, 0.0075), mat("cart", "8a2a1c", 0.4)[0], (reach - 0.005, -0.0005, dip - 0.0052), (0, 0, math.radians(-14)), parent=arm, round=0.001))

# ------------------------------------------------------------------ lamp

bronze = mat("bronze", "4a3018", 0.30, 1.0)[0]
lx, ly = LAMP["x"], LAMP["y"]
lathe("LampBase", [(0, 0), (0.050, 0), (0.052, 0.003), (0.050, 0.010), (0.036, 0.021), (0.021, 0.040), (0.0165, 0.062), (0.0185, 0.082), (0.028, 0.095), (0.0290, 0.100), (0, 0.100)], bronze, (lx, ly, 0))
lathe("Socket", [(0.0135, 0.100), (0.0135, 0.148), (0.0110, 0.152), (0, 0.152)], brass, (lx, ly, 0))
glass = bpy.data.materials.new("glass"); glass.use_nodes = True
t = glass.node_tree; t.nodes.clear()
o_ = t.nodes.new("ShaderNodeOutputMaterial"); tr = t.nodes.new("ShaderNodeBsdfTransparent"); gl = t.nodes.new("ShaderNodeBsdfGlossy"); tl = t.nodes.new("ShaderNodeBsdfTranslucent")
tr.inputs[0].default_value = srgb("ffcf96"); gl.inputs["Roughness"].default_value = 0.08; tl.inputs[0].default_value = srgb("ffb869")
fr = t.nodes.new("ShaderNodeLayerWeight"); fr.inputs[0].default_value = 0.35
m1 = t.nodes.new("ShaderNodeMixShader"); m2 = t.nodes.new("ShaderNodeMixShader"); m1.inputs[0].default_value = 0.16
t.links.new(tr.outputs[0], m1.inputs[1]); t.links.new(tl.outputs[0], m1.inputs[2])
ml = t.nodes.new("ShaderNodeMath"); ml.operation = "MULTIPLY"; ml.inputs[1].default_value = 0.55; t.links.new(fr.outputs["Facing"], ml.inputs[0])
t.links.new(ml.outputs[0], m2.inputs[0]); t.links.new(m1.outputs[0], m2.inputs[1]); t.links.new(gl.outputs[0], m2.inputs[2]); t.links.new(m2.outputs[0], o_.inputs[0])
dome = [(0.0295, 0.098), (0.047, 0.104), (0.0565, 0.118), (0.0590, 0.140), (0.0590, 0.255), (0.0565, 0.275), (0.0490, 0.291), (0.035, 0.302), (0.016, 0.307), (0, 0.308)]
lathe("Shade", dome, glass, (lx, ly, 0), n=360, ribs=30, depth=0.012)
bulb = [(0.0095, 0.150), (0.0115, 0.160), (0.0185, 0.182), (0.0215, 0.203), (0.0195, 0.224), (0.0120, 0.240), (0, 0.246)]
lathe("Bulb", bulb, glow("bulb", "ffb468", 34.0), (lx, ly, 0))

# ------------------------------------------------------------------ light

def light(kind, name, loc, power, color, size=0.1, target=None, shape=None):
    d = bpy.data.lights.new(name, kind); d.energy = power; d.color = srgb(color)[:3]
    if kind == "AREA":
        d.size = size
        if shape: d.shape, d.size_y = "RECTANGLE", shape
    else: d.shadow_soft_size = size
    o = bpy.data.objects.new(name, d); C.objects.link(o); o.location = loc
    if target: o.rotation_euler = (Vector(target) - Vector(loc)).to_track_quat("-Z", "Y").to_euler()
    o.visible_camera = False
    return o

light("POINT", "LampLight", (lx, ly, 0.205), 6.0, "ffb878", 0.030)
light("AREA", "Fill", (-0.5, -1.5, 1.9), 34.0, "ffdfc2", 1.3, (0.0, 0.2, 0.1))
light("AREA", "Behind", (STAND["x"] - 0.02, WALL - 0.075, 0.06), 1.8, "ffab70", 0.30, (STAND["x"] - 0.04, WALL, 0.30), 0.02)
light("AREA", "Sheen", (-0.25, 0.10, 1.7), 7.0, "ffd9b4", 0.8, (0.0, 0.16, 0.1))
S.world = bpy.data.worlds.new("w"); S.world.use_nodes = True
S.world.node_tree.nodes["Background"].inputs[0].default_value = srgb("ffb27a"); S.world.node_tree.nodes["Background"].inputs[1].default_value = 0.018

# ------------------------------------------------------------------ camera

cam = bpy.data.cameras.new("cam"); co = bpy.data.objects.new("cam", cam); C.objects.link(co); S.camera = co
cam.sensor_fit = "VERTICAL"
if view == "wide":
    S.render.resolution_x, S.render.resolution_y = 3440, 1440
    co.location = (0.0, -1.95, 0.90); at = (0.0, WALL, 0.125); cam.sensor_height = 24; cam.lens = 71
else:
    S.render.resolution_x, S.render.resolution_y = 1440, 2560
    co.location = (0.0, -2.35, 1.12); at = (0.0, WALL, 0.190); cam.sensor_height = 24; cam.lens = 55
co.rotation_euler = (Vector(at) - co.location).to_track_quat("-Z", "Y").to_euler()
cam.dof.use_dof = False
S.render.resolution_percentage = scale

# ------------------------------------------------------------------ layers and output

if layer == "arm":
    S.render.film_transparent = True
    keep = {o.name for o in parts}
    for o in bpy.data.objects:
        if o.name not in keep: o.visible_camera = False
elif layer == "shadow":
    for o in parts: o.visible_camera = False
elif layer in ("plate", "light", "bare"):
    for o in parts: bpy.data.objects.remove(o)

S.render.engine = "CYCLES"
S.cycles.samples = samples
S.cycles.use_denoising = True
S.cycles.denoiser = "OPENIMAGEDENOISE"
S.cycles.max_bounces = 7
S.cycles.sample_clamp_indirect = 4
S.cycles.caustics_reflective = S.cycles.caustics_refractive = False
S.cycles.device = "CPU"
S.cycles.adaptive_threshold = 0.012
S.view_settings.view_transform = "AgX"
S.view_settings.look = "AgX - Medium High Contrast"
S.view_settings.exposure = 0.45
S.render.image_settings.file_format = "PNG"
S.render.image_settings.color_mode = "RGBA" if layer == "arm" else "RGB"
S.render.image_settings.color_depth = "8"
S.render.dither_intensity = 1.0
S.render.filepath = out
bpy.context.view_layer.update()

dg = bpy.context.evaluated_depsgraph_get()
P = co.calc_matrix_camera(dg, x=S.render.resolution_x, y=S.render.resolution_y) @ co.matrix_world.inverted()
def world(o): return [list(r) for r in o.matrix_world]
json.dump({"pile": PILE, "camera": [list(r) for r in P], "back": world(back), "deck": world(deck), "arm": world(arm), "aim": aim, "reach": reach},
          open(out.rsplit(".", 1)[0] + ".json", "w"), indent=1)
if samples > 0:
    bpy.ops.render.render(write_still=True)
