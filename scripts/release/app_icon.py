#!/usr/bin/env python3
"""Write packaging/windows/myxterm.ico: the interim Windows app icon (exe resource, shortcuts, Add/Remove Programs).

The same plain "M" monogram as the website's tab icon (scripts/website/icons.py draws both, standard library only),
at every size Windows asks for: 16, 20, 24, 32, 40, 48, 64, 128 and 256 px, 32-bit PNG entries.
TODO(logo): the final logo is the owner's decision (candidates in docs/design/logo/); swap the drawing then.
Deterministic: the same script always writes the same bytes. CI regenerates it and fails if the committed file differs.
Usage: python3 scripts/release/app_icon.py [output path]
"""
import pathlib
import sys

ROOT = pathlib.Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts" / "website"))
import icons  # noqa: E402  (the website's icon renderer)

SIZES = (16, 20, 24, 32, 40, 48, 64, 128, 256)


def main():
    out = pathlib.Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "packaging" / "windows" / "myxterm.ico"
    out.write_bytes(icons.ico([(n, icons.render(n)) for n in SIZES]))
    print(f"app icon: wrote {out} ({', '.join(map(str, SIZES))} px)")


if __name__ == "__main__":
    main()
