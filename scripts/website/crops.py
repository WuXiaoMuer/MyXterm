#!/usr/bin/env python3
"""Cut 1:1 website detail crops from real MyXterm screenshots.

Run from anywhere: python3 scripts/website/crops.py. New 1120x700 shots take
precedence; missing ones use the existing 1440x900 capture. Requires Pillow or,
on macOS, sips. No resampling, compositing, or retouching is performed.
"""
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[2] / 'website' / 'assets'
NEW = ROOT / 'shots1120'
OUT = ROOT / 'crops'
OUT.mkdir(exist_ok=True)

# name: source, rectangle at 1120, rectangle at 1440 (left, top, width, height)
CROPS = {
    'hero-hosts-dark': ('hosts-dark', (260, 70, 720, 440), (340, 90, 720, 440)),
    'hero-hosts-light': ('hosts-light', (260, 70, 720, 440), (340, 90, 720, 440)),
    'hosts-detail': ('hosts-dark', (260, 145, 720, 300), (340, 185, 720, 300)),
    'highlight-detail': ('terminal-highlight-dark', (260, 75, 760, 250), (340, 95, 760, 250)),
    'split-detail': ('terminal-split-dark', (260, 70, 760, 180), (340, 90, 760, 180)),
    'palette-detail': ('palette-dark', (240, 125, 640, 245), (400, 160, 640, 245)),
    'editor-detail': ('editor-dark', (220, 0, 680, 700), (380, 90, 680, 720)),
    'hosts-theme-light': ('hosts-light', (280, 175, 352, 200), (360, 210, 352, 200)),
    'hosts-theme-high-contrast': ('hosts-high-contrast', (280, 175, 352, 200), (360, 210, 352, 200)),
    'hosts-theme-dark': ('hosts-dark', (280, 175, 352, 200), (360, 210, 352, 200)),
}
try:
    from PIL import Image
except ImportError:
    Image = None

for name, (stem, rect1120, rect1440) in CROPS.items():
    src = NEW / f'{stem}.png'
    rect = rect1120
    if not src.exists():
        src = ROOT / f'{stem}.png'
        rect = rect1440
    if not src.exists():
        print(f'skip {name}: no source')
        continue
    x, y, w, h = rect
    dest = OUT / f'{name}.png'
    if Image:
        with Image.open(src) as im:
            if x + w > im.width or y + h > im.height:
                raise ValueError(f'{name}: crop exceeds {src}')
            im.crop((x, y, x + w, y + h)).save(dest, optimize=True)
    else:
        subprocess.run(['sips', '-c', str(h), str(w), '--cropOffset', str(y), str(x), str(src), '--out', str(dest)], check=True, stdout=subprocess.DEVNULL)
    print(f'{dest.relative_to(ROOT)} {w}x{h} <- {src.name}')
