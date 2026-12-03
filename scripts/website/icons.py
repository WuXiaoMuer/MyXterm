#!/usr/bin/env python3
"""Read the app icon at any size, for scripts that must run without third-party packages (the MSIX job on Windows).

The icon itself is drawn in packaging/icon/src and rendered by packaging/icon/build.sh, which also writes the
website's favicon.ico, favicon.svg and apple-touch-icon.png and packaging/windows/myxterm.ico; this module only
reads the committed tiles in packaging/icon/png (tile-<n>.png: the rounded tile on a transparent square) and
scales them down. Standard library only. Design: docs/design/APP_ICON.md.
"""
import pathlib
import struct
import zlib

TILES = pathlib.Path(__file__).resolve().parents[2] / "packaging" / "icon" / "png"
_decoded = {}


def tile_sizes():
    return sorted(int(p.stem.split("-")[1]) for p in TILES.glob("tile-*.png"))


def read_png(data):
    """8-bit RGBA, non-interlaced PNG bytes -> (width, height, list of row bytes)."""
    if data[:8] != b"\x89PNG\r\n\x1a\n":
        raise ValueError("not a PNG")
    pos, idat, w, h = 8, b"", 0, 0
    while pos < len(data):
        length, kind = struct.unpack(">I4s", data[pos:pos + 8])
        body = data[pos + 8:pos + 8 + length]
        pos += 12 + length
        if kind == b"IHDR":
            w, h, depth, colour, _, _, interlace = struct.unpack(">IIBBBBB", body)
            if (depth, colour, interlace) != (8, 6, 0):
                raise ValueError("expected an 8-bit RGBA, non-interlaced PNG")
        elif kind == b"IDAT":
            idat += body
    raw, stride, rows, prev = zlib.decompress(idat), w * 4, [], bytearray(w * 4)
    for y in range(h):
        start = y * (stride + 1)
        kind, line = raw[start], bytearray(raw[start + 1:start + 1 + stride])
        if kind == 1:
            for i in range(4, stride):
                line[i] = (line[i] + line[i - 4]) & 255
        elif kind == 2:
            for i in range(stride):
                line[i] = (line[i] + prev[i]) & 255
        elif kind == 3:
            for i in range(stride):
                line[i] = (line[i] + ((line[i - 4] if i >= 4 else 0) + prev[i]) // 2) & 255
        elif kind == 4:
            for i in range(stride):
                a, b, c = (line[i - 4] if i >= 4 else 0), prev[i], (prev[i - 4] if i >= 4 else 0)
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                line[i] = (line[i] + (a if pa <= pb and pa <= pc else b if pb <= pc else c)) & 255
        elif kind != 0:
            raise ValueError("bad PNG filter")
        rows.append(bytes(line))
        prev = line
    return w, h, rows


def png(w, h, raw):
    """Filter-0 scanlines (each row prefixed with a zero byte) -> PNG bytes."""
    def chunk(kind, data):
        c = struct.pack(">I", len(data)) + kind + data
        return c + struct.pack(">I", zlib.crc32(kind + data) & 0xFFFFFFFF)
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 6, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(raw, 9)) + chunk(b"IEND", b""))


def ico(images):
    """[(size, png bytes)] -> .ico with PNG entries."""
    header = struct.pack("<HHH", 0, 1, len(images))
    offset = 6 + 16 * len(images)
    entries, data = b"", b""
    for size, blob in images:
        entries += struct.pack("<BBBBHHII", size % 256, size % 256, 0, 0, 1, 32, len(blob), offset + len(data))
        data += blob
    return header + entries + data


def tile_rows(n):
    """The icon tile as n rows of n RGBA pixels: the committed tile of that size, else the next larger one scaled down
    by area averaging (alpha-weighted, so the transparent corners do not darken the edge)."""
    sizes = tile_sizes()
    src = next((s for s in sizes if s >= n), sizes[-1])
    if src not in _decoded:
        _decoded[src] = read_png((TILES / f"tile-{src}.png").read_bytes())[2]
    rows = _decoded[src]
    if src == n:
        return rows

    def spans(i):
        """Source pixels under destination pixel i, with the share of each that it covers."""
        lo, hi = i * src / n, (i + 1) * src / n
        return [(j, min(hi, j + 1) - max(lo, j)) for j in range(int(lo), min(src, int(hi) + 1)) if min(hi, j + 1) > max(lo, j)]

    cols = [[(j * 4, w) for j, w in spans(x)] for x in range(n)]
    area = (src / n) ** 2
    out = []
    for y in range(n):
        line = bytearray()
        ys = [(rows[j], w) for j, w in spans(y)]
        for x in range(n):
            r = g = b = a = 0.0
            for row, wy in ys:
                for i, wx in cols[x]:
                    alpha = row[i + 3] * wy * wx
                    r += row[i] * alpha
                    g += row[i + 1] * alpha
                    b += row[i + 2] * alpha
                    a += alpha
            line += bytes((round(r / a), round(g / a), round(b / a), min(255, round(a / area)))) if a > 0 else bytes(4)
        out.append(bytes(line))
    return out


def render(n):
    """The icon tile as an n x n PNG."""
    return png(n, n, b"".join(b"\x00" + row for row in tile_rows(n)))


if __name__ == "__main__":
    raise SystemExit("The icon files are written by packaging/icon/build.sh (see docs/design/APP_ICON.md).")
