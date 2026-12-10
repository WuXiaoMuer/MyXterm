#!/usr/bin/env python3
"""List every user-visible string literal of one desktop source file.

Used to size a translation batch before writing the table: what the regex finds is what a reader sees.
Identifiers (ids, icon names, element keys) are skipped; so are format strings that are only numbers or
symbols.
"""
import re
import sys
from pathlib import Path

root = Path(__file__).resolve().parents[2]

PATTERNS = [
    (r'\.child\(\s*"((?:[^"\\]|\\.){4,})"', "child"),
    (r'\.child\(\s*format!\(\s*"((?:[^"\\]|\\.){4,})"', "child fmt"),
    (r'\.child\(\s*format!\(\s*"((?:[^"\\]|\\.){4,})"', "child fmt"),
    (r'hint\(\s*"((?:[^"\\]|\\.){4,})"', "hint"),
    (r'hint\(\s*format!\(\s*"((?:[^"\\]|\\.){4,})"', "hint fmt"),
    (r'header\([^,]+,\s*"((?:[^"\\]|\\.){4,})"', "header"),
    (r'kv\(\s*"((?:[^"\\]|\\.){2,})"', "kv"),
    (r'\.label\(\s*"((?:[^"\\]|\\.){3,})"', "label"),
    (r'\.placeholder\(\s*"((?:[^"\\]|\\.){3,})"', "placeholder"),
    (r'\.tooltip\(\s*"((?:[^"\\]|\\.){3,})"', "tooltip"),
    (r'caption\(\s*"((?:[^"\\]|\\.){4,})"', "caption"),
    (r'caption\(\s*format!\(\s*"((?:[^"\\]|\\.){4,})"', "caption fmt"),
    (r'checkbox\([^,]+,\s*[^,]+,\s*"((?:[^"\\]|\\.){4,})"', "checkbox"),
    (r'section\(\s*"((?:[^"\\]|\\.){4,})"', "section"),
    (r'"((?:[^"\\]|\\.){4,})",\s*(?:true|false)\s*\)', "button"),
]


def is_identifier(s: str) -> bool:
    """An id, an icon name or an element key: not something a reader sees as text."""
    return bool(re.fullmatch(r"[A-Za-z0-9_\-.]+", s))


def strings(path: Path) -> list[tuple[int, str, str]]:
    src = path.read_text(encoding="utf-8")
    out: list[tuple[int, str, str]] = []
    seen: set[tuple[int, str]] = set()
    for pat, tag in PATTERNS:
        for m in re.finditer(pat, src):
            s = m.group(1)
            if is_identifier(s):
                continue
            line = src[: m.start()].count("\n") + 1
            if (line, s) in seen:
                continue
            seen.add((line, s))
            out.append((line, tag, s))
    return sorted(out)


if __name__ == "__main__":
    for name in sys.argv[1:]:
        p = root / "apps" / "desktop" / "src" / name
        rows = strings(p)
        print(f"===== {name} ({len(rows)}) =====")
        for line, tag, s in rows:
            print(f"  {line:5} {tag:12} {s[:74]}")
        print()
