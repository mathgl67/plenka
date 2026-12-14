#!/bin/sh
# Builds the English and French books into book/site/{en,fr}, with a
# landing page that picks the reader's language.
set -eu
cd "$(dirname "$0")"
rm -rf site
for lang in en fr; do
    mdbook build "$lang"
done
cp index.html site/index.html
cp theme/favicon.svg site/logo.svg
echo "book/site/ is ready"
