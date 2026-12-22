"""Renders pad.png and knob.png: a front view of the black-to-blue DualSense.

Usage, from this folder: python render_pad.py [preview.png]     (numpy + Pillow)
DRAFT=1 renders at half size, for quick looks only.

Every part is a height map. Its slopes give surface normals, which are lit by a
key light and reflect a small "studio" of softboxes. Shapes were measured on
reference/6.png (left half, mirrored), colours on reference/3.png and 5.png.
The shoulder keys are the exception: painted flat after reference/4.png, with
their outlines given in output coordinates (the curves in src/padview.rs).
Output coordinates are the ones src/padview.rs uses for its hit areas.
"""
import os
import sys
import numpy as np
from PIL import Image, ImageDraw, ImageFilter

X0, Y0, W, H = 187, 95, 650, 465            # picture area
S = 1 if os.environ.get("DRAFT") else 2     # pixels per unit; DRAFT=1 for a quick look
CX = 512                                    # mirror axis
STICK, FACE, DPAD = (409, 327), (713, 247), (313, 247)
yy, xx = np.mgrid[0:H * S, 0:W * S].astype(np.float32)
xx, yy = (xx + .5) / S + X0, (yy + .5) / S + Y0
mx = CX - np.abs(xx - CX)                   # x folded onto the left half


def ref(points):
    """reference/6.png pixels -> picture coordinates."""
    return [(CX + (x - 640) * 1.481, 140 + (y - 208) * 1.481) for x, y in points]


def smooth(points, n=8):
    p, out = np.array(points, float), []
    for i in range(len(p)):
        a, b, c, d = (p[(i + j) % len(p)] for j in (-1, 0, 1, 2))
        for t in np.linspace(0, 1, n, endpoint=False):
            out.append(.5 * (2 * b + (c - a) * t + (2 * a - 5 * b + 4 * c - d) * t * t + (3 * b - a - 3 * c + d) * t ** 3))
    return np.array(out)


def sdf(poly, fold=True):
    """Signed distance to a polygon, positive inside, in picture units."""
    gy, gx = np.mgrid[0:H + 1, 0:W + 1].astype(np.float32)
    gx, gy = gx + X0, gy + Y0
    if fold:
        gx = gx[:, :CX - X0 + 1]; gy = gy[:, :CX - X0 + 1]
    best, inside = np.full(gx.shape, 1e9, np.float32), np.zeros(gx.shape, bool)
    ends = np.roll(poly, -1, 0)
    for (ax, ay), (bx, by) in zip(poly.astype(float).tolist(), ends.astype(float).tolist()):
        ex, ey = bx - ax, by - ay
        px, py = gx - ax, gy - ay
        t = np.clip((px * ex + py * ey) / max(ex * ex + ey * ey, 1e-9), 0, 1)
        best = np.minimum(best, (px - t * ex) ** 2 + (py - t * ey) ** 2)
        if ey:
            inside ^= ((ay > gy) != (by > gy)) & (px < ex * py / ey)
    d = np.sqrt(best) * np.where(inside, 1, -1)
    return sample(d, mx if fold else xx, yy)


def sample(g, x, y):
    x, y = x - X0, y - Y0
    i, j = np.clip(x.astype(int), 0, g.shape[1] - 2), np.clip(y.astype(int), 0, g.shape[0] - 2)
    u, v = x - i, y - j
    return ((g[j, i] * (1 - u) + g[j, i + 1] * u) * (1 - v) + (g[j + 1, i] * (1 - u) + g[j + 1, i + 1] * u) * v).astype(np.float32)


def blur(a, r):
    """Gaussian blur (three box passes), r in picture units."""
    n = max(1, int(round(r * S)))
    a = a.astype(np.float32)
    for axis in (0, 1) * 3:
        p = np.pad(a, [(n + 1, n) if q == axis else (0, 0) for q in (0, 1)], mode="edge")
        c = np.cumsum(p, axis, dtype=np.float64)
        size = a.shape[axis]
        a = ((c[2 * n + 1:] - c[:size]) if axis == 0 else (c[:, 2 * n + 1:] - c[:, :size])).astype(np.float32) / (2 * n + 1)
    return a


step = lambda a, b, v: (lambda t: t * t * (3 - 2 * t))(np.clip((v - a) / (b - a), 0, 1))
dome = lambda d, r: r * np.sqrt(np.clip(1 - (1 - np.clip(d / r, 0, 1)) ** 2, 0, 1))
cover = lambda d: np.clip(d * S + .5, 0, 1)
rgb = lambda *c: np.array(c, np.float32)


def normals(h):
    gy, gx = np.gradient(h * S)
    k = 1 / np.sqrt(gx * gx + gy * gy + 1)
    return -gx * k, -gy * k, k


def studio(n, soft, strip=.25, top=.34):
    """Light reflected towards the viewer: one big top softbox, a strip on each side."""
    rx, ry, rz = 2 * n[0] * n[2], 2 * n[1] * n[2], 2 * n[2] ** 2 - 1
    box = step(.34 - soft, .40 + soft, -ry) * (1 - .5 * step(.3, .95, np.abs(rx)))
    side = step(.50 - soft, .58 + soft, np.abs(rx)) * (1 - step(.74 - soft, .84 + soft, np.abs(rx))) * step(-.45, -.15, ry) * (1 - step(.25, .6, ry))
    rim = (1 - np.clip(rz, 0, 1)) ** 3
    return top * box + strip * side + .05 * rim


def lit(color, h, gloss, soft=.03, n=None, strip=.25, top=.34):
    """Shade a surface; a flat, unlit one keeps exactly its photo colour."""
    n = n or normals(h)
    lam = np.clip(-.22 * n[0] - .52 * n[1] + .825 * n[2], 0, 1) / .825
    shade = np.clip(.76 + .24 * lam, 0, 1.18)[..., None]
    c = np.asarray(color, np.float32) * shade
    g = np.clip(studio(n, soft, strip, top) * gloss, 0, 1)[..., None]
    return c + (rgb(236, 246, 255) - c) * g


canvas, alpha = np.zeros((H * S, W * S, 3), np.float32), np.zeros((H * S, W * S), np.float32)


ALL = np.s_[:, :]


def window(x0, y0, x1, y1):
    """Slices for a part of the picture, so small parts stay cheap to draw."""
    f = lambda v, o, top: int(np.clip((v - o) * S, 0, top * S))
    return np.s_[f(y0, Y0, H):f(y1, Y0, H), f(x0, X0, W):f(x1, X0, W)]


def put(color, a, at=ALL):
    c, b = canvas[at], alpha[at]
    out = a + b * (1 - a)
    canvas[at] = (color * a[..., None] + c * (b * (1 - a))[..., None]) / np.maximum(out, 1e-6)[..., None]
    alpha[at] = out


def shadow(d, size, strength, dy=2.0, tint=(0, 8, 20), at=ALL):
    """Soft contact shadow on whatever is already drawn."""
    m = blur(cover(d), size); s = int(dy * S)
    m = np.concatenate([np.repeat(m[:1], s, 0), m[:-s]]) if s else m
    canvas[at] += (rgb(*tint) - canvas[at]) * (m * strength)[..., None]


def ink(draw_fn, at):
    """Coverage of a 2D drawing (3x supersampled); coordinates are picture units."""
    k, (sy, sx) = 3, at
    w, h = sx.stop - sx.start, sy.stop - sy.start
    im = Image.new("L", (w * k, h * k))
    draw_fn(ImageDraw.Draw(im), lambda *p: [(((x - X0) * S - sx.start) * k, ((y - Y0) * S - sy.start) * k) for x, y in p], S * k)
    return np.asarray(im.resize((w, h), Image.BOX), np.float32) / 255


def ramp(y, stops):
    ys = [s[0] for s in stops]
    return np.stack([np.interp(y, ys, [s[1][c] for s in stops]) for c in range(3)], -1).astype(np.float32)


def rounded(x, y, w, h, r, tilt=0.0):
    c, s = np.cos(tilt), np.sin(tilt)
    dx, dy = mx - x, yy - y
    u, v = np.abs(dx * c + dy * s) - w / 2 + r, np.abs(-dx * s + dy * c) - h / 2 + r
    return r - np.hypot(np.maximum(u, 0), np.maximum(v, 0)) - np.minimum(np.maximum(u, v), 0)


# --- shapes -----------------------------------------------------------------
wing_l = [(530, 212), (515, 213.5), (500, 217), (485, 221), (475, 225.5), (468, 234), (460, 250), (450, 277), (442, 303), (436, 332),
          (431, 360), (428.5, 385), (428, 405), (429.5, 425), (433, 445), (438, 461), (445, 472), (454, 480), (460, 482), (465, 480)]
wing = sdf(smooth(ref([(546, 216), (540, 213)] + wing_l + [(469, 474), (474, 458), (482, 432), (492, 402), (502, 378), (512, 356),
                  (522, 337), (530, 324), (540, 312), (550, 301), (557, 293), (561, 284), (561.5, 275), (558, 257), (553, 235), (549.5, 221)])))
low = [(487, 485), (491, 482), (500, 460), (510, 431), (520, 406), (525, 398), (533, 390.5), (542, 386.5), (552, 385.5), (570, 386), (600, 386.5)]
body = sdf(np.concatenate([smooth(ref([(700, 211), (640, 211), (600, 211), (560, 214), (546, 216), (540, 213)] + wing_l + [(474, 482.5)] + low + [(640, 386.5), (700, 386.5), (760, 386.5), (760, 211)]))]))
inner = sdf(smooth(ref([(521, 402), (508, 427), (498, 451), (490, 472), (486.5, 486), (500, 490), (530, 440), (535, 400)])))
pad = sdf(smooth(ref([(555, 217), (561, 212.5), (600, 209.3), (640, 208), (680, 209.3), (719, 212.5), (725, 217), (724, 226), (718, 252),
                 (713.5, 277), (709, 288), (699, 294), (682, 295.5), (640, 295.8), (598, 295.5), (581, 294), (571, 288), (566.5, 277), (562, 252), (556, 226)])))
rs = np.hypot(mx - STICK[0], yy - STICK[1])

# --- shoulder keys ------------------------------------------------------------
# Material from reference/4.png: matte black with a fine grain, light on the far
# edge fading to black at the split. The same outline as there, seen almost edge-on:
# the trigger's round end behind, the bumper on the wing's top edge in front.
black = rgb(17, 17, 20)
trigger = [(362, 172), (361, 146), (356, 135), (346, 129), (332, 127), (317, 129), (303, 134.5), (291, 142), (281, 151), (274, 172)]
bumper = [(365, 172), (364, 149), (360, 140.5), (352, 137.3), (338, 136.8), (322, 138), (305, 141.5), (290, 147), (280, 153), (274, 162), (271, 176)]
grain = blur(np.random.default_rng(4).standard_normal(xx.shape), .5)
grain /= grain.std()
for outline, bright in ((trigger, 50), (bumper, 64)):
    d = sdf(smooth(outline))
    shadow(d, 1.2, .9, 0, (0, 0, 0))                              # the dark split line
    up = step(.1, .9, np.gradient(blur(d, 1) * S, axis=0))        # 1 where the edge faces up
    light = (.25 + .75 * up) * np.exp(-np.maximum(d - 1.6, 0) / 4.5) * step(-.5, 2.2, d)
    tone = 13 + bright * light
    put((tone * (1 + .06 * grain))[..., None] * rgb(1, 1, 1.03), cover(d))

# --- shell -------------------------------------------------------------------
form = blur(dome(body, 58) * .95, 4)
collar = 9 * (1 - step(48, 66, rs))
centre = form + blur(collar, 1.6)
blue = ramp(yy, [(222, (4, 5, 10)), (238, (0, 62, 98)), (254, (0, 168, 232)), (270, (0, 178, 242)), (340, (0, 176, 240)), (400, (0, 164, 226)), (550, (0, 160, 222))])
fade = ramp(yy - .05 * (mx - 300), [(232, (7, 7, 9)), (250, (3, 20, 30)), (270, (1, 50, 77)), (290, (0, 90, 133)), (310, (0, 130, 185)), (335, (0, 162, 222)),
                 (370, (0, 182, 242)), (450, (0, 186, 246)), (545, (0, 170, 230))])
skirt = (step(-3, -1.5, wing) * (1 - step(3, 6, body)))[..., None]       # no blue fringe around the black wings
put(lit(blue + (fade - blue) * skirt, centre, .30, .20, top=.34 * step(225, 250, yy)), cover(body))     # no sky light on the black strips
crease = blur(cover(-np.abs(inner) + .5) * (body > 0), .5)       # rear shell showing inside the grip
canvas *= (1 - .10 * cover(inner) - .5 * crease)[..., None]

shadow(np.where(mx < 420, wing, -9), 1.6, .55, .5, (0, 40, 80))
plate = blur(form * 1.06 + 2.2 * dome(wing, 4) / 4, .8)
outer = .75 * step(205, 300, yy) * (1 - step(468, 494, yy)) * step(11, 19, body) * step(5, 9, wing)
put(lit(fade, plate, 1.0, .035, strip=outer, top=0), cover(wing - .5 + step(200, 170, yy)))
sheen = sdf(smooth([(395, 135), (395, 172), (370, 172), (345, 172), (318, 172), (298, 175), (282, 184), (268, 200), (258, 218), (253, 226), (250, 224),
                    (252, 210), (258, 194), (266, 179), (276, 168.5), (288, 162), (304, 155), (325, 140)]))
put(rgb(102, 101, 107), blur(cover(np.minimum(sheen, wing - 2.5)), .5))    # the one clean reflection on the black
put(blue * .62, blur(cover(.55 - np.abs(wing - .2)), .3) * cover(body - 3) * step(300, 330, yy) * .75)

# stick collars and sockets
ring = cover(61 - rs)
turned = blur(9 * (1 - step(47, 63, rs)) - 5 * (1 - step(41, 47, rs)), 1.0)
put(lit(blue * 1.02, turned, .30, .2), ring * (1 - step(56, 61, rs)))
well = cover(43.5 - rs)
dish = -blur(np.sqrt(np.clip(47 ** 2 - rs ** 2, 0, None)) * .9, 1)
put(lit(ramp(rs, [(0, (0, 62, 104)), (30, (0, 78, 128)), (43, (0, 104, 166))]), dish, .10, .3), well)
canvas *= (1 - .45 * well * step(18, -30, yy - STICK[1] + 8))[..., None]

# --- touchpad ----------------------------------------------------------------
glow = rgb(52, 48, 255)
side = 1 - step(236, 262, yy)              # blue light on the sides only
put(glow, np.clip(blur(cover(pad + 3.0), 1.4) * .4, 0, 1) * side * cover(body + 1))
shadow(pad, 2.2, .85, 1.0)
put(glow * .62 + 12, cover(pad + 1.9) * side * cover(body + 1))
top = -.215 * (1 - step(158.5, 161.5, yy + .00042 * (xx - CX) ** 2))
edge = normals(blur(dome(pad, 5) * .8, .5))
n = [edge[0], edge[1] + top, edge[2]]; k = np.sqrt(sum(v * v for v in n)); n = [v / k for v in n]
put(lit(rgb(6, 6, 8), None, .62, .05, n, top=.55), cover(pad))
put(rgb(178, 190, 205), np.exp(-((xx - CX) / 13) ** 2 - ((yy - 267.5) / 1.5) ** 2) * .85)

# --- small parts -------------------------------------------------------------
for m in (1, -1):                                                 # Create, Options and their marks
    X = lambda x: CX + m * (x - CX)
    at = window(X(363) - 14, 148, X(363) + 14, 166)
    put(rgb(70, 185, 240), ink(lambda d, P, k: [d.line(P(*q), fill=235, width=int(1.1 * k)) for q in (
        [((X(357.5), 155), (X(359.5), 160)), ((X(363), 153.5), (X(363), 159)), ((X(368.5), 155), (X(366.5), 160))] if m == 1 else
        [((X(358.5), y), (X(367.5), y)) for y in (153.5, 156.8, 160.1)])], at), at)
d = rounded(364, 180, 15.5, 29, 7.7, -.13)
put(rgb(0, 0, 0), cover(d + 1.2) * .9)
put(lit(black, blur(dome(d, 5), .5), .9, .06), cover(d))

MID = window(CX - 40, 274, CX + 40, 410)
put(rgb(0, 66, 112), ink(lambda d, P, k: [d.ellipse(P((CX - 18 + i * 9 - 2.3, 280.7 + j * 8.6), (CX - 18 + i * 9 + 2.3, 285.3 + j * 8.6)), fill=255) for i in range(5) for j in range(2)], MID), MID)
q = lambda pts: [(CX + 13.5 * x, 325 + 13.5 * y) for x, y in pts]
arc = lambda cx, cy, rx, ry, a, b: [(cx + rx * np.cos(t), cy + ry * np.sin(t)) for t in np.radians(np.linspace(a, b, 16))]
logo = [q([(-.25, -.92), (.12, -.82)] + arc(.18, -.36, .42, .44, -80, 85) + [(.20, .10), (.20, -.42), (.12, -.55), (.04, -.45), (.04, .92), (-.25, .82)]),
        q([(-.32, .22), (-.32, .42), (-.72, .57), (-.62, .66), (-.32, .57), (-.32, .76)] + arc(-.55, .56, .52, .24, 70, 250)),
        q([(.12, .26)] + arc(.52, .42, .48, .24, -110, 60) + [(.12, .84), (.12, .64), (.72, .43), (.60, .35), (.12, .50)])]
mark = ink(lambda d, P, k: [d.polygon(P(*p), fill=255) for p in logo], MID)
put(blue[MID] * 1.25 + 25, np.roll(mark, S, 0) * .55, MID)
put(blue[MID] * .55, mark, MID)
d = 4.6 - np.hypot(np.maximum(np.abs(xx[MID] - CX) - 9.5, 0), yy[MID] - 366.5)
put(rgb(0, 60, 100), cover(d + 1.3) * .8, MID)
put(lit(rgb(82, 88, 96), blur(dome(d, 4), .4), .7, .12), cover(d), MID)
put(rgb(0, 40, 70), ink(lambda d, P, k: (d.ellipse(P((CX - 1.3, 384), (CX + 1.3, 386.6)), fill=230), d.rounded_rectangle(P((CX - 24, 401.5), (CX + 24, 405.5)), 2 * k, fill=210)), MID) * cover(body[MID]), MID)


def key(d, r, at, dish=0.0):
    shadow(d, 2.6, .85, 2.0, (0, 4, 10), at)
    put(rgb(0, 0, 0), cover(d + 1.1) * .85, at)
    put(lit(black, blur(dome(d, r) * .7 + dish, .55), .62, .06), cover(d), at)


PADW = window(DPAD[0] - 66, DPAD[1] - 66, DPAD[0] + 66, DPAD[1] + 66)
for ux, uy in ((0, -1), (0, 1), (-1, 0), (1, 0)):                  # d-pad
    P = lambda f, s: (DPAD[0] + ux * f - uy * s, DPAD[1] + uy * f + ux * s)
    arm = [P(*p) for p in ((8, 0), (13, 7), (21, 15.5), (30, 17.5), (44, 17.5), (50, 14), (52, 7), (52, -7), (50, -14), (44, -17.5), (30, -17.5), (21, -15.5), (13, -7))]
    key(sdf(np.array(arm), False)[PADW], 5, PADW)
    put(rgb(48, 176, 240), ink(lambda d, Q, k: d.polygon(Q(P(43, 0), P(36, 5), P(36, -5)), fill=255), PADW), PADW)

for dx, dy in ((0, 45), (45, 0), (-45, 0), (0, -45)):              # face buttons
    at = window(FACE[0] + dx - 34, FACE[1] + dy - 34, FACE[0] + dx + 34, FACE[1] + dy + 34)
    r = np.hypot(xx - FACE[0] - dx, yy - FACE[1] - dy)[at]
    key(21.5 - r, 4.5, at, .004 * np.clip(21.5 ** 2 - r * r, 0, None))


def symbols(d, P, k):
    x, y = FACE; w = int(2.1 * k); r = 8.6
    d.line(P((x - r, y + 45 - r), (x + r, y + 45 + r)), fill=255, width=w); d.line(P((x - r, y + 45 + r), (x + r, y + 45 - r)), fill=255, width=w)
    d.ellipse(P((x + 45 - 11, y - 11), (x + 45 + 11, y + 11)), outline=255, width=w)
    d.rectangle(P((x - 45 - 8.8, y - 8.8), (x - 45 + 8.8, y + 8.8)), outline=255, width=w)
    t = [(x, y - 45 - 12), (x + 11.5, y - 45 + 7.5), (x - 11.5, y - 45 + 7.5)]
    d.line(P(*t, *t[:2]), fill=255, width=w, joint="curve")


at = window(FACE[0] - 66, FACE[1] - 66, FACE[0] + 66, FACE[1] + 66)
put(rgb(84, 196, 246), ink(symbols, at), at)

out = np.dstack([np.clip(canvas, 0, 255), alpha * 255]).round().astype(np.uint8)
Image.fromarray(out, "RGBA").save("pad.png", optimize=True)

# --- thumbstick cap ----------------------------------------------------------
N = 240
v, u = (np.mgrid[0:N, 0:N].astype(np.float32) + .5 - N / 2) / (N / 2 / 38.5)
r, a = np.hypot(u, v), np.arctan2(v, u)
s1 = N / 77
h = 6 * np.sqrt(np.clip(1 - (np.maximum(r - 31, 0) / 7.2) ** 2, 0, 1)) - 3.2 * (1 - step(23.5, 27.5, r))
grip = step(26.5, 28.5, r) * (1 - step(36, 37.5, r))
h = h + grip * .42 * np.sin(a * 36 + r * 1.2) * np.sin(a * 36 - r * 1.2)
gy, gx = np.gradient(h * s1); k = 1 / np.sqrt(gx * gx + gy * gy + 1)
c = lit(ramp(r, [(0, (0, 176, 240)), (22, (0, 172, 236)), (27, (0, 158, 220)), (31, (24, 190, 250)), (38, (0, 140, 200))]), None, .26, .22, (-gx * k, -gy * k, k))
Image.fromarray(np.dstack([np.clip(c, 0, 255), np.clip((38 - r) * s1 + .5, 0, 1) * 255]).round().astype(np.uint8), "RGBA").save("knob.png", optimize=True)

if len(sys.argv) > 1:
    view = Image.new("RGBA", (W * S, H * S), (10, 30, 56, 255)); view.alpha_composite(Image.open("pad.png"))
    knob = Image.open("knob.png").resize((76 * S, 76 * S), Image.LANCZOS)
    for x in (STICK[0], 2 * CX - STICK[0]):
        at = ((x - 38 - X0) * S, (STICK[1] - 38 - Y0) * S)
        sh = Image.new("RGBA", view.size); ImageDraw.Draw(sh).ellipse((at[0], at[1] + 6 * S, at[0] + 76 * S, at[1] + 82 * S), fill=(0, 20, 45, 150))
        view.alpha_composite(sh.filter(ImageFilter.GaussianBlur(3.5 * S))); view.alpha_composite(knob, at)
    view.convert("RGB").save(sys.argv[1])
