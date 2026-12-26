#!/usr/bin/env python3
"""The licenses of what the plenka programs are built with, on this system:
the crates of Cargo.lock they link, and the code and font plenka includes.

    python3 -I licenses/third-party.py THIRD-PARTY.txt

release.yml puts the file in the archives. Identical texts are written once.
"""
import collections
import json
import pathlib
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
NAMES = ("license", "licence", "copying", "copyright", "notice", "unlicense", "ofl")
# Code adapted from other projects: the notice is in the file's comments.
ADAPTED = {
    "OptiScan 135 (the OpticFilm driver)": "plenka-drivers/src/plustek/mod.rs",
    "LightCraft (masks, perspective, watermarks)": "plenka-filmscan/src/zone.rs",
}


def cargo(*args):
    return subprocess.run(["cargo", *args], cwd=ROOT, check=True, capture_output=True, encoding="utf-8").stdout


def texts(folder):
    """The license files of a crate, also those of the fonts it carries."""
    found = [p for p in sorted(folder.rglob("*")) if p.is_file() and p.name.lower().startswith(NAMES) and p.suffix not in (".rs", ".html")]
    return [p.read_text(encoding="utf-8", errors="replace").replace("\r\n", "\n").strip() for p in found]


def notice(path):
    """The comments around a notice of the MIT license, in a source file."""
    lines = (ROOT / path).read_text(encoding="utf-8").splitlines()
    comments = [line.lstrip("/!").strip().removeprefix(">").strip() if line.startswith("//") else None for line in lines]
    at = next(i for i, c in enumerate(comments) if c and "Permission is hereby granted" in c)
    first = max((i for i in range(at) if comments[i] and "Copyright" in comments[i] and "mathgl67" not in comments[i]), default=at)
    last = next(i for i in range(at, len(comments)) if comments[i] is None or "SOFTWARE." in comments[i])
    return "\n".join(c or "" for c in comments[first:last + 1]).strip()


def main():
    linked = set()
    for line in cargo("tree", "--locked", "-p", "plenka-cli", "-p", "plenka-gui", "-e", "normal", "--prefix", "none", "--format", "{p}").splitlines():
        if line:
            name, version = line.split()[:2]
            linked.add((name, version.lstrip("v")))
    by_text, without = collections.defaultdict(list), []
    for p in json.loads(cargo("metadata", "--locked", "--format-version", "1"))["packages"]:
        if (p["name"], p["version"]) not in linked or p["source"] is None:
            continue
        title = f"{p['name']} {p['version']} ({p['license'] or 'see its text'})"
        found = texts(pathlib.Path(p["manifest_path"]).parent)
        for text in dict.fromkeys(found):
            by_text[text].append(title)
        if not found:
            without.append(f"{title}, {', '.join(p['authors']) or 'its authors'}: {p['repository'] or ''}")
    for title, path in ADAPTED.items():
        by_text[notice(path)].append(title)
    by_text[(ROOT / "plenka-roll/assets/fonts/OFL-Inter.txt").read_text(encoding="utf-8").strip()].append("Inter, the font of the signatures")
    rule = "=" * 72
    out = ["plenka is free software (LGPL-2.1-or-later, see COPYING). Its programs also",
           "contain the works below, under their own licenses, and the Rust standard",
           "library (MIT or Apache-2.0, https://github.com/rust-lang/rust).", ""]
    for text, titles in sorted(by_text.items(), key=lambda t: sorted(t[1])[0].lower()):
        out += [rule, *sorted(titles, key=str.lower), rule, "", text, ""]
    if without:
        out += [rule, "Published without a text: under the MIT or Apache-2.0 licenses, as above", rule, "", *sorted(without), ""]
    pathlib.Path(sys.argv[1]).write_text("\n".join(out), encoding="utf-8", newline="\n")
    print(f"{len(linked)} crates, {len(by_text)} texts, {len(without)} without one")


if __name__ == "__main__":
    main()
