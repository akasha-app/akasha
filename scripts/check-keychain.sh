#!/usr/bin/env bash
# Refuses a program with the Gate that is built for tests: it never opens the
# keychain, so whoever installed it would have no way outside.
set -euo pipefail
program=${1:?expected the program}
[[ -r $program ]] || { echo "There is no such program" >&2; exit 1; }
# What that Gate answers instead of opening it.
if LC_ALL=C grep -aqF 'a build for tests has to be given a key' "$program"; then
  echo "The program has the feature \`testing\` of Gate" >&2
  exit 1
fi
