#!/usr/bin/env bash
# Starts the binary of a packed archive, so a release never carries one that
# was not started once.
set -euo pipefail
archive=${1:?expected an archive built for this machine}
tag=${2:?expected the vX.Y.Z tag it was built for}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
tar -xzf "$archive" -C "$work"
cd "$work/$(basename "$archive" .tar.gz)"
export AKASHA_DIR="$work/data"
test "$(./akasha --version)" = "akasha ${tag#v}"
./akasha install skills "$work/skills-check"
for name in akasha akasha-task; do
  cmp "skills/$name/SKILL.md" "$work/skills-check/$name/SKILL.md"
done
