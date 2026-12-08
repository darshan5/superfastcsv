#!/usr/bin/env python3
"""Draws the app icon with no image libraries.

A white table on a rounded card: a green header row, grey grid lines and
one selected cell outlined in green. Shapes are signed-distance functions,
so edges are anti-aliased without supersampling, and each size is drawn
directly rather than downscaled.

Usage:
  make-icon.py OUT.png        1024x1024 PNG (macOS icon grid, 100 px margin)
  make-icon.py --ico OUT.ico  Windows icon, 16 to 256 px, filling more of
                              each square as Windows icons do; also writes
                              its 256 px image as OUT-256.png (the window
                              and taskbar icon)
"""

import math
import struct
import sys
import zlib

SIZE = 1024
# Card: centre x, centre y, half width, half height, corner radius.
CARD = (512, 512, 412, 412, 185)
HEADER_BOTTOM = 330
COLS = 3
ROWS = 4
LINE_HALF = 7

GREEN_TOP = (0x34, 0xB4, 0x5E)
GREEN_BOTTOM = (0x1E, 0x84, 0x42)
BODY_TOP = (0xFF, 0xFF, 0xFF)
BODY_BOTTOM = (0xEC, 0xF1, 0xEE)
GRID = (0xC4, 0xCF, 0xC8)
SELECT = (0x1E, 0x84, 0x42)


def rounded_rect(px, py, cx, cy, hw, hh, r):
    """Signed distance to a rounded rectangle (negative inside)."""
    qx = abs(px - cx) - hw + r
    qy = abs(py - cy) - hh + r
    outside = math.hypot(max(qx, 0.0), max(qy, 0.0))
    return outside + min(max(qx, qy), 0.0) - r


def mix(a, b, t):
    t = max(0.0, min(1.0, t))
    return tuple(a[i] * (1 - t) + b[i] * t for i in range(3))


def pixel(px, py, scale=1.0):
    """Colour at design point (px, py); one design unit is `scale` pixels."""

    def cov(d):
        return max(0.0, min(1.0, 0.5 - d * scale))

    cx, cy, hw, hh, r = CARD
    a_card = cov(rounded_rect(px, py, cx, cy, hw, hh, r))
    if a_card == 0.0:
        return (0, 0, 0, 0)
    left, top, right, bottom = cx - hw, cy - hh, cx + hw, cy + hh
    # Lines stay at least about a pixel wide at small sizes.
    half = max(LINE_HALF, 0.6 / scale)

    if py < HEADER_BOTTOM:
        col = mix(GREEN_TOP, GREEN_BOTTOM, (py - top) / (HEADER_BOTTOM - top))
        line_col, line_a = (0xFF, 0xFF, 0xFF), 0.35
    else:
        col = mix(BODY_TOP, BODY_BOTTOM, (py - HEADER_BOTTOM) / (bottom - HEADER_BOTTOM))
        line_col, line_a = GRID, 1.0

    # Column lines.
    for k in range(1, COLS):
        x = left + (right - left) * k / COLS
        a = cov(abs(px - x) - half) * line_a
        col = mix(col, line_col, a)
    # Row lines below the header.
    row_h = (bottom - HEADER_BOTTOM) / ROWS
    if py >= HEADER_BOTTOM:
        for k in range(1, ROWS):
            y = HEADER_BOTTOM + row_h * k
            col = mix(col, GRID, cov(abs(py - y) - half))

    # The selected cell: second column, second row, outlined in green.
    sx0 = left + (right - left) / COLS
    sx1 = left + (right - left) * 2 / COLS
    sy0 = HEADER_BOTTOM + row_h
    sy1 = HEADER_BOTTOM + row_h * 2
    d_cell = rounded_rect(px, py, (sx0 + sx1) / 2, (sy0 + sy1) / 2, (sx1 - sx0) / 2, (sy1 - sy0) / 2, 6)
    stroke = max(16, 1.2 / scale)
    col = mix(col, SELECT, cov(abs(d_cell) - stroke / 2))

    return (round(col[0]), round(col[1]), round(col[2]), round(255 * a_card))


def render(n, zoom=1.0):
    """Rows of an n x n image; `zoom` enlarges the card about the centre."""
    scale = n * zoom / SIZE
    rows = []
    for y in range(n):
        row = []
        for x in range(n):
            px = SIZE / 2 + ((x + 0.5) - n / 2) / scale
            py = SIZE / 2 + ((y + 0.5) - n / 2) / scale
            row.append(pixel(px, py, scale))
        rows.append(row)
    return rows


def png_bytes(w, h, rows):
    def chunk(kind, data):
        c = struct.pack(">I", len(data)) + kind + data
        return c + struct.pack(">I", zlib.crc32(kind + data) & 0xFFFFFFFF)

    raw = b"".join(b"\x00" + bytes(v for p in row for v in p) for row in rows)
    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 6, 0, 0, 0))
        + chunk(b"IDAT", zlib.compress(raw, 9))
        + chunk(b"IEND", b"")
    )


ICO_SIZES = [16, 20, 24, 32, 40, 48, 64, 128, 256]
# The card is 824 units of 1024; Windows icons leave less margin.
ICO_ZOOM = 1.15


def write_ico(path):
    """An .ico of PNG images (supported since Windows Vista)."""
    images = [png_bytes(n, n, render(n, ICO_ZOOM)) for n in ICO_SIZES]
    header = struct.pack("<HHH", 0, 1, len(images))
    offset = 6 + 16 * len(images)
    entries = b""
    for n, data in zip(ICO_SIZES, images):
        # Width/height 0 means 256.
        entries += struct.pack("<BBBBHHII", n % 256, n % 256, 0, 0, 1, 32, len(data), offset)
        offset += len(data)
    with open(path, "wb") as f:
        f.write(header + entries + b"".join(images))
    with open(path.rsplit(".", 1)[0] + "-256.png", "wb") as f:
        f.write(images[ICO_SIZES.index(256)])


if __name__ == "__main__":
    if sys.argv[1] == "--ico":
        write_ico(sys.argv[2])
    else:
        with open(sys.argv[1], "wb") as f:
            f.write(png_bytes(SIZE, SIZE, render(SIZE)))
