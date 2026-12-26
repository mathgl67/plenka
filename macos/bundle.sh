#!/bin/bash
# Makes plenka.app from a built plenka-gui, in a disk image to drag it
# from into Applications. Runs on macOS (its bash is 3.2).
#
#   macos/bundle.sh target/release/plenka-gui 0.3.0 plenka.dmg THIRD-PARTY.txt
#
# The signature is ad hoc: it seals the app (without it, macOS says that a
# downloaded one is damaged) but names no developer, so the first launch
# has to be allowed in the system's settings.
set -euo pipefail

if [ $# -ne 4 ]; then
    echo "usage: $0 <plenka-gui> <version, as 0.3.0> <output.dmg> <third-party licenses>" >&2
    exit 2
fi
gui=$1 version=$2 dmg=$3 licenses=$4
here=$(cd "$(dirname "$0")" && pwd)

work=$(mktemp -d)
mount="$work/mount"
cleanup() {
    if [ -d "$mount" ]; then hdiutil detach -quiet -force "$mount" || true; fi
    rm -rf "$work/image"
    rmdir "$mount" "$work" 2> /dev/null || true
}
trap cleanup EXIT

app="$work/image/plenka.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
install -m 755 "$gui" "$app/Contents/MacOS/plenka-gui"
cp "$here/plenka.icns" "$app/Contents/Resources/"
sed "s/@VERSION@/$version/g" "$here/Info.plist" > "$app/Contents/Info.plist"
plutil -lint "$app/Contents/Info.plist"
codesign --force --sign - "$app"

cp "$here/../COPYING" "$work/image/COPYING.txt"
cp "$licenses" "$work/image/THIRD-PARTY.txt"
ln -s /Applications "$work/image/Applications"

# "Resource busy" comes and goes on GitHub's machines.
for try in 1 2 3 4 5; do
    if hdiutil create -volname plenka -srcfolder "$work/image" -fs HFS+ -format UDZO -ov "$dmg"; then break; fi
    if [ "$try" = 5 ]; then exit 1; fi
    sleep 5
done

# What a user will get: the app in the image, whole.
mkdir "$mount"
hdiutil attach -quiet -nobrowse -readonly -mountpoint "$mount" "$dmg"
codesign --verify --strict --verbose=2 "$mount/plenka.app"
test -x "$mount/plenka.app/Contents/MacOS/plenka-gui"
test -L "$mount/Applications"
echo "$dmg is ready"
