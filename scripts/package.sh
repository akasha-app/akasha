#!/usr/bin/env bash
# Builds the release archive of this machine's target, or of the one given,
# and checks the copy it packed.
set -euo pipefail
umask 022
tag=${1:?expected a vX.Y.Z tag}
host=$(rustc -vV | awk '/^host:/ {print $2}')
target=${2:-$host}
[[ $tag == v* ]] || { echo "Expected a v-prefixed tag" >&2; exit 1; }
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
bash scripts/build-web.sh
# The binary embeds the skills, the configuration examples under docs/ and the
# pages drawn in the browser.
cp -R Cargo.toml Cargo.lock build.rs crates src skills docs "$work/"
mkdir "$work/web"
cp -R web/dist "$work/web/"
perl scripts/stamp-version.pl "${tag#v}" "$work"

name=akasha-$tag-$target
build=(build)
out=target/release
if [[ $target != "$host" ]]; then
  build=(zigbuild --target "$target")
  out=target/$target/release
fi
cargo "${build[@]}" --release --locked --bin akasha \
  --manifest-path "$work/Cargo.toml" --target-dir "$PWD/target"
bash scripts/check-keychain.sh "$out/akasha"
bash scripts/check-pages.sh "$out/akasha"
dir=$work/$name
mkdir -p "$dir" dist
cp "$out/akasha" LICENSE README.md "$dir/"
cp -R skills docs "$dir/"
# Nothing starts a cross-built binary here, so see at least that it links only
# what every Mac has, not a library of the shell it was built in, and that it
# starts on every version of macOS a natively built one does: cargo-zigbuild
# before 0.24 ignores MACOSX_DEPLOYMENT_TARGET.
if [[ $target != "$host" ]]; then
  deps=$(llvm-otool -L "$dir/akasha" | tail -n +2)
  if grep -Ev '^[[:space:]]+(/usr/lib|/System/Library)/' <<<"$deps"; then
    echo "Unexpected library outside macOS" >&2
    exit 1
  fi
  minos=$(llvm-otool -l "$dir/akasha" | awk '$1 == "minos" {print $2}')
  if [[ $minos != "$MACOSX_DEPLOYMENT_TARGET" ]]; then
    echo "Expected macOS $MACOSX_DEPLOYMENT_TARGET as the oldest, not $minos" >&2
    exit 1
  fi
fi
archive=dist/$name.tar.gz
COPYFILE_DISABLE=1 tar -czf "$archive" -C "$work" "$name"

# A machine of another kind cannot start it: scripts/check-package.sh has to run
# on one that can before the archive is published.
if [[ $target == "$host" ]]; then
  bash scripts/check-package.sh "$archive" "$tag"
fi
