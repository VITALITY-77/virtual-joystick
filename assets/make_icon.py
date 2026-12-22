"""Renders the logo, icon.png and icon.ico, from pad.png and knob.png.

Usage, from this folder: python make_icon.py     (numpy + Pillow)

The blue controller, turned and tilted back, on a glossy dark blue tile.
"""
import numpy as np
from PIL import Image, ImageChops, ImageDraw, ImageFilter

N = 1024
S = 2                                        # pad.png pixels per picture unit
X0, Y0 = 187, 95                             # its top left corner, as in render_pad.py


def blur(im, r):
    return im.filter(ImageFilter.GaussianBlur(r))


def controller():
    pad = Image.open("pad.png").convert("RGBA")
    # Plain shell instead of the maker's mark: the colour beside it, row by row.
    a = np.asarray(pad).copy()
    x0, x1, y0, y1 = (482 - X0) * S, (542 - X0) * S, (306 - Y0) * S, (346 - Y0) * S
    a[y0:y1, x0:x1] = a[y0:y1, x0 - 2:x0 - 1]
    pad = Image.fromarray(a)
    knob = Image.open("knob.png").resize((76 * S, 76 * S), Image.LANCZOS)
    for x in (409, 615):
        at = ((x - 38 - X0) * S, (327 - 38 - Y0) * S)
        shade = Image.new("L", pad.size)
        ImageDraw.Draw(shade).ellipse((at[0], at[1] + 14, at[0] + 76 * S, at[1] + 14 + 76 * S), fill=150)
        pad.paste((0, 25, 55, 255), mask=ImageChops.multiply(blur(shade, 7), pad.getchannel("A")))
        pad.alpha_composite(knob, at)
    return pad


def tilt(im, size):
    """Seen from below its front edge: the top is farther away, so narrower."""
    w, h = im.size
    k = .07
    corners = [(w * k, h * .06), (w * (1 - k), h * .06), (w * 1.0, h), (0, h)]
    rows, target = [], []
    for (x, y), (u, v) in zip(corners, [(0, 0), (w, 0), (w, h), (0, h)]):
        rows += [[x, y, 1, 0, 0, 0, -u * x, -u * y], [0, 0, 0, x, y, 1, -v * x, -v * y]]
        target += [u, v]
    im = im.transform((w, h), Image.PERSPECTIVE, np.linalg.solve(np.array(rows, float), np.array(target, float)), Image.BICUBIC)
    im = im.rotate(14, Image.BICUBIC, expand=True)
    im = im.crop(im.getbbox())
    return im.resize((size, round(im.height * size / im.width)), Image.LANCZOS)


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
    pad = tilt(controller(), 930)
    at = ((N - pad.width) // 2, (N - pad.height) // 2 + 8)
    whole = Image.new("RGBA", (N, N))
    whole.alpha_composite(pad, at)
    alpha = whole.getchannel("A")
    im.paste((40, 190, 255, 255), mask=blur(alpha, 26).point(lambda v: v * .5))                      # light behind it
    im.paste((0, 4, 18, 255), mask=blur(ImageChops.offset(alpha, 0, 46), 26).point(lambda v: v * .75))
    side = Image.new("RGBA", (N, N), (0, 74, 122, 255))                                              # its thickness
    for d in range(18, 0, -1):
        im.paste(side, mask=ImageChops.offset(alpha, 0, d))
    im.paste((120, 205, 255, 255), mask=ImageChops.offset(alpha, 0, -3))                             # lit top edge
    im.alpha_composite(whole)
    im.putalpha(mask)
    return im


art = logo()
art.resize((512, 512), Image.LANCZOS).save("icon.png", optimize=True)
art.save("icon.ico", sizes=[(s, s) for s in (16, 20, 24, 32, 40, 48, 64, 128, 256)])
