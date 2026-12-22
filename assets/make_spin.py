"""Renders ../docs/controller-3d.webp, the turning controller in the README, from pad.png and
knob.png: a stack of flat layers in perspective. `python make_spin.py 0` renders one still."""
import math
import sys
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFilter

W, H = 900, 520
FRAMES, MS = 48, 62
EYE = 2600  # distance to the viewer, in pad pixels
ZOOM = 0.47
DETAIL = 0.6  # pictures are shrunk to this first, close to the size they are drawn at
WELLS = [(444, 464), (856, 464)]

pad = Image.open("pad.png").convert("RGBA")
knob = Image.open("knob.png").convert("RGBA").resize((156, 156), Image.LANCZOS)
PAD_H = pad.height


def shrink(im):
    return im.resize((round(im.width * DETAIL), round(im.height * DETAIL)), Image.LANCZOS)


pad, knob = shrink(pad), shrink(knob)


def flat(im, shade):
    """The outline of `im` in one colour, darker towards the top like the shell."""
    y = np.linspace(0, 1, im.height)[:, None, None]
    top, low = np.array([10, 14, 22]), np.array([0, 92, 150])
    mix = np.clip((y - 0.25) / 0.3, 0, 1)
    rgb = np.broadcast_to((top * (1 - mix) + low * mix) * shade, (im.height, im.width, 3))
    return Image.fromarray(np.dstack([rgb.astype("uint8"), np.asarray(im)[..., 3]]), "RGBA")


def project(x, y, z, yaw, pitch):
    x, z = x * math.cos(yaw) + z * math.sin(yaw), z * math.cos(yaw) - x * math.sin(yaw)
    y, z = y * math.cos(pitch) - z * math.sin(pitch), z * math.cos(pitch) + y * math.sin(pitch)
    k = ZOOM * EYE / (EYE - z)
    return W / 2 + x * k, H / 2 + y * k


def place(canvas, im, cx, cy, z, yaw, pitch, grow=1.0):
    """Draws `im`, centred on cx, cy (from the pad's middle) at height z."""
    w, h = im.size
    src = [(0, 0), (w, 0), (w, h), (0, h)]
    grow /= DETAIL
    dst = [project(cx + (x - w / 2) * grow, cy + (y - h / 2) * grow, z, yaw, pitch) for x, y in src]
    rows, want = [], []
    for (u, v), (x, y) in zip(src, dst):
        rows += [[x, y, 1, 0, 0, 0, -u * x, -u * y], [0, 0, 0, x, y, 1, -v * x, -v * y]]
        want += [u, v]
    box = [math.floor(min(p[0] for p in dst)), math.floor(min(p[1] for p in dst)),
           math.ceil(max(p[0] for p in dst)), math.ceil(max(p[1] for p in dst))]
    a, b, c, d, e, f, g, i = np.linalg.solve(rows, want)
    # The same mapping, counted from the corner of the box that is drawn.
    c, f, one = a * box[0] + b * box[1] + c, d * box[0] + e * box[1] + f, g * box[0] + i * box[1] + 1
    coefs = [n / one for n in (a, b, c, d, e, f, g, i)]
    size = (box[2] - box[0], box[3] - box[1])
    piece = im.convert("RGBa").transform(size, Image.Transform.PERSPECTIVE, coefs, Image.Resampling.BICUBIC)
    canvas.alpha_composite(piece.convert("RGBA"), (max(box[0], 0), max(box[1], 0)), (max(-box[0], 0), max(-box[1], 0)))


def backdrop():
    y, x = np.mgrid[0:H, 0:W].astype(float)
    rgb = np.zeros((H, W, 3)) + [6, 14, 30]
    for cx, cy, r, color in [(W * .5, H * .45, 420, (0, 62, 112)), (W * .12, H * .1, 330, (0, 40, 70)), (W * .92, H * .95, 380, (44, 18, 92))]:
        rgb += np.clip(1 - np.hypot(x - cx, y - cy) / r, 0, 1)[..., None] ** 2 * color
    im = Image.fromarray(np.clip(rgb, 0, 255).astype("uint8")).convert("RGBA")
    mask = Image.new("L", (W * 4, H * 4))
    ImageDraw.Draw(mask).rounded_rectangle((0, 0, W * 4 - 1, H * 4 - 1), 28 * 4, fill=255)
    im.putalpha(mask.resize((W, H), Image.LANCZOS))
    return im


BACK = backdrop()
SHELL = [(z, flat(pad, 0.55 + 0.45 * (z + 100) / 100)) for z in range(-100, 0, 9)]
STEM = flat(knob, 0.7)


def frame(i):
    turn = 2 * math.pi * i / FRAMES
    yaw, pitch = math.radians(30) * math.sin(turn), math.radians(-14 + 9 * math.cos(turn))
    art = Image.new("RGBA", (W, H))
    mx, my = 650, PAD_H / 2 + 20
    for z, layer in SHELL:
        # The shell is rounder at the back.
        place(art, layer, 0, -20, z, yaw, pitch, 1 - 0.10 * (z / 100) ** 2)
    place(art, pad, 0, -20, 0, yaw, pitch)
    stick = 26 * math.cos(turn * 2), 26 * math.sin(turn * 2)
    for n, (x, y) in enumerate(WELLS):
        dx, dy = stick if n else (0, 0)
        for z in range(0, 40, 8):
            place(art, STEM, x - mx + dx * z / 40, y - my + dy * z / 40, z, yaw, pitch)
        place(art, knob, x - mx + dx, y - my + dy, 42, yaw, pitch)
    shadow = Image.new("RGBA", (W, H), (0, 0, 0, 0))
    shadow.putalpha(art.getchannel("A").filter(ImageFilter.GaussianBlur(16)).point(lambda v: v * 0.6))
    out = BACK.copy()
    out.alpha_composite(shadow.crop((0, 0, W, H - 26)), (0, 26))
    out.alpha_composite(art)
    out.putalpha(BACK.getchannel("A"))
    return out


if __name__ == "__main__":
    docs = Path("../docs")
    docs.mkdir(exist_ok=True)
    if len(sys.argv) > 1:
        frame(int(sys.argv[1])).save("still.png")
    else:
        frames = [frame(i) for i in range(FRAMES)]
        frames[0].save(docs / "controller-3d.webp", save_all=True, append_images=frames[1:], duration=MS, loop=0, quality=82, method=4)
        print((docs / "controller-3d.webp").stat().st_size // 1024, "KB")
