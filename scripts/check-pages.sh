#!/usr/bin/env bash
# Refuses a program that holds the pages of web/new, some of which are missing.
set -euo pipefail
program=${1:?expected the program}
[[ -r $program ]] || { echo "There is no such program" >&2; exit 1; }
# What web/new/index.html says of itself.
if LC_ALL=C grep -aqF 'name="akasha-pages" content="new"' "$program"; then
  echo "The program has the feature \`new-pages\`" >&2
  exit 1
fi
