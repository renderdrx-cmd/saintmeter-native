#!/usr/bin/env python3
"""draws assets/gear.png: white gear on transparent, 256 px, no dependencies."""
import math
import struct
import zlib

SIZE = 256
SS = 4  # supersampling


def inside(x, y):
    dx, dy = x - SIZE / 2.0, y - SIZE / 2.0
    r = math.hypot(dx, dy)
    if r > 124:
        return False
    if r < 40:
        return False
    # 8 teeth: a rounded square wave on the angle
    a = math.atan2(dy, dx)
    if (math.cos(8 * a) > 0.35) and r > 78:
        return True
    return r <= 78


rows = []
for py in range(SIZE):
    row = bytearray()
    row.append(0)  # filter: none
    for px in range(SIZE):
        hits = 0
        for sy in range(SS):
            for sx in range(SS):
                x = px + (sx + 0.5) / SS
                y = py + (sy + 0.5) / SS
                if inside(x, y):
                    hits += 1
        a = int(round(255 * hits / (SS * SS)))
        row += bytes((255, 255, 255, a))
    rows.append(bytes(row))

raw = b"".join(rows)


def chunk(tag, data):
    c = struct.pack(">I", len(data)) + tag + data
    return c + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)


png = b"\x89PNG\r\n\x1a\n"
png += chunk(b"IHDR", struct.pack(">IIBBBBB", SIZE, SIZE, 8, 6, 0, 0, 0))
png += chunk(b"IDAT", zlib.compress(raw, 9))
png += chunk(b"IEND", b"")

with open("assets/gear.png", "wb") as f:
    f.write(png)
print("assets/gear.png", len(png), "bytes")
