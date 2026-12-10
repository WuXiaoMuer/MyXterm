#!/usr/bin/env python3
"""Rewrite the `upd.py` block of both catalogues from the table.

The block is delimited by its own header comment and the next section's, so re-running this after editing
`upd.py` replaces the old entries instead of appending a second copy.
"""
import re
import subprocess
import sys
from pathlib import Path

root = Path(__file__).resolve().parents[2]
HEADER = "Updates page and its sheets (scripts/i18n/upd.py)"


def block(which: int, indent: str) -> str:
    out = subprocess.run(
        [sys.executable, str(root / "scripts" / "i18n" / "upd.py"), str(which), indent],
        capture_output=True,
        check=True,
    )
    return out.stdout.decode("utf-8").rstrip("\n")


def rewrite(path: Path, which: int, indent: str) -> bool:
    text = path.read_text(encoding="utf-8")
    start = text.find(f"{indent}// --- {HEADER}")
    if start < 0:
        return False
    # The block ends at the next section comment at the same indent.
    rest = text[start:]
    m = re.search(rf"\n{re.escape(indent)}// --- ", rest[len(indent) + 6 :])
    end = start + len(indent) + 6 + m.start() + 1 if m else len(text)
    path.write_text(text[:start] + block(which, indent) + "\n" + text[end:], encoding="utf-8")
    return True


if __name__ == "__main__":
    for rel, which, indent in (
        ("crates/i18n/src/lib.rs", 1, "    "),
        ("crates/i18n/src/catalogues.rs", 2, "        "),
    ):
        p = root / rel
        print(f"{rel}: {'rewritten' if rewrite(p, which, indent) else 'block not found'}")
