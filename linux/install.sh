#!/bin/sh
# SPDX-License-Identifier: LGPL-2.1-or-later
# Copyright (C) 2026 mathgl67
#
# Put plenka in the menus of the desktop, for this user, with its icon
# (Wayland takes the window's icon from there too).
#
#   install.sh [plenka-gui]     the program, else the one beside this
#                               script, else the one in the PATH
#   install.sh --remove
set -eu

here=$(cd "$(dirname "$0")" && pwd)
data=${XDG_DATA_HOME:-$HOME/.local/share}
entry=$data/applications/plenka.desktop
icon=$data/icons/hicolor/scalable/apps/plenka.svg

refresh() {
    # What the desktop keeps of its menus; it also looks by itself.
    if command -v update-desktop-database >/dev/null; then update-desktop-database -q "$data/applications" || true; fi
    if command -v kbuildsycoca6 >/dev/null; then kbuildsycoca6 >/dev/null 2>&1 || true; fi
}

if [ "${1:-}" = --remove ]; then
    rm -f "$entry" "$icon"
    refresh
    echo "Removed $entry and $icon"
    exit
fi

if [ $# -gt 0 ]; then
    program=$1
elif [ -x "$here/plenka-gui" ]; then
    program=$here/plenka-gui
else
    program=$(command -v plenka-gui) || { echo "plenka-gui not found: install.sh /path/to/plenka-gui" >&2; exit 1; }
fi
[ -x "$program" ] && [ ! -d "$program" ] || { echo "$program: not a program" >&2; exit 1; }
program=$(cd "$(dirname "$program")" && pwd)/$(basename "$program")
case $program in
    *[\"\\\`\$%]*) echo "$program: a path with \" \\ \` \$ or % does not go in a menu" >&2; exit 1 ;;
esac

# In the archive the logo is beside this script; in the sources, in assets/.
logo=$here/plenka.svg
[ -f "$logo" ] || logo=$here/../assets/logo.svg

mkdir -p "$(dirname "$entry")" "$(dirname "$icon")"
cp "$logo" "$icon"
while IFS= read -r line; do
    case $line in
        Exec=*) printf 'Exec="%s" %%f\n' "$program" ;;
        *) printf '%s\n' "$line" ;;
    esac
done < "$here/plenka.desktop" > "$entry"
refresh
echo "plenka is in the menus: $entry"
echo "It starts $program: run this again if you move it."
