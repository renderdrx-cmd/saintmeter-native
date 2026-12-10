#!/usr/bin/env python3
"""makes assets/icon-1024.png from assets/gear.png: the real gear, centred on
#3a3a3a, 1024 px. no dependencies, so anyone can rebuild the icon."""
import struct
import zlib

GEAR = "assets/gear.png"
OUT = "assets/icon-1024.png"

SIZE = 1024
GEAR_PX = 760  # how wide the gear itself is on the tile
BG = (0x3A, 0x3A, 0x3A)


def read_gear(path):
    """the gear as (w, h, rgba rows). only what a 8 bit rgba png needs."""
    data = open(path, "rb").read()
    if data[:8] != b"\x89PNG\r\n\x1a\n":
        raise SystemExit(f"{path} is not a png")
    i = 8
    width = height = 0
    parts = []
    while i < len(data):
        (n,) = struct.unpack(">I", data[i : i + 4])
        tag = data[i + 4 : i + 8]
        body = data[i + 8 : i + 8 + n]
        if tag == b"IHDR":
            width, height, depth, color, _, _, inter = struct.unpack(">IIBBBBB", body)
            if depth != 8 or color != 6 or inter:
                raise SystemExit("the gear must be 8 bit rgba, not interlaced")
        elif tag == b"IDAT":
            parts.append(body)
        elif tag == b"IEND":
            break
        i += 12 + n
    raw = zlib.decompress(b"".join(parts))
    stride = width * 4
    rows = []
    prev = bytearray(stride)
    pos = 0
    for _ in range(height):
        kind = raw[pos]
        line = bytearray(raw[pos + 1 : pos + 1 + stride])
        pos += 1 + stride
        for x in range(stride):
            a = line[x - 4] if x >= 4 else 0
            b = prev[x]
            c = prev[x - 4] if x >= 4 else 0
            if kind == 1:
                line[x] = (line[x] + a) & 0xFF
            elif kind == 2:
                line[x] = (line[x] + b) & 0xFF
            elif kind == 3:
                line[x] = (line[x] + (a + b) // 2) & 0xFF
            elif kind == 4:
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                pred = a if pa <= pb and pa <= pc else (b if pb <= pc else c)
                line[x] = (line[x] + pred) & 0xFF
        rows.append(bytes(line))
        prev = line
    return width, height, rows


def alpha_at(width, height, rows, gx, gy):
    """the gear's alpha at a source point, bilinear."""
    gx = min(max(gx, 0.0), width - 1.0)
    gy = min(max(gy, 0.0), height - 1.0)
    x0, y0 = int(gx), int(gy)
    x1, y1 = min(x0 + 1, width - 1), min(y0 + 1, height - 1)
    fx, fy = gx - x0, gy - y0

    def a(x, y):
        return rows[y][x * 4 + 3]

    top = a(x0, y0) * (1 - fx) + a(x1, y0) * fx
    bottom = a(x0, y1) * (1 - fx) + a(x1, y1) * fx
    return top * (1 - fy) + bottom * fy


width, height, rows = read_gear(GEAR)

# the gear sits in the middle, GEAR_PX wide, whatever margin the png has.
xs = [x for y in range(height) for x in range(width) if rows[y][x * 4 + 3] > 8]
ys = [y for y in range(height) for x in range(width) if rows[y][x * 4 + 3] > 8]
left, right, top, bottom = min(xs), max(xs) + 1, min(ys), max(ys) + 1
scale = max(right - left, bottom - top) / float(GEAR_PX)
cx = (left + right) / 2.0
cy = (top + bottom) / 2.0

raw = bytearray()
for y in range(SIZE):
    raw.append(0)  # filter: none
    sy = cy + (y + 0.5 - SIZE / 2.0) * scale - 0.5
    for x in range(SIZE):
        sx = cx + (x + 0.5 - SIZE / 2.0) * scale - 0.5
        a = 0.0
        if left - 1 <= sx <= right and top - 1 <= sy <= bottom:
            a = alpha_at(width, height, rows, sx, sy)
        a = max(0.0, min(255.0, a))
        t = a / 255.0
        # the gear is white, so the background fades to it.
        raw += bytes(
            tuple(int(round(BG[i] * (1 - t) + 255 * t)) for i in range(3)) + (255,)
        )


def chunk(tag, data):
    c = struct.pack(">I", len(data)) + tag + data
    return c + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)


png = b"\x89PNG\r\n\x1a\n"
png += chunk(b"IHDR", struct.pack(">IIBBBBB", SIZE, SIZE, 8, 6, 0, 0, 0))
png += chunk(b"IDAT", zlib.compress(bytes(raw), 9))
png += chunk(b"IEND", b"")

with open(OUT, "wb") as f:
    f.write(png)
print(OUT, len(png), "bytes", f"gear {right - left}x{bottom - top} -> {GEAR_PX}")
