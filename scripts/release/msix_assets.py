#!/usr/bin/env python3
"""Write the Microsoft Store package's logo images (ADR-0012, docs/release/MICROSOFT_STORE.md).

The same interim "M" monogram as the exe icon and the website (scripts/website/icons.py draws it, standard library only),
at every scale Windows and the Store ask for: scale-100/125/150/200/400 of each logo, and the target sizes 16/24/32/48/256
(plated and unplated) of the app-list icon. The tiles place the monogram on a transparent canvas; the monogram's own
graphite rounded square is its background. resources.pri (made by makepri in scripts/release/msix.ps1) lets Windows pick
the right file.
TODO(logo): the final logo is the owner's decision (candidates in docs/design/logo/); it is drawn by icons.py.
Deterministic: the same script always writes the same bytes. Run by the MSIX job; nothing it writes is committed.
Usage: python3 scripts/release/msix_assets.py <Assets folder>
"""
import pathlib
import sys

ROOT = pathlib.Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts" / "website"))
import icons  # noqa: E402  (the website's icon renderer)

SCALES = (100, 125, 150, 200, 400)

# name in the manifest -> (width, height at scale-100, monogram size as a share of the shorter side)
LOGOS = {
    "StoreLogo": (50, 50, 1.0),
    "Square44x44Logo": (44, 44, 1.0),
    "Square150x150Logo": (150, 150, 0.6),
    "Wide310x150Logo": (310, 150, 0.6),
    "SmallTile": (71, 71, 0.6),
    "LargeTile": (310, 310, 0.5),
}
TARGET_SIZES = (16, 24, 32, 48, 256)


def canvas(w, h, share):
    """A w x h RGBA PNG with the monogram centred, its side `share` of the shorter side."""
    n = max(1, round(min(w, h) * share))
    x0, y0 = (w - n) // 2, (h - n) // 2
    ss = 4 if n < 128 else 2  # supersampling; big images are smooth enough at 2x2
    blank = bytes(4 * w)
    rows = []
    for py in range(h):
        if not (y0 <= py < y0 + n):
            rows.append(b"\x00" + blank)
            continue
        row = bytearray(b"\x00")
        row += bytes(4 * x0)
        for px in range(n):
            bg = fg = 0
            for sy in range(ss):
                for sx in range(ss):
                    x = (px + (sx + 0.5) / ss) * 64 / n
                    y = (py - y0 + (sy + 0.5) / ss) * 64 / n
                    if icons.in_rounded_square(x, y):
                        if icons.in_m(x, y):
                            fg += 1
                        else:
                            bg += 1
            cover = bg + fg
            if cover == 0:
                row += bytes(4)
                continue
            r = (icons.BG[0] * bg + icons.FG[0] * fg) // cover
            g = (icons.BG[1] * bg + icons.FG[1] * fg) // cover
            b = (icons.BG[2] * bg + icons.FG[2] * fg) // cover
            row += bytes((r, g, b, 255 * cover // (ss * ss)))
        row += bytes(4 * (w - x0 - n))
        rows.append(bytes(row))
    return icons.png(w, h, b"".join(rows))


def files():
    """(file name, width, height, share) for every image the manifest's logos resolve to."""
    out = []
    for name, (w, h, share) in LOGOS.items():
        for s in SCALES:
            out.append((f"{name}.scale-{s}.png", round(w * s / 100), round(h * s / 100), share))
    for t in TARGET_SIZES:
        out.append((f"Square44x44Logo.targetsize-{t}.png", t, t, 1.0))
        out.append((f"Square44x44Logo.targetsize-{t}_altform-unplated.png", t, t, 1.0))
    return out


def main():
    if len(sys.argv) != 2:
        sys.exit(__doc__.strip().splitlines()[-1])
    out = pathlib.Path(sys.argv[1])
    out.mkdir(parents=True, exist_ok=True)
    cache = {}
    for fname, w, h, share in files():
        key = (w, h, share)
        if key not in cache:
            cache[key] = canvas(w, h, share)
        (out / fname).write_bytes(cache[key])
    print(f"msix assets: wrote {len(files())} images to {out}")


if __name__ == "__main__":
    main()
