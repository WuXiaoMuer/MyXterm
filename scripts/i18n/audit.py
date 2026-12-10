#!/usr/bin/env python3
"""Audit: which i18n keys does the app generate, and which does EN actually hold?

The keys are built at run time (`settings.{id}.label`, `palette.section.{slug}`,
`action.*` from `label_key`), so a static grep for `t("...")` finds nothing.
This walks the same three generators the code uses and diffs the result against
the English catalogue.
"""
import re
import sys
from pathlib import Path

root = Path(__file__).resolve().parents[2]
desktop = root / "apps" / "desktop" / "src"
lib = (root / "crates" / "i18n" / "src" / "lib.rs").read_text(encoding="utf-8")
cats = (root / "crates" / "i18n" / "src" / "catalogues.rs").read_text(encoding="utf-8")


def en_keys() -> set[str]:
    block = lib.split("pub const EN: &[(&str, &str)] = &[", 1)[1].split("\n];", 1)[0]
    return set(re.findall(r'\(\s*"([^"]+)"', block))


def setting_ids() -> list[str]:
    src = (desktop / "settings_page.rs").read_text(encoding="utf-8")
    block = src.split("SETTINGS: [SettingDef;", 1)[1].split("\n];", 1)[0]
    return re.findall(r'SettingDef\s*\{\s*id:\s*"([^"]+)"', block) or re.findall(
        r'id:\s*"([^"]+)"', block
    )


def sections() -> list[str]:
    src = (desktop / "settings_page.rs").read_text(encoding="utf-8")
    m = re.search(r"SECTIONS[^=]*=\s*&?\[([^\]]*)\]", src, re.S)
    if not m:
        return []
    return re.findall(r'"([^"]+)"', m.group(1))


def palette_label_keys() -> dict[str, str]:
    src = (desktop / "palette.rs").read_text(encoding="utf-8")
    m = re.search(r"fn label_key\(id: &str\) -> String \{(.*?)\n\}", src, re.S)
    body = m.group(1) if m else ""
    out = {}
    for cid, key in re.findall(r'"([^"]+)"\s*=>\s*"([^"]+)"', body):
        out[cid] = key
    return out


def palette_sections() -> list[str]:
    src = (desktop / "palette.rs").read_text(encoding="utf-8")
    m = re.search(r"pub const MENUS: \[&str; \d+\] = \[([^\]]*)\]", src, re.S)
    return re.findall(r'"([^"]+)"', m.group(1)) if m else []


def lang_keys(module: str) -> set[str]:
    """The keys of one `mod <name> { pub(crate) const CATALOGUE: &[...] }` block."""
    m = re.search(rf"mod {module} \{{(.*?)\n\}}", cats, re.S)
    if not m:
        return set()
    return set(re.findall(r'\(\s*"([^"]+)"', m.group(1)))


def slug(s: str) -> str:
    return "".join("_" if c in " -" else c for c in s.lower())


def main() -> int:
    en = en_keys()
    zh = lang_keys("zh_cn")
    wanted: dict[str, str] = {}

    for sid in setting_ids():
        wanted[f"settings.{sid}.label"] = f"settings row {sid}"
        wanted[f"settings.{sid}.help"] = f"settings row {sid}"
    for sec in sections():
        wanted[f"settings.section.{slug(sec)}"] = f"settings section {sec}"
    for sec in palette_sections():
        wanted[f"palette.section.{slug(sec)}"] = f"menu {sec}"
    for cid, key in palette_label_keys().items():
        wanted[key] = f"command {cid}"

    missing_en = sorted(k for k in wanted if k not in en)
    missing_zh = sorted(k for k in wanted if k in en and k not in zh)
    unused = sorted(k for k in en if k not in wanted)

    print(f"EN keys            : {len(en)}")
    print(f"zh-CN keys         : {len(zh)}")
    print(f"keys the app builds: {len(wanted)}")
    print()
    print(f"MISSING from EN ({len(missing_en)}) -- fall back to the row's own English text now:")
    for k in missing_en:
        print(f"  {k:52} {wanted[k]}")
    print()
    print(f"in EN, MISSING from zh-CN ({len(missing_zh)}) -- fall back to English:")
    for k in missing_zh:
        print(f"  {k}")
    print()
    print(f"in EN, not built by these three generators ({len(unused)}) -- bar/menu keys, fine:")
    for k in unused:
        print(f"  {k}")
    # Only the catalogue gaps matter: a missing EN key now falls back to the row's own English text.
    return 1 if missing_zh else 0


if __name__ == "__main__":
    sys.exit(main())
