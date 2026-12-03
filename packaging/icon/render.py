#!/usr/bin/env python3
"""Render the MyXterm app icon ("Trail") from the layered SVG masters in src/ (see docs/design/APP_ICON.md).

Called by build.sh, which provides a Python with Pillow and an SVG rasteriser (rsvg-convert on PATH, else CairoSVG).
Writes into the output folder:
  AppIcon.iconset/   icon_16x16.png ... icon_512x512@2x.png  (macOS < 26: 824/1024 body, drop shadow, baked highlight)
  mac-1024.png, mac-dark-1024.png                            (the flattened Mac icon, default and dark)
  tile-<n>.png                                               (rounded tile, no shadow: Windows, web, MSIX logos)
  myxterm.ico, favicon.ico, apple-touch-icon.png, favicon.svg
  glow.png                                                   (the glow layer of macos/AppIcon.icon)
Usage: render.py <src dir> <out dir>
"""
import io
import pathlib
import shutil
import struct
import subprocess
import sys

from PIL import Image, ImageChops, ImageFilter

CANVAS = 1024
# Apple's macOS 11-15 app icon template: an 824 px body centred on the 1024 px canvas (100 px margin), continuous
# corners of radius 185.4, and a soft drop shadow. The shadow numbers are fitted to the alpha profile of Apple's own
# pre-26 Terminal.icns: 10 px down, Gaussian sigma 16, black at 20 % (faintly visible above the body too).
BODY = 824
MARGIN = (CANVAS - BODY) // 2
CORNER = 185.4 / 824  # corner radius as a share of the body side
SHADOW_OFFSET, SHADOW_SIGMA, SHADOW_ALPHA = 10, 16, 0.20
# Small sizes are hinted instead of scaled from the template, the way Apple drew its own pre-26 icons (measured on the
# system's Terminal.icns: a 12 px body with 2 px margins at 16 px). Each hinted size names its glyph master, drawn on
# that pixel grid. iconset file -> (pixels, body, offset, glyph); sizes not listed use the template scale and the full
# glyph (chevron.svg + accent.svg).
MAC_HINTS = {
    "icon_16x16": (16, 12, 2, "glyph-grid12"),
    "icon_16x16@2x": (32, 24, 4, "glyph-grid12"),
    "icon_32x32": (32, 26, 3, "glyph-grid26"),
    "icon_32x32@2x": (64, 52, 6, "glyph-grid26"),
}
MAC_SIZES = (16, 32, 128, 256, 512)  # each at @1x and @2x
# Windows and the web have no icon grid, so the tile keeps a one-sixteenth margin (the 16 px tile is the 14 px body).
TILE_BODY = 14 / 16
ICO_SIZES = (16, 20, 24, 32, 40, 48, 64, 128, 256)
FAVICON_SIZES = (16, 32, 48)
TILE_SIZES = (16, 32, 64, 256, 512, 1024)
OVERSAMPLE = 8  # hinted sizes are composed at 8x and box-filtered, so body edges land exactly on pixel boundaries
GLYPH_SHADOW = {"default": ((0, 0, 0), 0.45), "dark": ((0, 0, 0), 0.50)}


def rasterize(svg, size):
    """SVG bytes -> size x size RGBA image."""
    if shutil.which("rsvg-convert"):
        png = subprocess.run(["rsvg-convert", "-w", str(size), "-h", str(size), "-f", "png"],
                             input=svg, stdout=subprocess.PIPE, check=True).stdout
    else:
        import cairosvg
        png = cairosvg.svg2png(bytestring=svg, output_width=size, output_height=size)
    return Image.open(io.BytesIO(png)).convert("RGBA")


def squircle_path(x, y, side, r):
    """Apple's continuous-corner rounded square (the bezier path's 'continuous' corner curve) as an SVG path."""
    a, b, c, d, e, f, g = 1.528665, 1.08849296, 0.86840694, 0.63149379, 0.07491139, 0.37282383, 0.16905956
    # The top-right corner, clockwise, in corner-local units of r: (u, v) = (distance from the right edge, from the top).
    start = (a, 0)
    curves = [((b, 0), (c, 0), (d, e)), ((f, g), (g, f), (e, d)), ((0, c), (0, b), (0, a))]
    half = side / 2

    def place(u, v, quarter_turns):
        px, py = half - u * r, -half + v * r  # relative to the centre
        for _ in range(quarter_turns):
            px, py = -py, px  # 90 degrees clockwise (y points down)
        return f"{x + half + px:.3f} {y + half + py:.3f}"

    out = []
    for k in range(4):
        out.append(("M" if k == 0 else "L") + place(*start, k))
        out += ["C" + " ".join(place(*pt, k) for pt in curve) for curve in curves]
    return " ".join(out) + " Z"


def mask(size, inset=0.0):
    """Alpha mask of the icon shape filling a size x size canvas."""
    side = CANVAS - 2 * inset
    svg = (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {CANVAS} {CANVAS}">'
           f'<path fill="#fff" d="{squircle_path(inset, inset, side, side * CORNER)}"/></svg>')
    return rasterize(svg.encode(), size).getchannel("A")


def tinted(alpha, rgb, strength=1.0):
    img = Image.new("RGBA", alpha.size, rgb + (0,))
    img.putalpha(alpha.point(lambda v: int(v * strength)))
    return img


class Renderer:
    def __init__(self, src):
        self.src = pathlib.Path(src)
        self.cache = {}

    def layer(self, name):
        if name not in self.cache:
            if name == "glyph":  # the full-size glyph is two layers: the white chevron and the blue accent
                img = self.layer("chevron").copy()
                img.alpha_composite(self.layer("accent"))
            else:
                img = rasterize((self.src / f"{name}.svg").read_bytes(), CANVAS)
            self.cache[name] = img
        return self.cache[name]

    def art(self, appearance="default", glyph_name="glyph"):
        """The unmasked, full-bleed 1024 px artwork: background, glow, glyph shadow, glyph, sheen."""
        key = ("art", appearance, glyph_name)
        if key in self.cache:
            return self.cache[key]
        img = self.layer("background-dark" if appearance == "dark" else "background").copy()
        if glyph_name == "glyph":  # the hinted drawings skip the glow: at 16-32 px it blurs into a halo round the cursor
            img.alpha_composite(self.layer("glow"))
        glyph = self.layer(glyph_name)
        alpha = glyph.getchannel("A")
        if glyph_name == "glyph":  # a soft contact shadow lifts the glyph off the background; mud at 16 px, so skipped there
            rgb, strength = GLYPH_SHADOW[appearance]
            soft = ImageChops.offset(alpha.filter(ImageFilter.GaussianBlur(14)), 0, 10)
            img.alpha_composite(tinted(soft, rgb, strength))
        img.alpha_composite(glyph)
        img.alpha_composite(self.layer("highlight"))
        self.cache[key] = img
        return img

    def mac(self, name, appearance="default"):
        """One iconset entry of the flattened Mac icon (macOS < 26): body on Apple's grid, drop shadow, edge light."""
        if name in MAC_HINTS:
            size, body, offset, glyph_name = MAC_HINTS[name]
            k = OVERSAMPLE
            return mount(self.art(appearance, glyph_name), size * k, body * k, offset * k, rim=False).reduce(k)
        size = int(name.split("_")[1].split("x")[0]) * (2 if name.endswith("@2x") else 1)
        return mount(self.art(appearance), CANVAS, BODY, MARGIN).resize((size, size), Image.LANCZOS)

    def tile(self, size, appearance="default"):
        """Rounded tile with a one-sixteenth margin and no shadow: Windows .ico, favicons, MSIX logos."""
        k = OVERSAMPLE if size <= 64 else 2
        body = round(size * TILE_BODY)
        glyph_name = "glyph-grid14" if size <= 32 else "glyph"
        img = mount(self.art(appearance, glyph_name), size * k, body * k, (size - body) * k // 2, rim=size > 64, shadow=False)
        return img.reduce(k)

    def square(self, size, appearance="default"):
        """Full-bleed, unmasked, opaque square: apple-touch-icon (iOS applies its own mask)."""
        return self.art(appearance).resize((size, size), Image.LANCZOS).convert("RGB")


def mount(art, canvas_px, body_px, offset_px, rim=True, shadow=True):
    """Full-bleed artwork -> icon: the masked body at (offset, offset) on a transparent canvas, edge light, drop shadow."""
    scale = body_px / BODY
    body = art.resize((body_px, body_px), Image.LANCZOS)
    shape = mask(body_px)
    if rim:  # inner top edge light, the way a lit tile catches it: a thin rim that fades out by mid-height
        edge = ImageChops.subtract(shape, ImageChops.offset(shape, 0, max(1, round(3 * scale))))
        fade = Image.linear_gradient("L").resize((body_px, body_px)).point(lambda v: max(0, 255 - int(v * 2.2)))
        body.alpha_composite(tinted(ImageChops.multiply(edge, fade), (255, 255, 255), 0.35))
    body.putalpha(shape)
    canvas = Image.new("RGBA", (canvas_px, canvas_px), (0, 0, 0, 0))
    if shadow:
        plate = Image.new("L", (canvas_px, canvas_px), 0)
        plate.paste(shape, (offset_px, offset_px + round(SHADOW_OFFSET * scale)))
        soft = plate.filter(ImageFilter.GaussianBlur(SHADOW_SIGMA * scale))
        canvas.alpha_composite(tinted(soft, (0, 0, 0), SHADOW_ALPHA))
    canvas.alpha_composite(body, (offset_px, offset_px))
    return canvas


def png_bytes(img):
    buf = io.BytesIO()
    img.save(buf, "PNG", optimize=True)
    return buf.getvalue()


def ico(images):
    """[(size, png bytes)] -> .ico with PNG entries."""
    header = struct.pack("<HHH", 0, 1, len(images))
    offset = 6 + 16 * len(images)
    entries, data = b"", b""
    for size, blob in images:
        entries += struct.pack("<BBBBHHII", size % 256, size % 256, 0, 0, 1, 32, len(blob), offset + len(data))
        data += blob
    return header + entries + data


def favicon_svg(src):
    """A small self-contained SVG of the tile for browser tabs: the 16 px glyph on the gradient, full-bleed shape.
    (No glow: at tab size it only muddies the dark tile.)"""
    def shapes(name):
        return "".join(line.strip() for line in (src / name).read_text().splitlines()
                       if line.lstrip().startswith(("<path", "<rect")))
    stops = [line.split('stop-color="')[1][:7] for line in (src / "background.svg").read_text().splitlines()
             if "stop-color" in line]
    return ('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024" width="64" height="64">\n'
            '  <!-- MyXterm tab icon; generated by packaging/icon/build.sh from packaging/icon/src -->\n'
            f'  <defs><linearGradient id="g" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="{stops[0]}"/>'
            f'<stop offset="1" stop-color="{stops[1]}"/></linearGradient></defs>\n'
            f'  <path fill="url(#g)" d="{squircle_path(0, 0, CANVAS, CANVAS * CORNER)}"/>\n'
            f'  {shapes("glyph-grid14.svg")}\n'
            '</svg>\n')


def main():
    if len(sys.argv) != 3:
        sys.exit(__doc__.strip().splitlines()[-1])
    src, out = pathlib.Path(sys.argv[1]), pathlib.Path(sys.argv[2])
    r = Renderer(src)
    iconset = out / "AppIcon.iconset"
    iconset.mkdir(parents=True, exist_ok=True)
    for n in MAC_SIZES:
        for name in (f"icon_{n}x{n}", f"icon_{n}x{n}@2x"):
            (iconset / f"{name}.png").write_bytes(png_bytes(r.mac(name)))
    (out / "mac-1024.png").write_bytes(png_bytes(r.mac("icon_512x512@2x")))
    (out / "mac-dark-1024.png").write_bytes(png_bytes(r.mac("icon_512x512@2x", "dark")))
    for n in TILE_SIZES:
        (out / f"tile-{n}.png").write_bytes(png_bytes(r.tile(n)))
    (out / "myxterm.ico").write_bytes(ico([(n, png_bytes(r.tile(n))) for n in ICO_SIZES]))
    (out / "favicon.ico").write_bytes(ico([(n, png_bytes(r.tile(n))) for n in FAVICON_SIZES]))
    (out / "apple-touch-icon.png").write_bytes(png_bytes(r.square(180)))
    (out / "favicon.svg").write_text(favicon_svg(src))
    (out / "glow.png").write_bytes(png_bytes(r.layer("glow")))
    print(f"render: wrote the iconset, tiles, .ico files and web icons to {out}")


if __name__ == "__main__":
    main()
