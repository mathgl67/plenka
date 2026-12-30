#!/usr/bin/env python3
# SPDX-License-Identifier: LGPL-2.1-or-later
# Copyright (C) 2026 mathgl67
"""The crates of Cargo.lock as sources of a Flatpak manifest: the build has
no network, flatpak-builder downloads them before and checks each checksum.
PLENKA_VERSION, a nightly's, reaches the build by cargo's configuration.

    python3 -I flatpak/cargo-sources.py target/flatpak/cargo-sources.json
"""
import json
import os
import pathlib
import sys
import tomllib

ROOT = pathlib.Path(__file__).resolve().parent.parent
CRATES_IO = "registry+https://github.com/rust-lang/crates.io-index"
CONFIG = """[source.crates-io]
replace-with = "vendored"
[source.vendored]
directory = "cargo/vendor"
"""


def main():
    sources = []
    for p in tomllib.loads((ROOT / "Cargo.lock").read_text(encoding="utf-8"))["package"]:
        if "source" not in p:
            continue  # one of plenka's own
        if p["source"] != CRATES_IO:
            sys.exit(f"{p['name']}: {p['source']} is not crates.io")
        name, version, checksum = p["name"], p["version"], p["checksum"]
        dest = f"cargo/vendor/{name}-{version}"
        sources.append({"type": "archive", "archive-type": "tar-gzip", "sha256": checksum, "dest": dest,
                        "url": f"https://static.crates.io/crates/{name}/{name}-{version}.crate"})
        sources.append({"type": "inline", "contents": json.dumps({"package": checksum, "files": {}}),
                        "dest": dest, "dest-filename": ".cargo-checksum.json"})
    print(f"{len(sources) // 2} crates")
    config = CONFIG
    if version := os.environ.get("PLENKA_VERSION"):
        config += f"[env]\nPLENKA_VERSION = {json.dumps(version)}\n"
    sources.append({"type": "inline", "contents": config, "dest": "cargo", "dest-filename": "config.toml"})
    pathlib.Path(sys.argv[1]).write_text(json.dumps(sources, indent=1), encoding="utf-8")


if __name__ == "__main__":
    main()
