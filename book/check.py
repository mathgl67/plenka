#!/usr/bin/env python3
"""Checks the guide once built (book/build.sh), and says what is wrong:

- a link to a page, a section or a picture that does not exist, a redirect
  that leads nowhere, or one that hides a section still there;
- a page not in the summary;
- the two languages out of step: pages, titles, tables, pictures, options,
  keys, links out.

    python3 -I book/check.py [folder that holds en/ and fr/]

The options themselves are checked against the program by plenka-cli's test
`the_guide_has_every_option`.
"""
import html
import re
import sys
from pathlib import Path
from urllib.parse import unquote

BOOK = Path(__file__).resolve().parent
LANGS = ("en", "fr")
# Made by mdbook from the others, or not from a page.
MADE = {"print.html", "toc.html", "404.html"}
# The French names of the keys.
KEYS = {
    "Bas": "Down", "Haut": "Up", "Gauche": "Left", "Droite": "Right", "Début": "Home", "Fin": "End",
    "Page préc.": "Page Up", "Page suiv.": "Page Down", "Entrée": "Enter", "Échap": "Escape",
    "Espace": "Space", "Maj": "Shift", "Suppr": "Delete", "Retour arrière": "Backspace",
}
wrong = []


def links(site, lang):
    """Every link and picture of the pages; how many."""
    root, count = site / lang, 0
    pages = {p.name: p.read_text(encoding="utf-8") for p in root.glob("*.html")}
    ids = {p: set(map(html.unescape, re.findall(r'\bid="([^"]*)"', s))) for p, s in pages.items()}

    def leads(page, anchor):
        return page in pages and (not anchor or anchor in ids[page])

    for page, text in pages.items():
        main = re.search(r"<main>.*</main>", text, re.S)
        if page in MADE or not main:
            continue
        for kind, link in re.findall(r'\b(href|src)="([^"]*)"', main[0]):
            link = unquote(html.unescape(link))
            if re.match(r"[a-z]+:", link):
                continue
            count += 1
            to, _, anchor = link.partition("#")
            if not (leads(to or page, anchor) if kind == "href" else (root / to).is_file()):
                wrong.append(f"{lang}/{page}: {link} leads nowhere")

    toml = (BOOK / lang / "book.toml").read_text(encoding="utf-8")
    for old, new in re.findall(r'^"/(.*?)" = "(.*?)"', toml, re.M):
        to, _, anchor = new.partition("#")
        if not leads(to, anchor):
            wrong.append(f"{lang}/book.toml: the redirect of {old} leads nowhere ({new})")
        page, _, anchor = unquote(old).partition("#")
        if anchor and anchor in ids.get(page, ()):
            wrong.append(f"{lang}/book.toml: {old} is redirected, and still there")
    return count


def shape(text):
    """What a page has whatever its language."""
    prose = re.sub(r"^```.*?^```", "", text, flags=re.M | re.S)
    rows = re.findall(r"^\|.*$", prose, re.M)
    return {
        "titles": re.findall(r"^#+(?= )", prose, re.M),
        # By number of cells; `\|` is a bar in a cell.
        "table rows": [len(re.findall(r"(?<!\\)\|", r)) for r in rows],
        "code blocks": re.findall(r"^```(\w+)", text, re.M),
        "pictures": re.findall(r"images/[\w.-]+", prose),
        "options": set(re.findall(r"(?<![\w-])--[a-z][a-z0-9-]*[a-z0-9]", re.sub(r"\]\([^)]*\)", "]", text))),
        "keys": {KEYS.get(k, k) for k in re.findall(r"<kbd>(.*?)</kbd>", prose)},
        "links out": set(re.findall(r"https?://[^\s)>]+", text)),
    }


def both():
    """The two languages' sources, side by side."""
    src = {lang: {p.name: p.read_text(encoding="utf-8") for p in (BOOK / lang / "src").glob("*.md")} for lang in LANGS}
    en, fr = src["en"], src["fr"]
    for name in sorted(en.keys() ^ fr.keys()):
        wrong.append(f"{name}: in one language only")
    for lang, pages in src.items():
        summary = re.findall(r"\]\((.*?)\)", pages["SUMMARY.md"])
        for name in sorted(pages.keys() - set(summary) - {"SUMMARY.md"}):
            wrong.append(f"{lang}/{name}: not in the summary")
    if re.findall(r"\]\((.*?)\)", en["SUMMARY.md"]) != re.findall(r"\]\((.*?)\)", fr["SUMMARY.md"]):
        wrong.append("SUMMARY.md: not the same pages in the same order")
    for name in sorted(en.keys() & fr.keys()):
        a, b = shape(en[name]), shape(fr[name])
        for what in a:
            if a[what] == b[what]:
                continue
            if isinstance(a[what], list):
                said = f"{len(a[what])} in English, {len(b[what])} in French"
                if len(a[what]) == len(b[what]):
                    said = "not the same, or not in the same order"
            else:
                said = f"in one language only: {', '.join(sorted(a[what] ^ b[what]))}"
            wrong.append(f"{name}: {what}: {said}")


def main():
    site = Path(sys.argv[1]) if len(sys.argv) > 1 else BOOK / "site"
    if not all((site / lang / "index.html").is_file() for lang in LANGS):
        sys.exit(f"{site}: the guide is not built there (book/build.sh)")
    count = sum(links(site, lang) for lang in LANGS)
    both()
    print("\n".join(wrong) or f"The guide is right: {count} links and pictures lead somewhere, both languages in step.")
    sys.exit(bool(wrong))


if __name__ == "__main__":
    main()
