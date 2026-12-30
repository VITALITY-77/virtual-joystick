"""Makes the logo, icon.png and icon.ico: the 3D controller on a glossy dark blue tile.

    python make_icon.py        (needs what render_model.py needs)
"""
import numpy as np
from PIL import Image, ImageChops, ImageDraw, ImageFilter

import render_model

N = 1024


def blur(im, r):
    return im.filter(ImageFilter.GaussianBlur(r))


def controller(width):
    light = render_model.Studio().picture(1100, 860, 48, yaw=-20, pitch=24, view=render_model.SIZE * 1.1)
    im = render_model.develop(light)
    im = im.rotate(10, Image.BICUBIC, expand=True)
    im = im.crop(im.getbbox())
    return im.resize((width, round(im.height * width / im.width)), Image.LANCZOS)


def tile():
    y, x = np.mgrid[0:N, 0:N] / N
    t = np.clip((x + y) / 2, 0, 1)[..., None]
    c = np.array([16, 74, 138]) * (1 - t) + np.array([5, 12, 40]) * t
    glow = np.exp(-(((x - .5) / .36) ** 2 + ((y - .56) / .30) ** 2))[..., None]
    c = c + (np.array([20, 150, 235]) - c) * glow * .55
    im = Image.fromarray(c.clip(0, 255).astype(np.uint8)).convert("RGBA")
    mask = Image.new("L", (N * 2, N * 2))
    ImageDraw.Draw(mask).rounded_rectangle((32, 32, N * 2 - 33, N * 2 - 33), 440, fill=255)
    mask = mask.resize((N, N), Image.LANCZOS)
    # Glass rim: bright at the top left, dim at the bottom right.
    inside = mask.filter(ImageFilter.MinFilter(15))
    rim = np.asarray(blur(ImageChops.subtract(mask, inside), 1.5), float) * (.95 - .8 * (x + y) / 2)
    im.paste((190, 232, 255, 255), mask=Image.fromarray(rim.clip(0, 255).astype(np.uint8)))
    return im, mask


def logo():
    im, mask = tile()
    pad = controller(880)
    whole = Image.new("RGBA", (N, N))
    whole.alpha_composite(pad, ((N - pad.width) // 2, (N - pad.height) // 2 + 8))
    alpha = whole.getchannel("A")
    im.paste((40, 190, 255, 255), mask=blur(alpha, 26).point(lambda v: v * .5))  # light behind it
    im.paste((0, 4, 18, 255), mask=blur(ImageChops.offset(alpha, 0, 46), 26).point(lambda v: v * .75))
    im.alpha_composite(whole)
    im.putalpha(mask)
    return im


art = logo()
art.resize((512, 512), Image.LANCZOS).save("icon.png", optimize=True)
art.save("icon.ico", sizes=[(s, s) for s in (16, 20, 24, 32, 40, 48, 64, 128, 256)])
