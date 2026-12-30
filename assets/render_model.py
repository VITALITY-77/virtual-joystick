"""Photographs controller.glb in a small light studio, with the Mitsuba 3 path tracer.

    pip install mitsuba numpy pillow
    python render_model.py app                     pad.png and knob.png for the app
    python render_model.py spin FOLDER [part of]   the turning controller, one picture per frame
    python render_model.py join FOLDER             ... and ../docs/controller-3d.webp from them
    python render_model.py look OUT.png [yaw pitch [samples]]
    python render_model.py where                   where the keys are, for src/padview.rs

The pictures are cleaned with Intel's Open Image Denoise when its oidnDenoise program
(github.com/RenderKit/oidn) is on the PATH or named in the variable OIDN.
"""
import json
import math
import os
import shutil
import struct
import subprocess
import sys
import tempfile
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw

HERE = Path(__file__).parent
ORIGIN, SIZE = np.array([187.0, 95.0]), np.array([650.0, 465.0])  # as in padview.rs
CENTRE, UNIT = ORIGIN + SIZE / 2, 119.0  # picture units per model unit
FAR = 42.0  # from the camera to the model: far away, so that the picture is nearly flat
# In the app the camera looks a little from above: that shows the triggers behind the bumpers.
TILT, LIFT = 14.0, 0.09


def load():
    raw = (HERE / "controller.glb").read_bytes()
    n = struct.unpack("<I", raw[12:16])[0]
    d, blob = json.loads(raw[20 : 20 + n]), raw[28 + n :]

    def read(i):
        a = d["accessors"][i]
        v = d["bufferViews"][a["bufferView"]]
        kind = {5123: "<u2", 5125: "<u4", 5126: "<f4"}[a["componentType"]]
        width = {"SCALAR": 1, "VEC2": 2, "VEC3": 3}[a["type"]]
        return np.frombuffer(blob, kind, a["count"] * width, v["byteOffset"]).reshape(-1, width)

    parts = {}
    for node in d["nodes"]:
        if "mesh" in node:
            p = d["meshes"][node["mesh"]]["primitives"][0]
            a = p["attributes"]
            uv = read(a["TEXCOORD_0"]) if "TEXCOORD_0" in a else None
            parts[node["name"]] = (read(a["POSITION"]), read(a["NORMAL"]), uv, read(p["indices"]).reshape(-1, 3), p["material"])
    pictures = []
    for i in d["images"]:
        v = d["bufferViews"][i["bufferView"]]
        pictures.append(blob[v["byteOffset"] : v["byteOffset"] + v["byteLength"]])
    return parts, d["materials"], pictures


class Studio:
    def __init__(self):
        import mitsuba as mi

        mi.set_variant("scalar_rgb")
        mi.set_log_level(mi.LogLevel.Error)
        self.mi, self.T = mi, mi.ScalarTransform4f
        self.folder = tempfile.TemporaryDirectory()
        self.parts, materials, pictures = load()
        files = []
        for i, data in enumerate(pictures):
            files.append(Path(self.folder.name) / f"{i}.png")
            files[-1].write_bytes(data)
        self.materials = []
        for m in materials:
            p = m["pbrMetallicRoughness"]
            colour = {"type": "rgb", "value": p["baseColorFactor"][:3]}
            if "baseColorTexture" in p:
                colour = {"type": "bitmap", "filename": str(files[p["baseColorTexture"]["index"]]), "wrap_mode": "clamp"}
            # The clear lacquer on top decides how sharp the lamps are mirrored.
            coat = m.get("extensions", {}).get("KHR_materials_clearcoat")
            rough = coat["clearcoatRoughnessFactor"] if coat else p["roughnessFactor"]
            look = {"type": "roughplastic", "int_ior": 1.5, "nonlinear": False, "diffuse_reflectance": colour}
            if p["metallicFactor"] > 0.5:
                look = {"type": "roughconductor", "material": "Ag", "specular_reflectance": colour}
            self.materials.append(({**look, "distribution": "ggx", "alpha": rough * rough}, m.get("emissiveFactor")))

    def mesh(self, name):
        at, normal, uv, corners, _ = self.parts[name]
        file = Path(self.folder.name) / f"{name}.ply"
        if not file.exists():
            columns = [at, normal] + ([uv] if uv is not None else [])
            names = ["x", "y", "z", "nx", "ny", "nz"] + (["s", "t"] if uv is not None else [])
            faces = np.zeros(len(corners), [("n", "u1"), ("i", "<i4", 3)])
            faces["n"], faces["i"] = 3, corners
            head = f"ply\nformat binary_little_endian 1.0\nelement vertex {len(at)}\n"
            head += "".join(f"property float {c}\n" for c in names)
            head += f"element face {len(faces)}\nproperty list uchar int vertex_indices\nend_header\n"
            file.write_bytes(head.encode() + np.hstack(columns).astype("<f4").tobytes() + faces.tobytes())
        return str(file)

    def lamp(self, yaw, at, size, power):
        """A softbox: bright in the middle and dark at the rim. It goes around with the camera."""
        n = 128
        g = np.linspace(-1, 1, n)
        edge = np.clip((1 - np.abs(g)) / SOFT, 0, 1)
        edge = edge * edge * (3 - 2 * edge)
        glow = np.repeat((edge[:, None] * edge[None, :] * power)[:, :, None], 3, 2).astype("f4")
        T = self.T()
        return {
            "type": "rectangle",
            "to_world": T.rotate([0, 1, 0], yaw).look_at(origin=list(at), target=[0, 0, 0], up=[0, 1, 0.01]).scale([size[0], size[1], 1]),
            "light": {"type": "area", "radiance": {"type": "bitmap", "bitmap": self.mi.Bitmap(glow), "raw": True}},
        }

    def camera(self, width, height, yaw, pitch, view, aim, lift, film, samples, seed):
        y, p = math.radians(yaw), math.radians(pitch)
        away = np.array([math.sin(y) * math.cos(p), math.sin(p), math.cos(y) * math.cos(p)])
        # `aim` is a place in the picture, in picture units from its middle.
        side, up = np.array([math.cos(y), 0, -math.sin(y)]), np.array([-math.sin(y) * math.sin(p), math.cos(p), -math.cos(y) * math.sin(p)])
        target = np.array([0, lift, 0]) + (side * aim[0] - up * aim[1]) / UNIT
        return {
            "type": "perspective",
            "fov_axis": "x",
            "fov": math.degrees(2 * math.atan(view[0] / UNIT / 2 / FAR)),
            "to_world": self.T().look_at(origin=(target + away * FAR).tolist(), target=target.tolist(), up=[0, 1, 0]),
            "film": {"type": "hdrfilm", "width": width, "height": height, **film},
            "sampler": {"type": "multijitter", "sample_count": samples, "seed": seed},
        }

    def picture(self, width, height, samples, names=None, yaw=0.0, pitch=TILT, view=SIZE, aim=(0.0, 0.0), lift=0.0, seed=0, dim={}):
        """An array of (red, green, blue, cover), light not yet turned into screen colours.
        `dim` turns lamps down: number of the lamp, share of its power that is left."""
        shapes = {n: {"type": "ply", "filename": self.mesh(n)} for n in names or self.parts}
        # Square pixels: the noise of neighbours must not be mixed before it is cleaned away.
        film = {"pixel_format": "rgb", "filter": {"type": "box"}}
        camera = self.camera(width, height, yaw, pitch, view, aim, lift, film, samples, seed)

        # First how much of each pixel is covered: everything white on black.
        white = {"type": "diffuse", "reflectance": {"type": "rgb", "value": 1.0}}
        scene = {n: {**s, "bsdf": white} for n, s in shapes.items()}
        scene.update(type="scene", integrator={"type": "aov", "aovs": "white:albedo"}, camera=camera)
        cover = np.array(self.mi.render(self.mi.load_dict(scene)))[..., -1:].clip(0, 1)

        for n, s in shapes.items():
            s["bsdf"], glow = self.materials[self.parts[n][4]]
            if glow:
                s["light"] = {"type": "area", "radiance": {"type": "rgb", "value": glow}}
        scene = {
            "type": "scene",
            "integrator": {"type": "aov", "aovs": "colour:albedo,normal:sh_normal", "light": {"type": "path", "max_depth": 7}},
            "camera": camera,
            "air": {"type": "constant", "radiance": {"type": "rgb", "value": AIR}},
            **{f"lamp{i}": self.lamp(yaw, at, size, power * dim.get(i, 1.0)) for i, (at, size, power) in enumerate(LAMPS)},
            **shapes,
        }
        out = np.array(self.mi.render(self.mi.load_dict(scene)))
        light = self.clean(out[..., :3], out[..., -6:-3], out[..., -3:])
        return np.concatenate([light - np.array(AIR) * (1 - cover), cover], 2)

    def clean(self, *layers):
        tool = os.environ.get("OIDN") or shutil.which("oidnDenoise")
        if not tool:
            return layers[0]
        folder, (h, w, _) = Path(self.folder.name), layers[0].shape
        files = [str(folder / f"{n}.pfm") for n in ("light", "colour", "normal", "clean")]
        for file, layer in zip(files, layers):
            Path(file).write_bytes(f"PF\n{w} {h}\n-1.0\n".encode() + layer[::-1].astype("<f4").tobytes())
        subprocess.run([tool, "-d", "cpu", "--hdr", files[0], "--alb", files[1], "--nrm", files[2], "-o", files[3]], check=True, stdout=subprocess.DEVNULL)
        data = Path(files[3]).read_bytes().split(b"\n", 3)[3]
        return np.frombuffer(data, "<f4").reshape(h, w, 3)[::-1]

    def keys(self):
        """For every point of the app's picture (two per unit), the name of the part there."""
        w, h = (2 * SIZE).astype(int)
        film = {"filter": {"type": "box"}}
        scene = {
            "type": "scene",
            "integrator": {"type": "aov", "aovs": "part:shape_index"},
            "camera": self.camera(int(w), int(h), 0, TILT, SIZE, (0, 0), LIFT, film, 1, 0),
            **{f"part-{n}": {"type": "ply", "filename": self.mesh(n)} for n in self.parts},
        }
        scene = self.mi.load_dict(scene)
        names = [""] + [s.id().removeprefix("part-") for s in scene.shapes()]
        return np.array(names)[np.rint(np.array(self.mi.render(scene))[..., -1]).astype(int)]


AIR = [0.045, 0.055, 0.075]  # the light from everywhere
SOFT = 0.22  # the share of a lamp that fades out towards its rim: small, so the gloss looks wet
# Place, half size and power. They stand outside the camera's view.
LAMPS = [
    ((0, 15, 9), (11, 2.2), 22.0),
    ((-15, -3, 11), (0.9, 15), 26.0),
    ((15, -3, 11), (0.9, 15), 26.0),
    ((0, 9, -14), (9, 2), 26.0),
    ((-9, 17, 21), (8, 6), 5.5),
    ((12, 2, 26), (2, 7), 7.0),
]


def develop(light, exposure=1.25):
    """Screen colours with a soft shoulder, and the cover as alpha."""
    cover = np.clip(light[..., 3:], 0, 1)
    c = np.maximum(light[..., :3] / np.maximum(cover, 1e-4), 0) * exposure
    knee = 0.7
    c = np.where(c < knee, c, knee + (1 - knee) * (1 - np.exp(-(c - knee) / (1 - knee))))
    c = np.where(c <= 0.0031308, c * 12.92, 1.055 * np.maximum(c, 1e-9) ** (1 / 2.4) - 0.055)
    return Image.fromarray((np.concatenate([np.clip(c, 0, 1), cover], 2) * 255 + 0.5).astype("u1"), "RGBA")


STICKS = ("left-stick__head-and-shaft", "right-stick__head-and-shaft")
KNOB = 50.0  # half the width of knob.png in picture units


def head(studio, name):
    """The head of a stick: its place in the model as the camera sees it, and in the picture."""
    v = studio.parts[name][0]
    v = v[np.abs(v[:, 2].max() - 0.09 - v[:, 2]) < 0.01]  # where it is widest
    x, y, z = (v.min(0) + v.max(0)) / 2
    s, c = math.sin(math.radians(TILT)), math.cos(math.radians(TILT))
    flat = np.array([x, LIFT - (y * c - z * s)]) * UNIT
    return flat, CENTRE + flat * FAR / (FAR - (y * s + z * c))


def box(seen, name):
    """Middle and size of the part, as far as it can be seen, in picture units."""
    y, x = np.nonzero(seen == name)
    lo, hi = np.array([x.min(), y.min()]) / 2, np.array([x.max() + 1, y.max() + 1]) / 2
    return ORIGIN + (lo + hi) / 2, hi - lo


def app():
    studio = Studio()
    body = [n for n in studio.parts if n not in STICKS]
    develop(studio.picture(1300, 930, 64, body, lift=LIFT)).save(HERE / "pad.png", optimize=True)
    knob(studio)


def knob(studio):
    """The left stick from straight ahead, its head in the middle; the app uses it for both."""
    light = studio.picture(300, 300, 200, STICKS[:1], view=(2 * KNOB, 2 * KNOB), aim=head(studio, STICKS[0])[0], lift=LIFT)
    develop(light).save(HERE / "knob.png", optimize=True)


TURN = 480  # pictures for one turn, at 60 a second
PAGE = (720, 600)


def calm(yaw):
    """The flat back mirrors a whole side lamp for a moment, a hard white flash in a film.
    That lamp goes down to a glint while it does."""
    dim = {}
    for lamp, flash in ((2, 153.4), (1, 206.6)):
        x = min(max((abs(yaw - flash) - 4) / 13, 0), 1)
        dim[lamp] = 0.1 + 0.9 * x * x * (3 - 2 * x)
    return dim


def spin(folder, part=0, of=1):
    """Leaves out pictures that are there already, so it can be stopped, and shared by several runs."""
    studio, folder = Studio(), Path(folder)
    folder.mkdir(exist_ok=True)
    # Seen from the side the grips hang lower than the shoulder keys stand up: a taller picture,
    # of which the page is the part a little below the middle.
    w, h, top = PAGE[0], PAGE[1] + 60, 55
    for i in range(int(part), TURN, int(of)):
        file = folder / f"{i:03}.png"
        if not file.exists():
            turn = 2 * math.pi * i / TURN
            yaw = math.degrees(turn)
            light = studio.picture(w, h, 12, yaw=yaw, pitch=TILT + 5 * math.sin(turn), view=np.array([1.0, h / w]) * 735, lift=0.02, seed=i, dim=calm(yaw))
            develop(light[top : top + PAGE[1]]).save(file)


def stage():
    """What the turning controller stands in front of: a dark card with a blue glow."""
    w, h = PAGE
    y, x = np.mgrid[0:h, 0:w]
    glow = np.exp(-(((x / w - 0.5) / 0.34) ** 2 + ((y / h - 0.56) / 0.34) ** 2))[..., None]
    c = np.array([5, 8, 18]) * (1 - glow) + np.array([14, 50, 112]) * glow
    c = c + np.random.default_rng(2).uniform(0, 1, (h, w, 1))
    mask = Image.new("L", (4 * w, 4 * h))
    ImageDraw.Draw(mask).rounded_rectangle((0, 0, 4 * w - 1, 4 * h - 1), 4 * 28, fill=255)
    card = Image.fromarray(c.astype("u1")).convert("RGBA")
    card.putalpha(mask.resize(PAGE, Image.LANCZOS))
    return card


def join(folder):
    card, frames = stage(), []
    for file in sorted(Path(folder).glob("*.png")):
        frames.append(card.copy())
        frames[-1].alpha_composite(Image.open(file))
    # 60 a second; the format counts in whole milliseconds.
    times = [(17, 17, 16)[i % 3] for i in range(len(frames))]
    out = HERE.parent / "docs" / "controller-3d.webp"
    frames[0].save(out, save_all=True, append_images=frames[1:], duration=times, loop=0, quality=78, method=4)
    print(len(frames), "pictures,", out.stat().st_size, "bytes")


def where():
    studio = Studio()
    for name in STICKS:
        print(f"{name:32} head {head(studio, name)[1].round(1)}")
    seen = studio.keys()
    for name in sorted(set(seen.flat)):
        if any(k in name for k in ("__cap", "button", "stick__", "trigger", "bumper")):
            (x, y), (w, h) = box(seen, name)
            print(f"{name:32} middle {x:6.1f} {y:6.1f}  size {w:5.1f} x {h:5.1f}")
    # The shoulder keys are curved: x, top y, bottom y at a few places.
    for name in ("l2__trigger", "l1__bumper"):
        columns = np.nonzero((seen == name).sum(0) > 4)[0]
        curve = []
        for x in np.linspace(columns[0], columns[-1], 12).astype(int):
            y = np.nonzero(seen[:, x] == name)[0]
            curve.append(f"({ORIGIN[0] + x / 2:.1f}, {ORIGIN[1] + y[0] / 2:.1f}, {ORIGIN[1] + (y[-1] + 1) / 2:.1f})")
        print(name, ", ".join(curve))


def look(out, yaw=0.0, pitch=TILT, samples=16):
    p = develop(Studio().picture(780, 558, int(samples), yaw=float(yaw), pitch=float(pitch), lift=LIFT))
    back = Image.new("RGBA", p.size, (13, 30, 58, 255))
    back.alpha_composite(p)
    back.convert("RGB").save(out)


if __name__ == "__main__":
    {"app": app, "spin": spin, "join": join, "where": where, "look": look}[sys.argv[1]](*sys.argv[2:])
