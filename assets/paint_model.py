"""Paints the 3D controller: a PS5 controller model -> controller.glb

The shape is "PS5 Controller" by Taohid Animation, CC BY 4.0,
https://sketchfab.com/3d-models/ps5-controller-b7bb9c5102a04cb0b1966c6d02bad7d6
in the copy that is split into named parts (github.com/Kollynce/dualsense-controller,
controller/dualsense.glb, sha256 starts with SOURCE).

What is changed: a round key with a silver V takes the place of the logo, the old pictures
are replaced by a black-to-blue paint and fresh key symbols, and the materials are new.

    python paint_model.py dualsense.glb        (needs numpy and pillow)
"""
import hashlib
import io
import json
import math
import struct
import sys
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw

HERE = Path(__file__).parent
SOURCE = "e55e172f3a670476"
BLUE = np.array([0.0, 0.70, 0.94])  # sRGB
BLACK = np.array([0.02, 0.022, 0.028])
SYMBOL = (64, 190, 246)
HOME = (0.0, 0.055, 0.691, 13.96)  # the round key: its middle, and how far it leans back

# The paint is laid on from the front: this area of the model is one picture.
X0, X1, Y0, Y1 = -2.7, 2.7, -1.8, 1.8
PX = 400  # picture points per unit


def linear(c):
    c = np.asarray(c, float)
    return np.where(c <= 0.04045, c / 12.92, ((c + 0.055) / 1.055) ** 2.4)


def srgb(c):
    c = np.clip(c, 0, 1)
    return np.where(c <= 0.0031308, c * 12.92, 1.055 * c ** (1 / 2.4) - 0.055)


def png(picture):
    out = io.BytesIO()
    picture.save(out, "PNG", optimize=True)
    return out.getvalue()


def fade():
    """Black at the top, blue from the sticks down."""
    h, w = round((Y1 - Y0) * PX), 8
    y = Y1 - (np.arange(h) + 0.5) / PX
    t = np.clip((0.80 - y) / (0.80 - -0.22), 0, 1)
    t = (t * t * (3 - 2 * t))[:, None] ** 1.25
    c = srgb(linear(BLACK) * (1 - t) + linear(BLUE) * t) * 255
    # A little noise hides the steps of 8-bit colours.
    c = c[:, None, :] + np.random.default_rng(1).uniform(0, 1, (h, w, 1))
    return Image.fromarray(np.clip(c, 0, 255).astype("u1"))


def draw_marks(picture, marks):
    """Draws lines (in model units) four times larger, then shrinks them."""
    k = 4
    big = Image.new("L", (picture.width * k // 1, picture.height * k // 1))
    d = ImageDraw.Draw(big)
    at = lambda p: ((p[0] - X0) * PX * k, (Y1 - p[1]) * PX * k)
    for kind, points, width in marks:
        w = width * PX * k
        if kind == "ring":
            (x, y), r = at(points[0]), points[1] * PX * k
            d.ellipse([x - r - w / 2, y - r - w / 2, x + r + w / 2, y + r + w / 2], outline=255, width=round(w))
        elif kind == "fill":
            d.polygon([at(p) for p in points], fill=255)
        else:
            q = [at(p) for p in points]
            d.line(q, fill=255, width=round(w))
            for x, y in q:  # round ends and corners
                d.ellipse([x - w / 2, y - w / 2, x + w / 2, y + w / 2], fill=255)
    mask = big.resize(picture.size, Image.LANCZOS)
    picture.paste(Image.new("RGB", picture.size, SYMBOL), (0, 0), mask)


def symbols():
    """Black keys with their symbols."""
    size = (round((X1 - X0) * PX), round((Y1 - Y0) * PX))
    p = Image.new("RGB", size, tuple(round(c * 255) for c in BLACK))
    w = 0.02
    t, c, x, s = (1.634, 1.115), (2.023, 0.728), (1.634, 0.342), (1.254, 0.725)
    tri = [(t[0] + 0.108 * math.sin(a), t[1] - 0.012 + 0.108 * math.cos(a)) for a in (0, 2 * math.pi / 3, 4 * math.pi / 3, 0)]
    q, m = 0.076, 0.074
    marks = [
        ("line", tri, w),
        ("ring", (c, 0.09), w),
        ("line", [(x[0] - q, x[1] - q), (x[0] + q, x[1] + q)], w),
        ("line", [(x[0] - q, x[1] + q), (x[0] + q, x[1] - q)], w),
        ("line", [(s[0] - m, s[1] - m), (s[0] + m, s[1] - m), (s[0] + m, s[1] + m), (s[0] - m, s[1] + m), (s[0] - m, s[1] - m)], w),
    ]
    for (cx, cy), a in (((-1.635, 1.03), 90), ((-1.655, 0.42), -90), ((-1.95, 0.738), 180), ((-1.34, 0.722), 0)):
        turn = lambda u, v: (cx + u * math.cos(math.radians(a)) - v * math.sin(math.radians(a)), cy + u * math.sin(math.radians(a)) + v * math.cos(math.radians(a)))
        marks.append(("fill", [turn(0.035, 0), turn(-0.022, 0.036), turn(-0.022, -0.036)], 0))
    draw_marks(p, marks)
    return p


def shell():
    p = fade().resize((round((X1 - X0) * PX), round((Y1 - Y0) * PX)), Image.BOX)
    w = 0.013
    marks = [("line", [(1.17, y), (1.25, y)], w) for y in (1.465, 1.495, 1.525)]
    for a in (-24, 0, 24):
        s, c = math.sin(math.radians(a)), math.cos(math.radians(a))
        marks.append(("line", [(-1.21 + 0.085 * s, 1.40 + 0.085 * c), (-1.21 + 0.135 * s, 1.40 + 0.135 * c)], w))
    draw_marks(p, marks)
    return p


def material(name, color=(1, 1, 1), rough=0.3, coat=0.0, picture=None, glow=None, metal=0.0):
    m = {"name": name, "pbrMetallicRoughness": {"baseColorFactor": [*map(float, linear(color)), 1.0], "metallicFactor": metal, "roughnessFactor": rough}}
    if picture is not None:
        m["pbrMetallicRoughness"]["baseColorTexture"] = {"index": picture}
    if coat:
        m["extensions"] = {"KHR_materials_clearcoat": {"clearcoatFactor": coat, "clearcoatRoughnessFactor": 0.05}}
    if glow:
        m["emissiveFactor"] = list(glow)
    return m


MATERIALS = [
    material("shell", rough=0.32, coat=1.0, picture=0),
    material("keys", rough=0.25, coat=1.0, picture=1),
    material("touchpad", BLACK, 0.3, 0.6),
    material("sticks", BLUE, 0.42),
    material("triggers", (0.075, 0.078, 0.085), 0.42),
    material("metal", (0.42, 0.45, 0.5), 0.3),
    material("silver", (0.93, 0.94, 0.96), 0.22, metal=1.0),
    material("dark", (0.012, 0.014, 0.02), 0.5),
    material("light", (0.03, 0.03, 0.4), 0.5, glow=(0.12, 0.15, 1.0)),
]
INDEX = {m["name"]: i for i, m in enumerate(MATERIALS)}


def paint_for(name):
    """The new material of a part, or None to leave the part out."""
    if "logo" in name or "decal" in name or name.startswith("ps"):
        return None
    if name.startswith(("white-shell-left", "white-shell-right", "back-shell", "black-front-shell")):
        return "shell"
    if name.startswith("touchpad__surface"):
        return "touchpad"
    if name.startswith("lights__touchpad"):
        return "light"
    if name.startswith(("l1", "r1", "l2", "r2")):
        return "triggers"
    if "stick-well" in name or "stick__" in name:
        return "sticks"
    if name.startswith("mute__button"):
        return "metal"
    if name.startswith(("triangle", "square", "cross", "circle", "up", "down", "left", "right", "options", "create")):
        return "keys"
    return "dark"


def on_the_front(at, normal):
    """Lays a shape made around (0, 0, 0) on the sloping front, where the logo was."""
    lean = math.radians(HOME[3])
    lie = np.array([[1, 0, 0], [0, math.cos(lean), math.sin(lean)], [0, -math.sin(lean), math.cos(lean)]])
    return at @ lie + HOME[:3], normal @ lie


def home_key():
    """The round key: a flat top with a soft rim."""
    rings = [(0.0, 0.030), (0.172, 0.030), (0.184, 0.0285), (0.194, 0.023), (0.200, 0.014), (0.203, 0.0), (0.203, -0.08)]
    n = 72
    turn = np.linspace(0, 2 * np.pi, n, endpoint=False)
    at = np.array([(r * np.cos(a), r * np.sin(a), z) for r, z in rings for a in turn])
    lean = np.radians([0, 0, 18, 45, 72, 90, 90])  # of the surface at each ring
    normal = np.array([(np.sin(s) * np.cos(a), np.sin(s) * np.sin(a), np.cos(s)) for s in lean for a in turn])
    corners = []
    for k in range(len(rings) - 1):
        for i in range(n):
            a, b, c, d = k * n + i, k * n + (i + 1) % n, (k + 1) * n + i, (k + 1) * n + (i + 1) % n
            corners += [(a, c, d), (a, d, b)]
    return *on_the_front(at, normal), np.array(corners)


def emblem():
    """A silver V with a small v inside it, cut like a blade: every arm has a ridge along its middle."""
    low = 0.026
    faces = []
    # Per letter: outer and inner end of an arm, outer and inner point at the bottom, height of the ridge.
    for out, inn, tip, crotch, high in (
        ((0.152, 0.112), (0.088, 0.112), (0.0, -0.145), (0.0, -0.035), 0.078),
        ((0.063, 0.112), (0.029, 0.112), (0.0, 0.008), (0.0, 0.060), 0.056),
    ):
        ridge_top = ((out[0] + inn[0]) / 2 - 0.004, out[1] - 0.012, high)
        ridge_low = (0.0, (tip[1] + crotch[1]) / 2, high)
        o, i, t, c = (*out, low), (*inn, low), (*tip, low), (*crotch, low)
        for flat in ([o, ridge_top, ridge_low, t], [ridge_top, i, c, ridge_low], [o, i, ridge_top]):
            faces += [flat, [(-x, y, z) for x, y, z in reversed(flat)]]
    at, normal, corners = [], [], []
    for flat in faces:
        flat = np.array(flat)
        out = np.cross(flat[1] - flat[0], flat[2] - flat[0])
        if out[2] < 0:
            flat, out = flat[::-1], -out
        first = len(at)
        at.extend(flat)
        normal.extend([out / np.linalg.norm(out)] * len(flat))
        corners += [(first, first + k, first + k + 1) for k in range(1, len(flat) - 1)]
    return *on_the_front(np.array(at), np.array(normal)), np.array(corners)


def main():
    raw = Path(sys.argv[1]).read_bytes()
    if not hashlib.sha256(raw).hexdigest().startswith(SOURCE):
        sys.exit("This is not the model this script was written for.")
    n = struct.unpack("<I", raw[12:16])[0]
    old, blob = json.loads(raw[20 : 20 + n]), raw[28 + n :]

    def read(i):
        a = old["accessors"][i]
        v = old["bufferViews"][a["bufferView"]]
        kind = np.dtype({5123: "<u2", 5125: "<u4", 5126: "<f4"}[a["componentType"]])
        width = {"SCALAR": 1, "VEC2": 2, "VEC3": 3}[a["type"]]
        step = v.get("byteStride", kind.itemsize * width)
        start = v.get("byteOffset", 0) + a.get("byteOffset", 0)
        return np.ndarray((a["count"], width), kind, blob, start, (step, kind.itemsize)).copy()

    views, accessors, body = [], [], bytearray()

    def add(data, target=None):
        body.extend(b"\0" * (-len(body) % 4))
        views.append({"buffer": 0, "byteOffset": len(body), "byteLength": len(data), **({"target": target} if target else {})})
        body.extend(data)
        return len(views) - 1

    def accessor(a, kind, component, target, **more):
        accessors.append({"bufferView": add(a.tobytes(), target), "componentType": component, "count": len(a), "type": kind, **more})
        return len(accessors) - 1

    parts = [("home__button", "keys", *home_key()), ("emblem", "silver", *emblem())]
    for node in old["nodes"]:
        if "mesh" in node and (paint := paint_for(node["name"])):
            part, = old["meshes"][node["mesh"]]["primitives"]
            shape = [read(part["attributes"][k]) for k in ("POSITION", "NORMAL")]
            parts.append((node["name"].split("__Object")[0], paint, *shape, read(part["indices"])))

    nodes, meshes = [], []
    for name, paint, at, normal, corners in parts:
        at, normal = at.astype("<f4"), normal.astype("<f4")
        uv = np.stack([(at[:, 0] - X0) / (X1 - X0), (Y1 - at[:, 1]) / (Y1 - Y0)], 1).astype("<f4")
        if paint == "shell":
            uv[normal[:, 2] < 0, 0] = 0.001  # only the paint reaches the back, not the marks
        corners = corners.astype("<u4" if len(at) > 65535 else "<u2")
        attributes = {
            "POSITION": accessor(at, "VEC3", 5126, 34962, min=at.min(0).tolist(), max=at.max(0).tolist()),
            "NORMAL": accessor(normal, "VEC3", 5126, 34962),
        }
        if paint in ("shell", "keys"):
            attributes["TEXCOORD_0"] = accessor(uv, "VEC2", 5126, 34962)
        indices = accessor(corners.reshape(-1, 1), "SCALAR", 5123 if corners.dtype == "<u2" else 5125, 34963)
        meshes.append({"name": name, "primitives": [{"attributes": attributes, "indices": indices, "material": INDEX[paint]}]})
        nodes.append({"name": name, "mesh": len(meshes) - 1})

    images = [{"name": k, "mimeType": "image/png", "bufferView": add(png(p))} for k, p in (("shell", shell()), ("keys", symbols()))]
    nodes.append({"name": "controller", "children": list(range(len(nodes)))})
    new = {
        "asset": {
            "version": "2.0",
            "generator": "paint_model.py",
            "copyright": '"PS5 Controller" by Taohid Animation (sketchfab.com/taohidanimation), CC BY 4.0, repainted, with a new emblem in place of the logo',
            "extras": {
                "source": "https://sketchfab.com/3d-models/ps5-controller-b7bb9c5102a04cb0b1966c6d02bad7d6",
                "license": "CC-BY-4.0 (http://creativecommons.org/licenses/by/4.0/)",
            },
        },
        "extensionsUsed": ["KHR_materials_clearcoat"],
        "scene": 0,
        "scenes": [{"nodes": [len(nodes) - 1]}],
        "nodes": nodes,
        "meshes": meshes,
        "materials": MATERIALS,
        "textures": [{"source": 0, "sampler": 0}, {"source": 1, "sampler": 0}],
        "samplers": [{"magFilter": 9729, "minFilter": 9987, "wrapS": 33071, "wrapT": 33071}],
        "images": images,
        "accessors": accessors,
        "bufferViews": views,
        "buffers": [{"byteLength": len(body) + -len(body) % 4}],
    }
    body.extend(b"\0" * (-len(body) % 4))
    head = json.dumps(new, separators=(",", ":")).encode()
    head += b" " * (-len(head) % 4)
    out = HERE / "controller.glb"
    out.write_bytes(
        struct.pack("<4sII", b"glTF", 2, 28 + len(head) + len(body))
        + struct.pack("<I4s", len(head), b"JSON") + head + struct.pack("<I4s", len(body), b"BIN\0") + body
    )
    print(out.name, out.stat().st_size, "bytes,", len(nodes) - 1, "parts")


main()
