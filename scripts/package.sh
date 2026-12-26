#!/usr/bin/env bash
# Builds the release archive of this machine's target and checks the copy it
# packed, so a release never carries a binary that was not started once.
set -euo pipefail
umask 022
tag=${1:?expected a vX.Y.Z tag}
[[ $tag == v* ]] || { echo "Expected a v-prefixed tag" >&2; exit 1; }
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
# The binary embeds the skills and the configuration examples under docs/.
cp -R Cargo.toml Cargo.lock src skills docs "$work/"
perl scripts/stamp-version.pl "${tag#v}" "$work"

target=$(rustc -vV | awk '/^host:/ {print $2}')
name=akasha-$tag-$target
cargo build --release --locked --bin akasha \
  --manifest-path "$work/Cargo.toml" --target-dir "$PWD/target"
dir=$work/$name
mkdir -p "$dir" dist
cp target/release/akasha LICENSE README.md "$dir/"
cp -R skills docs "$dir/"
archive=dist/$name.tar.gz
COPYFILE_DISABLE=1 tar -czf "$archive" -C "$work" "$name"

mkdir "$work/check"
tar -xzf "$archive" -C "$work/check"
cd "$work/check/$name"
export AKASHA_DIR="$work/data"
test "$(./akasha --version)" = "akasha ${tag#v}"
./akasha install skills "$work/skills-check"
for name in akasha akasha-task; do
  cmp "skills/$name/SKILL.md" "$work/skills-check/$name/SKILL.md"
done
