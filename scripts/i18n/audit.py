#!/usr/bin/env python3
"""Audit: which i18n keys does the app use, and which do the catalogues hold?

Three kinds of key, three ways of finding them:

- **Generated** (`settings.{id}.label`, `palette.section.{slug}`, `action.*`): built at run time, so a grep for
  `t("...")` finds nothing. The generators in the code are walked instead.
- **Literal** (`myxterm_i18n::t("...")`, `t_fmt("...")`, `("seg.off", "Off")` in a `segments_i18n` call):
  read straight out of the source.
- **Tabular** (`chrome.py`): the Settings page's own chrome, which the script that writes the catalogues also
  holds.

Fails when the Chinese catalogue lacks a key English has: that is what puts an English string in the middle of
a Chinese page.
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


def lang_keys(module: str) -> set[str]:
    """The keys of one `mod <name> { pub(crate) const CATALOGUE: &[...] }` block."""
    m = re.search(rf"mod {module} \{{(.*?)\n\}}", cats, re.S)
    if not m:
        return set()
    return set(re.findall(r'\(\s*"([^"]+)"', m.group(1)))


def setting_ids() -> list[str]:
    src = (desktop / "settings_page.rs").read_text(encoding="utf-8")
    block = src.split("SETTINGS: [SettingDef;", 1)[1].split("\n];", 1)[0]
    return re.findall(r'id:\s*"([^"]+)"', block)


def sections() -> list[str]:
    src = (desktop / "settings_page.rs").read_text(encoding="utf-8")
    m = re.search(r"SECTIONS[^=]*=\s*&?\[([^\]]*)\]", src, re.S)
    return re.findall(r'"([^"]+)"', m.group(1)) if m else []


def palette_label_keys() -> dict[str, str]:
    src = (desktop / "palette.rs").read_text(encoding="utf-8")
    m = re.search(r"fn label_key\(id: &str\) -> String \{(.*?)\n\}", src, re.S)
    body = m.group(1) if m else ""
    return dict(re.findall(r'"([^"]+)"\s*=>\s*"([^"]+)"', body))


def palette_sections() -> list[str]:
    src = (desktop / "palette.rs").read_text(encoding="utf-8")
    m = re.search(r"pub const MENUS: \[&str; \d+\] = \[([^\]]*)\]", src, re.S)
    return re.findall(r'"([^"]+)"', m.group(1)) if m else []


def literal_keys() -> dict[str, str]:
    """Keys used as string literals in the desktop sources.

    Every way a key reaches the catalogue is read here: a `t("k")` call, a `(key, English)` label pair, a
    `key:` field, a `t_static_in(.., "k")` helper, the `t(if c { "a" } else { "b" })` form, and a key handed
    to a helper as a positional argument (`btn("hk-save", "check", "auth.btn.trust_save", false)`).
    """
    # A key is a dotted lowercase identifier; anything else in a string literal is not one.
    KEY = r'"([a-z][\w]*(?:\.[\w]+)+)"'
    PREFIXES = ("settings.", "seg.", "env.", "upd.", "auth.", "date.", "menu.", "action.", "palette.")
    out: dict[str, str] = {}
    for path in sorted(desktop.glob("*.rs")):
        src = path.read_text(encoding="utf-8")
        for key in re.findall(rf"myxterm_i18n::t(?:_fmt|_static)?\(\s*{KEY}", src):
            out[key] = f"{path.name}: t()"
        # `segments_i18n` / `upd_fact` / the theme picker's (key, english) pairs: the first element is the key.
        for key in re.findall(rf"\(\s*{KEY},\s*\"[^\"]*\"\s*\)", src):
            if key.startswith(PREFIXES):
                out[key] = f"{path.name}: label pair"
        # The command bar's buttons carry their key in a `key:` field, not in a call.
        for key in re.findall(rf"\bkey:\s*{KEY}", src):
            if key.startswith(PREFIXES):
                out[key] = f"{path.name}: key field"
        # `t_static_in(current(), "menu.app")`: a literal key passed through a helper.
        for key in re.findall(rf"t_static_in\([^,]+,\s*{KEY}", src):
            out[key] = f"{path.name}: t_static_in"
        # A local `let t = |key| myxterm_i18n::t_static_in(...)` helper, then `t("menu.app")`.
        if re.search(r"let t = \|key: &'static str\| myxterm_i18n::t_static_in", src):
            for key in re.findall(rf"\bt\({KEY}\)", src):
                out[key] = f"{path.name}: t() helper"
        # `t(if cond { "upd.mute" } else { "upd.skip" })`: both arms are keys.
        for m in re.finditer(r"myxterm_i18n::t\(\s*if\b(.*?)\n\s*\)", src, re.S):
            for key in re.findall(KEY, m.group(1)):
                if key.startswith(PREFIXES):
                    out[key] = f"{path.name}: t(if)"
        # A key passed as a positional argument to a helper that looks it up itself: `btn(id, icon, key, ..)`,
        # `kv("auth.kv.key_type", value, colour)`, `header(icon, key, hop, prod)`. The argument list may span
        # lines and may contain nested calls, so the match is bracket-balanced rather than a flat regex.
        for m in re.finditer(r"\b(?:btn|kv|header|upd_fact|upd_section)\(", src):
            depth, i = 1, m.end()
            while i < len(src) and depth:
                depth += {"(": 1, ")": -1}.get(src[i], 0)
                i += 1
            for key in re.findall(KEY, src[m.end() : i]):
                if key.startswith(PREFIXES):
                    out[key] = f"{path.name}: {m.group(0)[:-1]}()"
        # A `match` arm whose value is a key, handed to `t` afterwards:
        # `let (title, …) = match stop { … => ("auth.stop.changed.title", …) }`.
        for key in re.findall(rf"=>\s*\(\s*{KEY},", src):
            if key.startswith(PREFIXES):
                out[key] = f"{path.name}: match arm"
        # A key chosen by a small function and looked up by the caller: `fn paused_key(..) -> &'static str`.
        for fn in re.findall(r"fn (\w+)\([^)]*\)\s*->\s*&'static str", src):
            body = re.search(rf"fn {fn}\([^)]*\)\s*->\s*&'static str\s*\{{(.*?)\n\}}", src, re.S)
            if body and "myxterm_i18n" not in body.group(1):
                for key in re.findall(KEY, body.group(1)):
                    if key.startswith(PREFIXES):
                        out[key] = f"{path.name}: {fn}()"
    # `month_name` in the i18n crate builds `date.month.{m}` for m in 1..=12.
    if "date.month.{m}" in lib:
        for m in range(1, 13):
            out[f"date.month.{m}"] = "lib.rs: month_name"
    return out


def chrome_keys() -> dict[str, str]:
    sys.path.insert(0, str(root / "scripts" / "i18n"))
    try:
        import chrome
    except ImportError:
        return {}
    return {row[0]: "chrome.py" for row in chrome.CHROME}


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
    wanted.update(literal_keys())
    wanted.update(chrome_keys())

    # `option_as_meta` has no static key: its English text is chosen at run time by platform::key().
    skipped = {"settings.option_as_meta.label", "settings.option_as_meta.help"}
    missing_en = sorted(k for k in wanted if k not in en and k not in skipped)
    missing_zh = sorted(k for k in wanted if k in en and k not in zh)
    unused = sorted(k for k in en if k not in wanted)

    print(f"EN keys            : {len(en)}")
    print(f"zh-CN keys         : {len(zh)}")
    print(f"keys the app uses  : {len(wanted)}")
    print()
    print(f"used but MISSING from EN ({len(missing_en)}) -- fall back to the caller's own English text:")
    for k in missing_en:
        print(f"  {k:52} {wanted[k]}")
    print()
    print(f"in EN, MISSING from zh-CN ({len(missing_zh)}) -- an English string in a Chinese page:")
    for k in missing_zh:
        print(f"  {k:52} {wanted[k]}")
    print()
    print(f"in EN, not used by the app ({len(unused)}):")
    for k in unused:
        print(f"  {k}")
    print()
    print(f"skipped on purpose ({len(skipped)}): {', '.join(sorted(skipped))}")
    return 1 if missing_zh else 0


if __name__ == "__main__":
    sys.exit(main())
