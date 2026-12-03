#!/usr/bin/env python3
"""Write the Microsoft Store package's logo images (ADR-0012, docs/release/MICROSOFT_STORE.md).

The app icon (drawn in packaging/icon, read through scripts/website/icons.py, standard library only) at every scale
Windows and the Store ask for: scale-100/125/150/200/400 of each logo, and the target sizes 16/24/32/48/256 (plated
and unplated) of the app-list icon. The tiles place the icon on a transparent canvas; the icon's own blue rounded
square is its background. resources.pri (made by makepri in scripts/release/msix.ps1) lets Windows pick the right file.
Deterministic: the same script always writes the same bytes. Run by the MSIX job; nothing it writes is committed.
Usage: python3 scripts/release/msix_assets.py <Assets folder>
"""
import pathlib
import sys

ROOT = pathlib.Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts" / "website"))
import icons  # noqa: E402  (reads the committed icon tiles)

SCALES = (100, 125, 150, 200, 400)

# name in the manifest -> (width, height at scale-100, icon size as a share of the shorter side)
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
    """A w x h RGBA PNG with the icon centred, its side `share` of the shorter side."""
    n = max(1, round(min(w, h) * share))
    x0, y0 = (w - n) // 2, (h - n) // 2
    left, right, blank = bytes(4 * x0), bytes(4 * (w - x0 - n)), b"\x00" + bytes(4 * w)
    icon = icons.tile_rows(n)
    rows = [b"\x00" + left + icon[py - y0] + right if y0 <= py < y0 + n else blank for py in range(h)]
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
