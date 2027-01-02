# Run `nix develop` (or use direnv) first so every tool is on PATH.

set shell := ["bash", "-euo", "pipefail", "-c"]

# List the recipes.
default:
    @just --list

# Format every source.
fmt:
    cargo fmt --all
    nix fmt flake.nix nix/bun-modules.nix
    cd web && bun run format

# Check formatting without changing files.
fmt-check:
    cargo fmt --all --check

# Make the pages drawn in the browser, which the program holds. Needed once
# before `cargo` is called by hand, and after a change below web/.
web:
    bash scripts/build-web.sh

# Lint with every warning as an error.
lint: web
    cd web && bun run lint && bun run check
    cargo clippy --workspace --all-targets -- -D warnings
    cargo clippy --all-targets --features new-pages -- -D warnings

# Run the tests.
test: web
    cd web && bun test
    cargo test --workspace
    cargo test --features new-pages --lib web::
    cargo test --features new-pages --test release

# Apply the real confinement and run an agent in it. It cannot run inside
# another sandbox, and it starts programs that try to get out: use a
# disposable machine or CI.
confinement: web
    cargo test --test confinement --test serve -- --ignored

# Stamp a copy of the manifests the way a release does, so a placeholder the
# release workflow would no longer find fails here, on every OS.
stamp-check:
    tmp=$(mktemp -d) && cp Cargo.toml Cargo.lock "$tmp" && perl scripts/stamp-version.pl 0.0.0-ci "$tmp"

# Build a release archive the way a release does, and try it. Never upload
# it: it uses the toolchain and libraries of the development shell.
package:
    bash scripts/package.sh v0.0.0-ci

# Build everything for macOS and pack its release archive without a Mac. Run it
# in `nix develop .#cross`. It starts nothing: the tests for macOS are run by
# `just ci` on a Mac.
darwin: web
    cargo zigbuild --locked --workspace --all-targets --target aarch64-apple-darwin
    bash scripts/package.sh v0.0.0-ci aarch64-apple-darwin

# Everything CI runs.
ci: fmt-check lint test stamp-check package
