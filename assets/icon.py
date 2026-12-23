"""Draws core.ico: the open hexagon of the interface (ui/src/Rig.tsx) on a solid one.
Only needed after changing the logo. Needs Python with Pillow."""
import io
import struct
from pathlib import Path

from PIL import Image, ImageDraw

HEX = [(19.4, 7.7), (12, 3.4), (4.6, 7.7), (4.6, 16.3), (12, 20.6), (19.4, 16.3)]


def line(d, points, width, k, closed=False):
    pts = [(x * k, y * k) for x, y in points] + ([(points[0][0] * k, points[0][1] * k)] if closed else [])
    d.line(pts, fill=255, width=round(width * k), joint="curve")
    for x, y in pts:
        r = width * k / 2
        d.ellipse((x - r, y - r, x + r, y + r), fill=255)


def draw(size):
    k = size * 8 / 24
    full = (size * 8, size * 8)
    around = lambda s: [((x - 12) * s + 12, (y - 12) * s + 12) for x, y in HEX]
    body = Image.new("L", full)
    d = ImageDraw.Draw(body)
    d.polygon([(x * k, y * k) for x, y in around(1.1)], fill=255)
    line(d, around(1.1), 4, k, closed=True)
    # Small sizes need a bolder mark
    small = size < 32
    mark = Image.new("L", full)
    d = ImageDraw.Draw(mark)
    line(d, around(0.68 if small else 0.62), 2.7 if small else 2.05, k)
    r = (2.3 if small else 2.05) * k
    d.ellipse((12 * k - r, 12 * k - r, 12 * k + r, 12 * k + r), fill=255)
    top, bottom = (61, 151, 255), (12, 98, 207)
    shade = Image.linear_gradient("L").resize(full)
    color = Image.composite(Image.new("RGB", full, bottom), Image.new("RGB", full, top), shade)
    color.paste((255, 255, 255), mask=mark)
    color.putalpha(body)
    return color.resize((size, size), Image.Resampling.LANCZOS)


def entry(im):
    if im.width >= 64:
        b = io.BytesIO()
        im.save(b, "PNG", optimize=True)
        return b.getvalue()
    w, h = im.size
    pixels = im.transpose(Image.Transpose.FLIP_TOP_BOTTOM).tobytes("raw", "BGRA")
    mask = bytes((w + 31) // 32 * 4 * h)
    return struct.pack("<IiiHHIIiiII", 40, w, h * 2, 1, 32, 0, len(pixels), 0, 0, 0, 0) + pixels + mask


if __name__ == "__main__":
    images = [draw(s) for s in (16, 20, 24, 32, 40, 48, 64, 128, 256)]
    data = [entry(i) for i in images]
    at = 6 + 16 * len(data)
    out = struct.pack("<HHH", 0, 1, len(data))
    for im, d in zip(images, data):
        out += struct.pack("<BBBBHHII", im.width % 256, im.height % 256, 0, 0, 1, 32, len(d), at)
        at += len(d)
    Path(__file__).with_name("core.ico").write_bytes(out + b"".join(data))
