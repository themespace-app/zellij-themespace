#!/bin/sh
# Writes the themes and the file they fill again, from the commit of ThemeSpace's core in core.txt.
# With --check it only says whether they're the same.
set -eu
here=$(cd "$(dirname "$0")/.." && pwd)
folder=$(mktemp -d)
trap 'rm -rf "$folder"' EXIT
git init -q "$folder/core"
cd "$folder/core"
git fetch -q --depth=1 https://github.com/themespace-app/core "$(cat "$here/core.txt")"
git checkout -q FETCH_HEAD
# The themes are in a repository of their own.
git submodule -q update --init --depth=1 data
npm ci --silent --no-audit --no-fund
if [ "${1:-}" = --check ]; then
  npm run -s plugin -- zellij "$folder/made/data" >/dev/null
  cd "$folder/made"
  # Says each that differs, and fails if there's one.
  find . -type f | { same=0; while read -r file; do cmp "$file" "$here/$file" || same=1; done; exit $same; }
else
  npm run -s plugin -- zellij "$here/data"
fi
