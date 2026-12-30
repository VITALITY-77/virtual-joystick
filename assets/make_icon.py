"""Makes the logo, icon.png and icon.ico: the V of the 3D controller, silver with a blue heart,
on nothing.

    python make_icon.py        (needs what render_model.py needs)
"""
import numpy as np
from PIL import Image

import render_model

N = 1024
PARTS = ("emblem__wings", "emblem__heart", "emblem__edge")


def logo():
    studio = render_model.Studio()
    blue = {"type": "roughconductor", "material": "Ag", "distribution": "ggx", "alpha": 0.12, "specular_reflectance": {"type": "rgb", "value": [0.02, 0.42, 1.0]}}
    studio.materials.append((blue, None))
    studio.parts["emblem__heart"] = (*studio.parts["emblem__heart"][:4], len(studio.materials) - 1)
    # Seen a little from the left, and straight onto its face, which looks down by 14 degrees.
    yaw, pitch = -8.0, -14.0
    a, b = np.radians([yaw, pitch])
    at = np.concatenate([studio.parts[n][0] for n in PARTS])
    across = at @ [np.cos(a), 0, -np.sin(a)]
    down = -(at @ [-np.sin(a) * np.sin(b), np.cos(b), -np.cos(a) * np.sin(b)])
    middle = [(v.min() + v.max()) / 2 * render_model.UNIT for v in (across, down)]
    size = max(np.ptp(across), np.ptp(down)) * render_model.UNIT * 1.08
    light = studio.picture(N, N, 64, PARTS, yaw=yaw, pitch=pitch, view=np.array([size, size]), aim=middle)
    im = render_model.develop(light, 0.62)
    im = im.crop(im.getbbox())
    side = round(max(im.size) * 1.03)
    page = Image.new("RGBA", (side, side))
    page.alpha_composite(im, ((side - im.width) // 2, (side - im.height) // 2))
    return page


if __name__ == "__main__":
    art = logo()
    art.resize((512, 512), Image.LANCZOS).save("icon.png", optimize=True)
    art.resize((256, 256), Image.LANCZOS).save("icon.ico", sizes=[(s, s) for s in (16, 20, 24, 32, 40, 48, 64, 128, 256)])
