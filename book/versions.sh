#!/bin/sh
# Builds the guide as it is published, into book/site: the latest release's
# at the root, this checkout's (main) under dev/, the earlier releases' under
# their number, from 0.4.0 on. Needs the tags. Each page gets the choice of
# the version (versions.js).
#
#   BASE=/plenka/ book/versions.sh
set -eu
cd "$(dirname "$0")"
base=${BASE:-/plenka/}
site="$PWD/site"
work=$(mktemp -d)
trap 'git worktree remove --force "$work/src" 2> /dev/null || true; rm -rf "$work"' EXIT
rm -rf "$site"

# build <book folder> <folder of the site, "" or ending with />
build() {
    for lang in en fr; do
        MDBOOK_OUTPUT__HTML__SITE_URL="$base$2$lang/" mdbook build "$1/$lang" -d "$site/$2$lang"
    done
    cp index.html "$site/$2index.html"
    cp theme/favicon.svg "$site/$2logo.svg"
}

# The releases, the latest first: v0.4.0 is the oldest kept.
releases=$(git tag --list 'v*' --sort=-v:refname | grep -E '^v[0-9]+\.[0-9]+\.[0-9]+$' | sed '/^v0\.4\.0$/q' || true)
list= latest=
for tag in $releases; do
    number=${tag#v}
    if [ -z "$latest" ]; then latest=$number folder=; else folder="$number/"; fi
    git worktree add --quiet --detach "$work/src" "$tag"
    build "$work/src/book" "$folder"
    git worktree remove --force "$work/src"
    list="$list[\"$folder\", \"$number\"], "
done
if [ -n "$latest" ]; then build "$PWD" dev/; dev=dev/; else build "$PWD" ""; dev=; fi

{ echo "var VERSIONS = [$list[\"$dev\", \"main\"]];"; cat theme/versions.js; } > "$site/versions.js"
# Its place seen from each page, and the page's version.
cd "$site"
find . -name '*.html' ! -name index.html -o -path '*/en/*' -name index.html -o -path '*/fr/*' -name index.html | while read -r page; do
    page=${page#./}
    up=$(printf '%s' "$page" | sed 's|[^/]*$||; s|[^/]*/|../|g')
    folder=$(printf '%s' "$page" | sed -E 's#(^|/)(en|fr)/.*$#\1#')
    sed -i.bak "s|</body>|<script src=\"${up}versions.js\" data-up=\"$up\" data-version=\"$folder\"></script></body>|" "$page"
    rm "$page.bak"
done
echo "book/site/ is ready: ${latest:-no release}, main${releases:+, $(echo "$releases" | tail -n +2 | tr '\n' ' ')}"
