#!/usr/bin/env bash
# Run after packaging so the build never receives signing credentials.
#
# macOS keeps what the person allowed the binary, such as a folder, only while
# every build is signed by the same certificate, so each release is signed by
# the one Akasha's components share rather than ad hoc by the linker. The
# keychain asks again after an update all the same: for a certificate that is
# not Apple's it remembers the one build.
set -euo pipefail
umask 077
archive=${1:?expected one macOS archive}
[[ $# == 1 && $archive == *-aarch64-apple-darwin.tar.gz ]]
work=$(mktemp -d)
keychain=$work/release.keychain-db
cleanup() {
  if [[ -f $keychain ]]; then security delete-keychain "$keychain" || true; fi
  rm -rf "$work"
}
trap cleanup EXIT

if [[ -n ${MACOS_SIGNING_IDENTITY:-} && -z ${GITHUB_ACTIONS:-} ]]; then
  identity=$MACOS_SIGNING_IDENTITY
else
  identity=$(bash scripts/import-identity-macos.sh "$keychain")
  unset MACOS_SIGNING_P12 MACOS_SIGNING_PASSWORD
  # codesign needs the identity on the user search list even with --keychain.
  keychains=("$keychain")
  while IFS='"' read -r _ path _; do
    [[ -z $path || $path == "$keychain" ]] || keychains+=("$path")
  done < <(security list-keychains -d user)
  security list-keychains -d user -s "${keychains[@]}"
fi
[[ $identity =~ ^[A-Fa-f0-9]{40}$ ]] || { echo "Expected a signing identity hash" >&2; exit 1; }

name=$(basename "$archive" .tar.gz)
tar -xzf "$archive" -C "$work"
binary=$work/$name/akasha
codesign --force --timestamp=none --options runtime --identifier app.akasha.akasha --sign "$identity" "$binary"
COPYFILE_DISABLE=1 tar -czf "$work/signed.tar.gz" -C "$work" "$name"
mkdir "$work/check"
tar -xzf "$work/signed.tar.gz" -C "$work/check"
codesign --verify --strict -R="identifier \"app.akasha.akasha\" and certificate leaf = H\"$identity\"" "$work/check/$name/akasha"
signature=$(codesign --display --verbose=2 "$work/check/$name/akasha" 2>&1)
[[ $signature =~ flags=0x[0-9a-f]+\([^\)]*runtime ]] || { echo "Expected the hardened runtime" >&2; exit 1; }
mv "$work/signed.tar.gz" "$archive"
