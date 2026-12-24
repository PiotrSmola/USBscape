"""Pictures of devices and sockets for the app, rendered with Blender.

    python -m venv blender && blender/bin/pip install bpy pillow
    blender/bin/python art/render.py app/assets/art [name...]

Everything is modelled here from simple solids, in millimetres where real
measures matter (the sockets). No downloaded models or textures.
"""
import math, os, sys
import bpy
import numpy as np
from mathutils import Vector

out = os.path.abspath(sys.argv[1])
only = sys.argv[2:]
os.makedirs(out, exist_ok=True)


def reset(size, samples):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    s = bpy.context.scene
    s.render.engine = "CYCLES"
    s.cycles.samples = samples
    s.cycles.use_denoising = True
    s.render.film_transparent = True
    s.render.resolution_x, s.render.resolution_y = size
    s.render.image_settings.file_format = "PNG"
    s.render.image_settings.color_mode = "RGBA"
    s.view_settings.view_transform = "Khronos PBR Neutral"
    w = bpy.data.worlds.new("w")
    s.world = w
    w.use_nodes = True
    bg = w.node_tree.nodes["Background"]
    bg.inputs[0].default_value = (0.78, 0.86, 1.0, 1)
    bg.inputs[1].default_value = 0.35


def mat(color, metal=0.0, rough=0.35, glow=0.0, coat=0.0):
    m = bpy.data.materials.new("m")
    m.use_nodes = True
    b = m.node_tree.nodes["Principled BSDF"]
    b.inputs["Base Color"].default_value = (*color, 1)
    b.inputs["Metallic"].default_value = metal
    b.inputs["Roughness"].default_value = rough
    b.inputs["Coat Weight"].default_value = coat
    if glow:
        b.inputs["Emission Color"].default_value = (*color, 1)
        b.inputs["Emission Strength"].default_value = glow
    return m


def finish(o, m, bevel=0.0, seg=4, smooth=True):
    o.data.materials.clear()
    o.data.materials.append(m)
    if bevel:
        b = o.modifiers.new("b", "BEVEL")
        b.width, b.segments = bevel, seg
        b.limit_method = "ANGLE"
    if smooth:
        for f in o.data.polygons:
            f.use_smooth = True
        o.modifiers.new("n", "WEIGHTED_NORMAL")
    return o


def box(at, size, m, bevel=0.05, rot=(0, 0, 0)):
    bpy.ops.mesh.primitive_cube_add(size=1, location=at, rotation=rot)
    o = bpy.context.object
    o.scale = size
    bpy.ops.object.transform_apply(location=False, rotation=False, scale=True)
    return finish(o, m, bevel)


def slab(at, size, corner, m, bevel=0.04, rot=(0, 0, 0)):
    """A plate whose upright edges are rounded by `corner`."""
    w, d, h = size
    pts = []
    for cx, cy, a0 in [(1, 1, 0), (-1, 1, 90), (-1, -1, 180), (1, -1, 270)]:
        for i in range(13):
            a = math.radians(a0 + i * 7.5)
            pts.append((cx * (w / 2 - corner) + corner * math.cos(a),
                        cy * (d / 2 - corner) + corner * math.sin(a)))
    n = len(pts)
    verts = [(x, y, -h / 2) for x, y in pts] + [(x, y, h / 2) for x, y in pts]
    faces = [tuple(reversed(range(n))), tuple(range(n, 2 * n))]
    faces += [(i, (i + 1) % n, n + (i + 1) % n, n + i) for i in range(n)]
    me = bpy.data.meshes.new("s")
    me.from_pydata(verts, [], faces)
    o = bpy.data.objects.new("s", me)
    bpy.context.collection.objects.link(o)
    o.location, o.rotation_euler = at, rot
    return finish(o, m, bevel)


def cyl(at, r, h, m, rot=(0, 0, 0), bevel=0.02, r2=None):
    bpy.ops.mesh.primitive_cone_add(vertices=64, radius1=r, radius2=r if r2 is None else r2,
                                    depth=h, location=at, rotation=rot)
    return finish(bpy.context.object, m, bevel)


def ball(at, size, m):
    bpy.ops.mesh.primitive_uv_sphere_add(segments=64, ring_count=32, radius=1, location=at)
    o = bpy.context.object
    o.scale = size
    return finish(o, m)


def cord(points, r, m):
    c = bpy.data.curves.new("c", "CURVE")
    c.dimensions, c.bevel_depth, c.bevel_resolution, c.resolution_u = "3D", r, 6, 24
    s = c.splines.new("BEZIER")
    s.bezier_points.add(len(points) - 1)
    for b, p in zip(s.bezier_points, points):
        b.co = p
        b.handle_left_type = b.handle_right_type = "AUTO"
    o = bpy.data.objects.new("c", c)
    o.data.materials.append(m)
    bpy.context.collection.objects.link(o)
    return o


def cut(o, cutter):
    m = o.modifiers.new("c", "BOOLEAN")
    m.object, m.operation, m.solver = cutter, "DIFFERENCE", "EXACT"
    cutter.hide_render = True
    # Before the bevel, so that the edges of the hole are soft as well.
    while o.modifiers[0].name != m.name:
        bpy.context.view_layer.objects.active = o
        bpy.ops.object.modifier_move_up(modifier=m.name)


def light(at, size, power, color=(1, 1, 1), aim=(0, 0, 0), thin=1.0):
    d = bpy.data.lights.new("l", "AREA")
    d.shape, d.size, d.size_y, d.energy, d.color = "RECTANGLE", size * thin, size, power, color
    o = bpy.data.objects.new("l", d)
    o.location = at
    o.rotation_euler = (Vector(aim) - Vector(at)).to_track_quat("-Z", "Y").to_euler()
    bpy.context.collection.objects.link(o)


def camera(at, width, target=(0, 0, 0)):
    d = bpy.data.cameras.new("c")
    d.type, d.ortho_scale = "ORTHO", width
    o = bpy.data.objects.new("c", d)
    o.location = at
    o.rotation_euler = (Vector(target) - Vector(at)).to_track_quat("-Z", "Y").to_euler()
    bpy.context.collection.objects.link(o)
    bpy.context.scene.camera = o


ALU = lambda: mat((0.42, 0.45, 0.49), 1, 0.34)
STEEL = lambda: mat((0.70, 0.73, 0.76), 1, 0.24)
SHELL = lambda: mat((0.03, 0.034, 0.042), 0, 0.42)
MATTE = lambda: mat((0.022, 0.025, 0.031), 0, 0.5)
WHITE = lambda: mat((0.56, 0.58, 0.61), 0, 0.42, coat=0.15)
BLACK = lambda: mat((0.008, 0.009, 0.012), 0, 0.16, coat=0.5)
GOLD = lambda: mat((0.95, 0.62, 0.18), 1, 0.25)
RUBBER = lambda: mat((0.018, 0.02, 0.024), 0, 0.75)
TITAN = lambda: mat((0.075, 0.09, 0.115), 1, 0.4)
LED = lambda c=(0.05, 0.9, 0.72): mat(c, 0, 0.3, glow=3)


def curve(table):
    """A smooth curve through points that never overshoots them."""
    x, y = (np.array(v, float) for v in zip(*table))
    h, d = np.diff(x), np.diff(y) / np.diff(x)
    m = np.concatenate([[d[0]], np.where(d[:-1] * d[1:] > 0, 2 * d[:-1] * d[1:] / (d[:-1] + d[1:] + 1e-12), 0), [d[-1]]])

    def at(t):
        t = np.asarray(t, float)
        i = np.clip(np.searchsorted(x, t) - 1, 0, len(h) - 1)
        s = (t - x[i]) / h[i]
        return ((2 * s ** 3 - 3 * s ** 2 + 1) * y[i] + (s ** 3 - 2 * s ** 2 + s) * h[i] * m[i]
                + (3 * s ** 2 - 2 * s ** 3) * y[i + 1] + (s ** 3 - s ** 2) * h[i] * m[i + 1])
    return at


def painted(base, dark, rough, groove):
    """A material from pictures over the surface: dark parts and engraved lines."""
    m = mat(base, 0, rough, coat=0.12)
    t = m.node_tree
    bsdf = t.nodes["Principled BSDF"]
    h, w = dark.shape

    def picture(values):
        im = bpy.data.images.new("p", w, h, float_buffer=True, is_data=True)
        px = np.ones((h, w, 4), np.float32)
        px[..., 0] = px[..., 1] = px[..., 2] = values
        im.pixels.foreach_set(px.ravel())
        n = t.nodes.new("ShaderNodeTexImage")
        n.image, n.extension = im, "EXTEND"
        return n

    mix = t.nodes.new("ShaderNodeMix")
    mix.data_type = "RGBA"
    mix.inputs[6].default_value, mix.inputs[7].default_value = (*base, 1), (0.012, 0.013, 0.016, 1)
    t.links.new(picture(np.maximum(dark, groove * 0.93)).outputs[0], mix.inputs[0])
    t.links.new(mix.outputs[2], bsdf.inputs["Base Color"])
    bump = t.nodes.new("ShaderNodeBump")
    bump.inputs["Distance"].default_value, bump.invert = 0.02, True
    t.links.new(picture(groove).outputs[0], bump.inputs["Height"])
    t.links.new(bump.outputs[0], bsdf.inputs["Normal"])
    return m


def surface(point, us, vs, m):
    """A shell through a grid of points, with the grid as its texture space."""
    U, V = np.meshgrid(us, vs, indexing="ij")
    p = np.stack(point(U, V), -1).reshape(-1, 3)
    n, k = len(us), len(vs)
    faces = [(i * k + j, i * k + j + 1, (i + 1) * k + j + 1, (i + 1) * k + j)
             for i in range(n - 1) for j in range(k - 1)]
    me = bpy.data.meshes.new("skin")
    me.from_pydata(p.tolist(), [], faces)
    uv = me.uv_layers.new()
    at = np.array([(us[v // k], vs[v % k]) for f in faces for v in f], np.float32)
    uv.data.foreach_set("uv", at.ravel())
    me.materials.append(m)
    me.polygons.foreach_set("use_smooth", [True] * len(faces))
    o = bpy.data.objects.new("skin", me)
    bpy.context.collection.objects.link(o)
    return o


def text(letter, at, size, m):
    c = bpy.data.curves.new("t", "FONT")
    c.body, c.size, c.extrude, c.align_x, c.align_y = letter, size, 0.004, "CENTER", "CENTER"
    c.offset = size * 0.02
    o = bpy.data.objects.new("t", c)
    o.location = at
    o.data.materials.append(m)
    bpy.context.collection.objects.link(o)


def plug_a(at, m=None):
    """The metal end of a stick, pointing to -x, with its two windows."""
    x, y, z = at
    o = box((x, y, z), (0.8, 0.66, 0.26), mat((0.36, 0.38, 0.41), 1, 0.3), 0.02)
    box((x - 0.36, y, z - 0.03), (0.12, 0.56, 0.12), BLACK(), 0.01)
    for side in (-1, 1):
        box((x - 0.06, y + side * 0.16, z + 0.131), (0.15, 0.14, 0.012), BLACK(), 0.004)
    return o


def storage():
    """A slim one-piece metal stick with a loop at the end."""
    plug_a((-0.95, 0, 0.15))
    o = slab((0.35, 0, 0.15), (1.8, 0.74, 0.28), 0.13, TITAN(), 0.035)
    cut(o, slab((1.02, 0, 0.15), (0.17, 0.46, 1), 0.08, TITAN(), 0))
    slab((-0.36, 0, 0.291), (0.03, 0.2, 0.008), 0.014, LED(), 0)


def disk():
    """A pocket SSD milled from one piece of metal, on its cable."""
    slab((0, 0, 0.12), (2.05, 1.38, 0.24), 0.26, TITAN(), 0.055)
    slab((0, 0, 0.241), (1.86, 1.19, 0.006), 0.19, mat((0.055, 0.068, 0.09), 1, 0.46), 0.002)
    slab((-0.72, -0.4, 0.247), (0.15, 0.03, 0.006), 0.014, LED(), 0)
    slab((1.14, 0.0, 0.12), (0.36, 0.3, 0.15), 0.06, MATTE(), 0.04)
    cord([(1.28, 0, 0.12), (1.5, 0.02, 0.11), (1.62, 0.34, 0.07), (1.4, 0.95, 0.05)], 0.048, RUBBER())





def mouse():
    """A light esports mouse, 125 x 63 x 40 mm: 1 unit is 5 cm."""
    wide = curve([(0, 0), (0.006, 0.26), (0.02, 0.42), (0.05, 0.53), (0.12, 0.595), (0.40, 0.565), (0.66, 0.63),
                  (0.80, 0.60), (0.90, 0.49), (0.96, 0.33), (0.99, 0.17), (1, 0)])
    high = curve([(0, 0.20), (0.01, 0.27), (0.05, 0.34), (0.17, 0.50), (0.34, 0.69), (0.53, 0.79), (0.68, 0.75),
                  (0.82, 0.58), (0.92, 0.37), (0.98, 0.18), (1, 0.06)])

    def point(u, v):
        a = v * np.pi
        c, si = np.cos(a), np.sin(a)
        up = np.abs(si) ** 0.66
        y = wide(u) * np.sign(c) * np.abs(c) ** 0.56 * (0.90 + 0.10 * np.sin(np.minimum(up * 1.9, 1.57)))
        return (u - 0.5) * 2.5, y, 0.045 + (high(u) - 0.045) * up

    # The seams, drawn in the plane they are seen in.
    n = 2048
    V, U = np.meshgrid((np.arange(n) + 0.5) / n, (np.arange(n) + 0.5) / n, indexing="ij")
    X, Y, Z = point(U, V)
    H = high(U)
    near = lambda d, w=0.0095: np.clip(1.5 - np.abs(d) / w, 0, 1)
    below = H * 0.80 - 0.05 - 0.10 * np.clip(0.46 - U, 0, 1)
    top = Z > below
    groove = near(X - (0.455 - 0.5) * 2.5) * top
    groove = np.maximum(groove, near(Z - below, 0.008) * (U < 0.455))
    groove = np.maximum(groove, near(Y, 0.011) * (U < 0.13) * (V > 0.2) * (V < 0.8))
    for a, b in ((0.31, 0.455), (0.475, 0.62)):
        mid, half = (a + b) / 2 * 2.5 - 1.25, (b - a) / 2 * 2.5
        z0 = high(np.array((a + b) / 2)) * 0.62
        lean = (X - mid) * 0.10
        q = np.hypot(np.maximum(np.abs(X - mid) - half + 0.055, 0), np.maximum(np.abs(Z - z0 - lean) - 0.012, 0)) - 0.055
        groove = np.maximum(groove, near(q, 0.008) * (V > 0.5))
    slot = np.hypot(np.maximum(np.abs(X + 0.76) - 0.17, 0), Y) - 0.075
    dark = np.maximum(np.clip(0.5 - slot / 0.004, 0, 1) * top, np.clip((0.085 - Z) / 0.004, 0, 1))
    skin = painted((0.56, 0.58, 0.61), dark, 0.42, groove * (1 - dark))
    ease = (1 - np.cos(np.linspace(0, np.pi, 260))) / 2
    surface(point, ease, np.linspace(0, 1, 200), skin)
    turn = (math.pi / 2, 0, 0)
    cyl((-0.76, 0, 0.35), 0.21, 0.105, RUBBER(), turn, 0.03)
    for i in range(30):
        a = i / 30 * math.tau
        box((-0.76 + 0.207 * math.cos(a), 0, 0.35 + 0.207 * math.sin(a)), (0.012, 0.085, 0.02), SHELL(), 0, (0, -a, 0))


def keyboard():
    """A compact mechanical keyboard, light leaking out below it."""
    step = 0.2
    slab((0, 0, 0.09), (3.14, 1.13, 0.18), 0.07, MATTE(), 0.025)
    slab((0, 0, 0.012), (3.10, 1.09, 0.03), 0.07, LED((0.03, 0.75, 0.65)), 0)
    dark, mid = mat((0.028, 0.031, 0.038), 0, 0.5), mat((0.075, 0.085, 0.10), 0, 0.5)
    white, accent = mat((0.70, 0.72, 0.75), 0, 0.5), mat((0.0, 0.42, 0.36), 0, 0.45)
    rows = [[("a", 1)] + [("w", 1)] * 12 + [("m", 2)],
            [("m", 1.5)] + [("w", 1)] * 12 + [("m", 1.5)],
            [("m", 1.75)] + [("w", 1)] * 11 + [("a", 2.25)],
            [("m", 2.25)] + [("w", 1)] * 10 + [("m", 1.75), ("d", 1)],
            [("m", 1.25), ("m", 1.25), ("m", 1.25), ("w", 6.25), ("m", 1), ("m", 1), ("d", 1), ("d", 1), ("d", 1)]]
    for j, row in enumerate(rows):
        x = -7.5 * step
        for kind, w in row:
            a, b = (w * step - 0.018) / 2, (step - 0.018) / 2
            o = box((x + w * step / 2, (2 - j) * step, 0.235), (2 * a, 2 * b, 0.13),
                    {"w": white, "d": dark, "m": mid, "a": accent}[kind], 0)
            for v in o.data.vertices:
                if v.co.z > 0:
                    v.co.x *= (a - 0.026) / a
                    v.co.y = v.co.y * (b - 0.022) / b + 0.006
            finish(o, o.data.materials[0], 0.014, 3)
            x += w * step


def bluetooth():
    """A tiny adapter that hardly leaves the socket."""
    plug_a((-0.35, 0, 0.17))
    slab((0.32, 0, 0.17), (0.62, 0.8, 0.36), 0.13, MATTE(), 0.06)
    slab((0.33, 0, 0.352), (0.035, 0.26, 0.008), 0.016, LED((0.10, 0.35, 1.0)), 0)


def gamepad():
    """A pad 153 mm wide, outline and controls placed as on the common layout."""
    k = 1 / 195
    half = [(0, 10), (60, 9), (100, 9), (135, 14), (165, 28), (187, 58), (200, 100), (213, 150), (225, 200),
            (233, 245), (235, 280), (230, 310), (219, 329), (204, 336), (187, 328), (168, 306), (148, 281),
            (126, 262), (100, 251), (70, 247), (0, 247)]
    t = np.linspace(0, 1, len(half))
    fx, fy = curve(list(zip(t, [p[0] for p in half]))), curve(list(zip(t, [p[1] for p in half])))
    fine = np.linspace(0, 1, 120)
    right = [(float(x) * k, (150 - float(y)) * k) for x, y in zip(fx(fine), fy(fine))]
    ring = right + [(-x, y) for x, y in reversed(right[1:-1])]
    n, deep = len(ring), 0.5
    verts = [(x, y, z) for z in (-deep / 2, deep / 2) for x, y in ring]
    faces = [tuple(range(n)), tuple(reversed(range(n, 2 * n)))]
    faces += [(i, n + i, n + (i + 1) % n, (i + 1) % n) for i in range(n)]
    me = bpy.data.meshes.new("pad")
    me.from_pydata(verts, [], faces)
    o = bpy.data.objects.new("pad", me)
    bpy.context.collection.objects.link(o)
    m, deep_ = MATTE(), mat((0.008, 0.009, 0.012), 0, 0.42)
    noise = m.node_tree.nodes.new("ShaderNodeTexNoise")
    noise.inputs["Scale"].default_value = 90
    bump = m.node_tree.nodes.new("ShaderNodeBump")
    bump.inputs["Distance"].default_value, bump.inputs["Strength"].default_value = 0.004, 0.5
    m.node_tree.links.new(noise.outputs[0], bump.inputs["Height"])
    m.node_tree.links.new(bump.outputs[0], m.node_tree.nodes["Principled BSDF"].inputs["Normal"])
    bpy.context.view_layer.objects.active = o
    o.select_set(True)
    r = o.modifiers.new("r", "REMESH")
    r.mode, r.voxel_size, r.use_smooth_shade = "VOXEL", 0.016, True
    c = o.modifiers.new("c", "SMOOTH")
    c.factor, c.iterations = 0.5, 130
    for mod in ("r", "c"):
        bpy.ops.object.modifier_apply(modifier=mod)

    # The grips bend away from the face, which rises a little in the middle.
    def lift(x, y):
        out_ = max(abs(x) - 0.55, 0)
        return -0.55 * out_ ** 2 - 0.16 * max(-0.25 - y, 0) ** 1.5 + 0.05 * math.exp(-(x / 0.8) ** 2)

    for v in o.data.vertices:
        x, y, z = v.co
        v.co.z = z * (1 + 0.25 * max(-y - 0.1, 0)) + lift(x, y)
    o.data.materials.append(m)
    at = lambda px, py: (px * k, (150 - py) * k)
    face = lambda x, y: deep / 2 + lift(x, y) - 0.012

    for s_ in (-1, 1):
        x, y = at(s_ * 128, 12)
        slab((x, y, 0.06), (0.62, 0.30, 0.24), 0.13, SHELL(), 0.07, (0, 0, s_ * -0.17))
        slab((x + s_ * 0.03, y + 0.05, -0.18), (0.46, 0.34, 0.26), 0.13, SHELL(), 0.09, (0, 0, s_ * -0.17))
    for px, py in ((-123, 92), (86, 170)):
        x, y = at(px, py)
        z = face(x, y)
        cyl((x, y, z + 0.0), 0.215, 0.05, deep_, bevel=0.02)
        cyl((x, y, z + 0.1), 0.085, 0.2, SHELL())
        cyl((x, y, z + 0.215), 0.165, 0.07, RUBBER(), bevel=0.02)
        bpy.ops.mesh.primitive_torus_add(location=(x, y, z + 0.245), major_radius=0.137, minor_radius=0.026,
                                         major_segments=64)
        finish(bpy.context.object, SHELL())
    x, y = at(-55, 172)
    z = face(x, y)
    cyl((x, y, z + 0.01), 0.215, 0.045, deep_, bevel=0.015)
    for size in ((0.37, 0.125, 0.07), (0.125, 0.37, 0.07)):
        box((x, y, z + 0.045), size, SHELL(), 0.018)
    x0, y0 = at(140, 90)
    for dx, dy, letter, c in ((0, -0.175, "A", (0.12, 0.75, 0.12)), (0.175, 0, "B", (0.9, 0.05, 0.03)),
                              (-0.175, 0, "X", (0.03, 0.25, 0.95)), (0, 0.175, "Y", (1.0, 0.62, 0.02))):
        x, y = x0 + dx, y0 + dy
        z = face(x, y)
        cyl((x, y, z + 0.035), 0.08, 0.1, BLACK(), bevel=0.03)
        text(letter, (x, y, z + 0.088), 0.125, mat(c, 0, 0.4, glow=0.9))
    x, y = at(0, 38)
    cyl((x, y, face(x, y) + 0.01), 0.1, 0.04, mat((0.95, 0.97, 1), 0, 0.3, glow=0.9), bevel=0.012)
    for px, py in ((-37, 88), (37, 88), (0, 116)):
        x, y = at(px, py)
        cyl((x, y, face(x, y) + 0.01), 0.048, 0.035, deep_, bevel=0.012)


def video():
    """A webcam as a slim bar on a clip."""
    face = (math.pi / 2, 0, 0)
    slab((0, 0, 1.0), (2.1, 0.62, 0.44), 0.305, MATTE(), 0.07, face)
    slab((0, -0.222, 1.0), (1.96, 0.5, 0.02), 0.245, BLACK(), 0.006, face)
    cyl((0, -0.27, 1.0), 0.235, 0.1, ALU(), face, 0.015)
    cyl((0, -0.31, 1.0), 0.205, 0.05, BLACK(), face, 0.01)
    ball((0, -0.325, 1.0), (0.13, 0.04, 0.13), mat((0.01, 0.03, 0.10), 0, 0.04, coat=1))
    cyl((0.40, -0.236, 1.0), 0.025, 0.012, LED(), face, 0.003)
    slab((0, 0.02, 0.6), (0.5, 0.3, 0.26), 0.09, SHELL(), 0.04)
    slab((0, 0.12, 0.42), (0.86, 0.62, 0.09), 0.12, MATTE(), 0.03)
    slab((0, -0.16, 0.30), (0.86, 0.08, 0.26), 0.035, RUBBER(), 0.02)


def audio():
    """A wireless gaming headset: wide band, round cups with a turned metal plate."""
    path = curve([(0, -0.97), (0.1, -1.0), (0.25, -0.86), (0.37, -0.52), (0.5, 0), (0.63, 0.52), (0.75, 0.86),
                  (0.9, 1.0), (1, 0.97)])
    rise = curve([(0, 1.02), (0.1, 1.36), (0.25, 1.82), (0.37, 2.13), (0.5, 2.24), (0.63, 2.13), (0.75, 1.82),
                  (0.9, 1.36), (1, 1.02)])

    def band(inset, thick, breadth):
        def point(u, v):
            t = 0.02 + u * 0.96
            dx, dz = path(t + 0.004) - path(t - 0.004), rise(t + 0.004) - rise(t - 0.004)
            size = np.hypot(dx, dz)
            nx, nz = -dz / size, dx / size
            a = v * 2 * np.pi
            c, s_ = np.cos(a), np.sin(a)
            end = np.clip(np.minimum(u, 1 - u) / 0.025, 0, 1) ** 0.4
            w = breadth * (0.72 + 0.28 * np.sin(np.pi * u)) * np.sign(s_) * np.abs(s_) ** 0.4 * end
            d = thick * np.sign(c) * np.abs(c) ** 0.4 * end - inset
            return path(t) + nx * d, w, rise(t) + nz * d
        return point

    surface(band(0, 0.045, 0.27), np.linspace(0, 1, 160), np.linspace(0, 1, 96), MATTE())
    soft = band(0.115, 0.06, 0.235)
    surface(lambda u, v: soft(0.18 + u * 0.64, v), np.linspace(0, 1, 120), np.linspace(0, 1, 96), RUBBER())
    brushed = mat((0.30, 0.32, 0.35), 1, 0.30)
    brushed.node_tree.nodes["Principled BSDF"].inputs["Anisotropic"].default_value = 0.85
    tangent = brushed.node_tree.nodes.new("ShaderNodeTangent")
    tangent.direction_type, tangent.axis = "RADIAL", "Z"
    brushed.node_tree.links.new(tangent.outputs[0], brushed.node_tree.nodes["Principled BSDF"].inputs["Tangent"])
    for s_ in (-1, 1):
        made = set(bpy.context.collection.objects)
        # Built looking along z, then turned to the side.
        for z, r, h, m, bevel in ((0.02, 0.50, 0.16, SHELL(), 0.05), (0.14, 0.555, 0.22, MATTE(), 0.09),
                                  (0.27, 0.45, 0.10, BLACK(), 0.03), (0.315, 0.415, 0.05, ALU(), 0.012),
                                  (0.335, 0.385, 0.03, brushed, 0.008)):
            cyl((0, 0, z), r, h, m, bevel=bevel)
        bpy.ops.mesh.primitive_torus_add(major_radius=0.36, minor_radius=0.185, major_segments=96, minor_segments=32,
                                         location=(0, 0, -0.14))
        o = finish(bpy.context.object, RUBBER())
        o.scale = (1, 1, 1.05)
        cyl((0, 0, -0.1), 0.34, 0.1, mat((0.05, 0.055, 0.065), 0, 0.9))
        parts = [o for o in bpy.context.collection.objects if o not in made]
        hold = bpy.data.objects.new("cup", None)
        bpy.context.collection.objects.link(hold)
        for o in parts:
            o.parent = hold
        hold.scale = (1.1, 1, 1)
        hold.rotation_euler = (0, s_ * (math.pi / 2 + 0.12), s_ * 0.16)
        hold.location = (s_ * 0.86, 0, 0.56)
        box((s_ * 0.985, 0, 1.12), (0.07, 0.17, 0.42), ALU(), 0.025, (0, s_ * 0.04, 0))
    cord([(-1.0, -0.36, 0.26), (-0.98, -0.7, 0.08), (-0.8, -1.02, 0.0), (-0.62, -1.2, 0.02)], 0.032, SHELL())
    slab((-0.52, -1.28, 0.03), (0.30, 0.14, 0.16), 0.05, RUBBER(), 0.04, (0, 0, -0.7))


def microphone():
    """A desktop condenser microphone: a mesh head in a yoke on a round foot."""
    mesh = mat((0.16, 0.17, 0.19), 0.9, 0.36)
    t = mesh.node_tree
    where, dots, bump = (t.nodes.new(n) for n in ("ShaderNodeTexCoord", "ShaderNodeTexVoronoi", "ShaderNodeBump"))
    dots.inputs["Scale"].default_value = 44
    bump.inputs["Strength"].default_value, bump.inputs["Distance"].default_value = 0.75, 0.014
    t.links.new(where.outputs["Object"], dots.inputs["Vector"])
    t.links.new(dots.outputs["Distance"], bump.inputs["Height"])
    t.links.new(bump.outputs[0], t.nodes["Principled BSDF"].inputs["Normal"])

    def turned(profile, m):
        """A solid of revolution through points of radius and height."""
        z, r = curve([(i / (len(profile) - 1), p[1]) for i, p in enumerate(profile)]), \
            curve([(i / (len(profile) - 1), p[0]) for i, p in enumerate(profile)])
        surface(lambda u, v: (r(u) * np.cos(v * 2 * np.pi), r(u) * np.sin(v * 2 * np.pi), z(u)),
                np.linspace(0, 1, 120), np.linspace(0, 1, 96), m)

    turned([(0.0, 0.62), (0.30, 0.63), (0.40, 0.70), (0.43, 0.85), (0.43, 1.10), (0.43, 1.32)], MATTE())
    cyl((0, 0, 1.345), 0.445, 0.07, ALU(), bevel=0.012)
    cyl((0, 0, 1.392), 0.425, 0.03, LED((0.10, 0.55, 1.0)), bevel=0.004)
    turned([(0.42, 1.40), (0.435, 1.62), (0.43, 1.86), (0.38, 2.06), (0.24, 2.20), (0.0, 2.25)], mesh)
    face = (math.pi / 2, 0, 0)
    cyl((0, -0.43, 1.05), 0.085, 0.06, ALU(), face, 0.012)
    cyl((0, -0.425, 0.84), 0.028, 0.03, LED(), face, 0.004)
    # The yoke: two arms that meet below the body.
    cord([(-0.54, 0, 1.12), (-0.55, 0, 0.80), (-0.36, 0, 0.47), (0, 0, 0.40), (0.36, 0, 0.47), (0.55, 0, 0.80),
          (0.54, 0, 1.12)], 0.048, SHELL())
    for s_ in (-1, 1):
        cyl((s_ * 0.53, 0, 1.12), 0.115, 0.10, ALU(), (0, math.pi / 2, 0), 0.02)
    cyl((0, 0, 0.26), 0.06, 0.34, SHELL(), bevel=0.01)
    cyl((0, 0, 0.06), 0.66, 0.12, MATTE(), bevel=0.045)
    cyl((0, 0, 0.125), 0.20, 0.03, ALU(), bevel=0.01)
    cord([(0, 0.30, 0.72), (0.05, 0.62, 0.42), (0.12, 0.92, 0.08), (0.62, 1.12, 0.04)], 0.036, RUBBER())


def network():
    """A metal network adapter on a short cable."""
    o = slab((0, 0, 0.25), (0.98, 1.7, 0.5), 0.14, TITAN(), 0.045)
    cut(o, box((0, -0.8, 0.25), (0.68, 0.7, 0.35), BLACK(), 0))
    box((0, -0.47, 0.25), (0.7, 0.04, 0.37), BLACK(), 0)
    for i in range(8):
        box((-0.245 + i * 0.07, -0.66, 0.40), (0.032, 0.32, 0.025), GOLD(), 0)
    slab((0.0, 0.5, 0.502), (0.2, 0.03, 0.008), 0.014, LED(), 0)
    slab((0, 0.92, 0.25), (0.2, 0.2, 0.2), 0.08, MATTE(), 0.03)
    cord([(0, 1.0, 0.25), (0, 1.2, 0.24), (0.2, 1.42, 0.18), (0.55, 1.42, 0.12)], 0.052, RUBBER())


def serial():
    slab((0, 0, 0.1), (2.2, 1.15, 0.1), 0.08, mat((0.01, 0.16, 0.13), 0, 0.3, coat=0.7), 0.02)
    slab((0.05, 0, 0.22), (0.62, 0.62, 0.14), 0.03, BLACK(), 0.02)
    for i in range(6):
        for s in (-1, 1):
            box((-0.17 + i * 0.09, s * 0.35, 0.18), (0.04, 0.12, 0.05), STEEL(), 0)
            box((0.05 + s * 0.35, -0.22 + i * 0.09, 0.18), (0.12, 0.04, 0.05), STEEL(), 0)
    for i in range(5):
        box((0.93, -0.38 + i * 0.19, 0.34), (0.055, 0.055, 0.5), GOLD(), 0)
        box((0.93, -0.38 + i * 0.19, 0.2), (0.17, 0.17, 0.14), BLACK(), 0.01)
    box((-0.98, 0, 0.27), (0.5, 0.52, 0.24), STEEL(), 0.03)
    cyl((-0.5, 0.36, 0.17), 0.05, 0.05, LED((1, 0.2, 0.12)), bevel=0.005)
    slab((-0.42, -0.34, 0.18), (0.26, 0.13, 0.08), 0.06, STEEL(), 0.01)


def hub():
    """A slim metal hub on a short cable."""
    o = slab((0, 0, 0.19), (2.7, 0.95, 0.38), 0.13, TITAN(), 0.04)
    for i in range(4):
        x = -0.93 + i * 0.62
        cut(o, box((x, -0.45, 0.19), (0.44, 0.5, 0.19), BLACK(), 0))
        box((x, -0.23, 0.19), (0.46, 0.04, 0.21), BLACK(), 0)
        box((x, -0.36, 0.225), (0.38, 0.22, 0.065), mat((0.0, 0.42, 0.36), 0, 0.35), 0.006)
    slab((1.12, 0.25, 0.381), (0.12, 0.028, 0.006), 0.013, LED(), 0)
    slab((-1.42, 0.0, 0.19), (0.2, 0.26, 0.2), 0.08, MATTE(), 0.03)
    cord([(-1.5, 0, 0.19), (-1.72, 0, 0.18), (-1.9, 0.25, 0.12), (-1.85, 0.6, 0.06)], 0.058, RUBBER())


def phone():
    """Two views of one phone: the back with a wide camera plateau, and the screen."""
    body = mat((0.035, 0.075, 0.16), 0.9, 0.34)
    glass = mat((0.03, 0.06, 0.125), 0.2, 0.38, coat=0.3)
    turn = (math.pi / 2, 0, 0)
    w, h = 1.16, 2.42
    # The back.
    slab((0, 0, h / 2), (w, h, 0.14), 0.235, body, 0.035, turn)
    slab((0, -0.072, 0.86), (w - 0.10, 1.60, 0.006), 0.19, glass, 0.002, turn)
    slab((0, -0.095, h - 0.36), (w - 0.09, 0.60, 0.075), 0.20, body, 0.03, turn)
    for x, z in ((-0.33, 0.20), (-0.33, 0.52), (-0.03, 0.36)):
        z = h - z
        cyl((x, -0.15, z), 0.142, 0.06, body, turn, 0.015)
        cyl((x, -0.172, z), 0.118, 0.03, BLACK(), turn, 0.006)
        cyl((x, -0.189, z), 0.066, 0.006, mat((0.02, 0.03, 0.10), 0.3, 0.12, coat=1), turn, 0.002)
        ball((x - 0.02, -0.19, z + 0.02), (0.022, 0.008, 0.022), mat((0.2, 0.3, 0.7), 0, 0.1, coat=1))
    cyl((0.40, -0.135, h - 0.20), 0.05, 0.012, mat((1, 0.95, 0.82), 0, 0.3, glow=0.7), turn, 0.003)
    cyl((0.40, -0.135, h - 0.52), 0.05, 0.012, BLACK(), turn, 0.003)
    # The front, behind it.
    x0, y0 = 0.62, 0.55
    slab((x0, y0, h / 2), (w, h, 0.14), 0.235, body, 0.035, turn)
    slab((x0, y0 - 0.072, h / 2), (w - 0.05, h - 0.05, 0.008), 0.215, BLACK(), 0.002, turn)
    m = mat((0, 0, 0), 0, 0.2)
    t = m.node_tree
    where, ramp = t.nodes.new("ShaderNodeTexCoord"), t.nodes.new("ShaderNodeValToRGB")
    wave, part = t.nodes.new("ShaderNodeTexNoise"), t.nodes.new("ShaderNodeSeparateXYZ")
    wave.inputs["Scale"].default_value, wave.inputs["Detail"].default_value = 1.1, 0
    wave.inputs["Distortion"].default_value = 1.4
    t.links.new(where.outputs["Object"], wave.inputs[0])
    t.links.new(wave.outputs[0], ramp.inputs[0])
    e = ramp.color_ramp.elements
    e[0].position, e[0].color = 0.30, (0.01, 0.03, 0.16, 1)
    e[1].position, e[1].color = 0.72, (1.0, 0.45, 0.20, 1)
    for at, c in ((0.44, (0.02, 0.22, 0.62, 1)), (0.56, (0.10, 0.68, 0.72, 1))):
        e.new(at).color = c
    b = t.nodes["Principled BSDF"]
    t.links.new(ramp.outputs[0], b.inputs["Emission Color"])
    b.inputs["Emission Strength"].default_value = 0.9
    slab((x0, y0 - 0.078, h / 2), (w - 0.12, h - 0.12, 0.004), 0.185, m, 0, turn)
    slab((x0, y0 - 0.082, h - 0.19), (0.30, 0.085, 0.004), 0.042, BLACK(), 0, turn)


def printer():
    """A low printer with one clean slot."""
    slab((0, 0, 0.36), (2.1, 1.4, 0.72), 0.2, WHITE(), 0.05)
    slab((0, 0, 0.722), (1.94, 1.24, 0.02), 0.14, MATTE(), 0.006)
    box((0, -0.69, 0.4), (1.5, 0.05, 0.13), BLACK(), 0.02)
    box((0, -0.95, 0.36), (1.25, 0.66, 0.014), mat((0.92, 0.93, 0.95), 0, 0.6), 0, (0.05, 0, 0))
    slab((-0.66, -0.44, 0.734), (0.36, 0.13, 0.008), 0.04, LED((0.03, 0.55, 0.48)), 0)


def other():
    """A smooth puck with a ring of light, for anything without a shape of its own."""
    cyl((0, 0, 0.2), 0.9, 0.4, MATTE(), bevel=0.12)
    cyl((0, 0, 0.402), 0.56, 0.012, LED(), bevel=0.003)
    cyl((0, 0, 0.405), 0.535, 0.02, SHELL(), bevel=0.006)
    cord([(0, 0.8, 0.16), (0.04, 1.1, 0.12), (0.4, 1.35, 0.06)], 0.052, RUBBER())


# Name: model, zoom of the camera, turn around the upright axis, height of the eye.
DEVICES = {
    "storage": (storage, 2.75, -30, 34), "disk": (disk, 2.95, -28, 36), "mouse": (mouse, 2.6, 36, 30),
    "keyboard": (keyboard, 3.4, -24, 42), "bluetooth": (bluetooth, 1.75, -30, 34),
    "gamepad": (gamepad, 2.65, -12, 54), "video": (video, 2.4, 24, 16), "audio": (audio, 2.85, 36, 14),
    "microphone": (microphone, 2.75, 24, 12),
    "network": (network, 2.85, -36, 34), "serial": (serial, 2.8, -28, 38), "hub": (hub, 3.4, -20, 32),
    "phone": (phone, 2.85, -24, 10), "printer": (printer, 2.9, -28, 30), "other": (other, 2.45, -40, 34),
}


def device(name):
    model, width, turn, height = DEVICES[name]
    reset((324, 324), 96)
    model()
    bpy.context.view_layer.update()
    a, up = math.radians(-90 - turn), math.radians(height)
    ends = [o.matrix_world @ Vector(c) for o in bpy.context.collection.objects
            if o.type in ("MESH", "CURVE") and not o.hide_render for c in o.bound_box]
    side = Vector((-math.sin(a), math.cos(a), 0))
    front = Vector((math.cos(a), math.sin(a), 0))
    eye = front * math.cos(up) + Vector((0, 0, math.sin(up)))
    over = eye.cross(side)
    mid = Vector((0, 0, 0))
    for axis in (side, over):
        reach = [p.dot(axis) for p in ends]
        mid += axis * (min(reach) + max(reach)) / 2
    camera(tuple(mid + eye * 12), width, tuple(mid))
    # A big soft window from above, a strip along each edge and one behind.
    light(tuple(mid - side * 2.5 + front * 1.5 + Vector((0, 0, 5))), 3.0, 330, aim=mid)
    light(tuple(mid + side * 4.5 - front * 1.5 + Vector((0, 0, 1.8))), 2.0, 420, (0.80, 0.89, 1), mid, 0.3)
    light(tuple(mid - side * 4.5 - front * 2.2 + Vector((0, 0, 1.2))), 2.0, 330, (0.88, 0.94, 1), mid, 0.3)
    light(tuple(mid - front * 4 + Vector((0, 0, 4.5))), 3.0, 300, aim=mid)
    save(name)


def save(name):
    bpy.context.scene.render.filepath = os.path.join(out, name + ".png")
    bpy.ops.render.render(write_still=True)


# Sockets, front view. Millimetres from the USB specifications, y points away.

def frame_a(depth=9):
    """The steel shell of a USB-A receptacle: 13.1 x 5.7 outside, 12.5 x 5.12 inside."""
    m = STEEL()
    w, h, t = 12.5, 5.12, 0.42
    turn = (math.pi / 2, 0, 0)
    o = slab((0, depth / 2, 0), (w + 2 * t, h + 2 * t, depth), 0.62, m, 0.1, turn)
    cut(o, slab((0, depth / 2, 0), (w, h, depth + 2), 0.3, m, 0, turn))
    for z in (-1, 1):
        for x in (-1, 1):
            # Springs that hold the plug.
            box((x * 2.9, 1.6, z * (h / 2 - 0.12)), (2.0, 2.4, 0.42), m, 0.12, (z * -0.12, 0, 0))
    box((0, depth, 0), (w, 0.4, h), BLACK(), 0)


def tongue_a(color):
    m = mat(color, 0, 0.35, coat=0.3)
    box((0, 5.2, 0.98), (11.1, 8.0, 1.75), m, 0.12)
    for i, x in enumerate((-3.5, -1.0, 1.0, 3.5)):
        deep = 1.1 if i % 3 == 0 else 1.5
        box((x, 5.2 + deep - 1.1, 0.05), (1.15, 7.7, 0.24), GOLD(), 0.05)


def insert_a():
    """What of a plug is visible in a socket: its shell and plastic block."""
    m = mat((0.6, 0.6, 0.6), 0, 0.38, coat=0.4)
    box((0, 3.0, -1.32), (11.4, 5.0, 1.72), m, 0.16)


def pill(w, h, y0, depth, m, wall=None):
    o = slab((0, y0 + depth / 2, 0), (w, h, depth), h / 2 - 0.01, m, 0.08, (math.pi / 2, 0, 0))
    if wall:
        c = slab((0, y0 + depth / 2, 0), (w - 2 * wall, h - 2 * wall, depth + 2),
                 h / 2 - wall - 0.01, m, 0, (math.pi / 2, 0, 0))
        cut(o, c)
    return o


def frame_c():
    """USB-C receptacle: opening 8.34 x 2.56, a seamless oval shell."""
    pill(9.2, 3.42, 0, 6, STEEL(), 0.43)
    pill(8.4, 2.6, 6, 0.3, BLACK())


def tongue_c(color):
    slab((0, 3.4, 0), (6.69, 0.72, 4.8), 0.1, mat(color, 0, 0.35), 0.04, (math.pi / 2, 0, 0))
    for i in range(12):
        x = -2.75 + i * 0.5
        for z in (-1, 1):
            box((x, 3.2, z * 0.37), (0.27, 4.2, 0.09), GOLD(), 0.01)


def ring_c():
    pill(8.2, 2.42, 0.9, 3.4, mat((0.6, 0.6, 0.6), 0, 0.38, coat=0.4), 0.46)


GREY, TEAL = (0.52, 0.56, 0.60), (0.0, 0.42, 0.36)


def hidden():
    """Everything so far only casts shadows and hides what is behind it."""
    for o in bpy.context.collection.objects:
        if o.type == "MESH":
            o.is_holdout = True


SOCKETS = {
    "a": lambda: (frame_a(), tongue_a(GREY)),
    "a3": lambda: (frame_a(), tongue_a(TEAL)),
    "a-plug": lambda: (frame_a(), tongue_a(GREY), hidden(), insert_a()),
    "c": lambda: (frame_c(), tongue_c(GREY)),
    "c3": lambda: (frame_c(), tongue_c(TEAL)),
    "c-plug": lambda: (frame_c(), tongue_c(GREY), hidden(), ring_c()),
}


def port(name):
    w, h = (13.9, 6.5) if name[0] == "a" else (9.7, 3.9)
    reset((420, round(420 * h / w)), 96)
    SOCKETS[name]()
    camera((0, -40, 0), w)
    k = w / 13.9
    light((-9 * k, -16 * k, 17 * k), 10 * k, 5200 * k * k)
    light((10 * k, -20 * k, -4 * k), 8 * k, 1300 * k * k, (0.75, 0.86, 1))
    bpy.context.scene.world.node_tree.nodes["Background"].inputs[1].default_value = 0.7
    save("port-" + name)


for name in only or [*DEVICES, *("port-" + s for s in SOCKETS)]:
    port(name[5:]) if name.startswith("port-") else device(name)
