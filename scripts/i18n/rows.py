#!/usr/bin/env python3
"""Extract every settings row's id / label / help from settings_page.rs as JSON.

The strings contain Rust escapes (`\\u{201c}`, `\\u{2026}`, `\\\"`), so the extraction is done on the
raw source and unescaped here; the JSON is what the catalogue generator and the drift test read.
"""
import json
import re
import sys
from pathlib import Path

root = Path(__file__).resolve().parents[2]
src = (root / "apps" / "desktop" / "src" / "settings_page.rs").read_text(encoding="utf-8")

block = src.split("SETTINGS: [SettingDef;", 1)[1].split("\n];", 1)[0]

ESCAPES = {
    "n": "\n",
    "t": "\t",
    "r": "\r",
    "0": "\0",
    "\\": "\\",
    '"': '"',
    "'": "'",
}


def unescape(s: str) -> str:
    out = []
    i = 0
    while i < len(s):
        c = s[i]
        if c != "\\":
            out.append(c)
            i += 1
            continue
        nxt = s[i + 1]
        if nxt == "u" and s[i + 2 : i + 3] == "{":
            end = s.index("}", i)
            out.append(chr(int(s[i + 3 : end], 16)))
            i = end + 1
        elif nxt == "x":
            out.append(chr(int(s[i + 2 : i + 4], 16)))
            i += 4
        elif nxt in ESCAPES:
            out.append(ESCAPES[nxt])
            i += 2
        else:
            out.append(nxt)
            i += 2
    return "".join(out)


def field(body: str, name: str) -> str | None:
    """The value of `name: "..."`, honouring escapes inside the literal."""
    m = re.search(rf"\b{name}:\s*\"", body)
    if not m:
        return None
    i = m.end()
    out = []
    while i < len(body):
        c = body[i]
        if c == "\\":
            out.append(body[i : i + 2])
            i += 2
            continue
        if c == '"':
            return unescape("".join(out))
        out.append(c)
        i += 1
    return None


rows = []
for m in re.finditer(r"SettingDef\s*\{(.*?)\n    \}", block, re.S):
    body = m.group(1)
    rid = field(body, "id")
    if not rid:
        continue
    rows.append(
        {
            "id": rid,
            "section": field(body, "section") or "",
            "label": field(body, "label") or "",
            "help": field(body, "help") or "",
        }
    )

json.dump(rows, sys.stdout, ensure_ascii=False, indent=2)
print()
