#!/bin/sh
# SPDX-License-Identifier: LGPL-2.1-or-later
# Copyright (C) 2026 mathgl67
#
# Build plenka's Flatpak, target/flatpak/plenka.flatpak, to be installed by
# `flatpak install --user target/flatpak/plenka.flatpak`.
#
# It needs flatpak-builder, and from Flathub: org.freedesktop.Sdk//26.08 and
# org.freedesktop.Sdk.Extension.rust-stable//26.08.
set -eu

cd "$(dirname "$0")/.."
id=io.github.mathgl67.plenka
out=target/flatpak

mkdir -p "$out"
python3 -I flatpak/cargo-sources.py "$out/cargo-sources.json"
flatpak-builder --user --force-clean --state-dir="$out/state" --repo="$out/repo" "$out/build" "flatpak/$id.yml"
flatpak build-bundle --runtime-repo=https://dl.flathub.org/repo/flathub.flatpakrepo "$out/repo" "$out/plenka.flatpak" "$id" stable
echo "$out/plenka.flatpak is ready"
