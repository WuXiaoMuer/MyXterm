#!/usr/bin/env python3
"""Feature status chips on the English pages follow docs/features.toml.

Usage (from the repository root):
    python3 scripts/website/status.py           # exit 1 if a chip disagrees with features.toml
    python3 scripts/website/status.py --write   # rewrite the chips that can be derived, then report the rest

A chip is `<span class="st st-<status>">…</span>`. It belongs to the feature IDs next to it: the
`<span class="id">ID</span>` spans directly before or after it, separated only by spaces. When features.toml changes a
status, `--write` updates every chip whose IDs all have the same new status; a chip whose IDs disagree needs a hand
edit. A chip about part of a feature (SESS-008 covers SecureCRT and Royal TS imports) carries `data-scope="part"` and
is left alone.

Sentences that state a status in words ("MyXterm doesn't embed RDP") declare it on their element:
`data-status-of="PROTO-003=planned PROTO-004=planned"`. When features.toml no longer says that, `check` fails and
names the element: rewrite the sentence, then update the attribute.

docs/features.html is a snapshot of features.toml at the commit it names and is refreshed as a whole, so it is not
checked here. After either, run `i18n.py extract` and update the translations it marks stale
(chips sit in fact segments, so the build fails until they are retranslated).

Translated pages are generated from these English pages, so they are never edited here. Standard library only.
"""
import argparse
import pathlib
import re
import sys
import tomllib

ROOT = pathlib.Path(__file__).resolve().parents[2]
SITE = ROOT / "website"
FEATURES = ROOT / "docs" / "features.toml"
LABELS = {"planned": "planned", "partial": "partial", "in_progress": "in progress", "implemented": "implemented",
          "verified": "verified"}
CHIP = r'<span class="st st-(?P<st>[a-z_]+)">(?P<label>[^<]*)</span>'
ID = r'<span class="id">(?P<id>[A-Z]+-\d+)</span>'
# A run of chips and id spans separated only by whitespace.
RUN = re.compile(rf'(?:{CHIP.replace("?P<st>", "").replace("?P<label>", "")}|{ID.replace("?P<id>", "")})'
                 rf'(?:\s+(?:{CHIP.replace("?P<st>", "").replace("?P<label>", "")}|{ID.replace("?P<id>", "")}))*')
ROW = re.compile(r'(<tr><td class="id">(?P<id>[A-Z]+-\d+)</td>.*?)' + CHIP + r'(</td></tr>)')


def statuses():
    data = tomllib.loads(FEATURES.read_text(encoding="utf-8"))
    out = {}
    for f in data.get("feature", data.get("features", [])):
        if isinstance(f, dict) and "id" in f and "status" in f:
            out[f["id"]] = f["status"]
    return out


SNAPSHOTS = {"docs/features.html"}  # rendered from features.toml at a named commit


def pages(site=None):
    site = site or SITE
    files = sorted(list(site.glob("*.html")) + list((site / "docs").glob("*.html")) + list((site / "guides").glob("*.html")))
    return [f for f in files if f.relative_to(site).as_posix() not in SNAPSHOTS]


DECLARED = re.compile(r'<(?P<tag>[a-z0-9]+)\b[^>]*\sdata-status-of="(?P<pairs>[^"]+)"')


def chip(status):
    return f'<span class="st st-{status}">{LABELS.get(status, status)}</span>'


def process(text, known, where):
    """(new text, problems): chips rewritten from features.toml where all their IDs agree."""
    problems = []

    def fix_run(m):
        run = m.group(0)
        chips = list(re.finditer(CHIP, run))
        ids = re.findall(ID, run)
        if len(chips) != 1 or not ids:
            return run
        unknown = [i for i in ids if i not in known]
        if unknown:
            problems.append(f"{where}: chip next to unknown feature ID {', '.join(unknown)}")
            return run
        wanted = {known[i] for i in ids}
        current = chips[0].group("st")
        if len(wanted) > 1:
            problems.append(f"{where}: one chip «{chips[0].group('label')}» for {', '.join(ids)}, whose statuses differ "
                            f"({', '.join(sorted(wanted))}); split the sentence by hand")
            return run
        status = wanted.pop()
        if current != status or chips[0].group("label") != LABELS.get(status, status):
            problems.append(f"{where}: {', '.join(ids)} is {status} in features.toml, the page says {current}")
            return run[:chips[0].start()] + chip(status) + run[chips[0].end():]
        return run

    def fix_row(m):
        fid, current = m.group("id"), m.group("st")
        status = known.get(fid)
        if status is None:
            problems.append(f"{where}: table row for unknown feature ID {fid}")
            return m.group(0)
        if current != status or m.group("label") != LABELS.get(status, status):
            problems.append(f"{where}: {fid} is {status} in features.toml, the table says {current}")
            return m.group(1) + chip(status) + m.group(m.lastindex)
        return m.group(0)

    text = ROW.sub(fix_row, text)
    text = RUN.sub(fix_run, text)
    for m in DECLARED.finditer(text):
        line = text.count("\n", 0, m.start()) + 1
        for pair in m.group("pairs").split():
            fid, _, said = pair.partition("=")
            now = known.get(fid)
            if now is None:
                problems.append(f"{where}:{line}: data-status-of names unknown feature {fid}")
            elif now != said:
                problems.append(f"{where}:{line}: this <{m.group('tag')}> says {fid} is {said}; features.toml says {now}. "
                                f"Rewrite the sentence, then set data-status-of to {fid}={now}")
    return text, problems


def run(write, site=None):
    known = statuses()
    all_problems = []
    for path in pages(site):
        text = path.read_text(encoding="utf-8")
        new, problems = process(text, known, path.relative_to(path.parents[1] if path.parent.name in ("docs", "guides") else path.parent).as_posix())
        all_problems += problems
        if write and new != text:
            path.write_text(new, encoding="utf-8")
    return all_problems


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--write", action="store_true", help="rewrite the chips that can be derived from features.toml")
    args = ap.parse_args()
    problems = run(args.write)
    if args.write:
        problems = run(False)  # what is left after the rewrite needs a hand edit
    if problems:
        sys.exit("status:\n  " + "\n  ".join(problems))
    print(f"status: every chip on {len(pages())} English pages matches docs/features.toml")


if __name__ == "__main__":
    main()
