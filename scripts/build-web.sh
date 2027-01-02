#!/usr/bin/env bash
# Makes the pages that are drawn in the browser, which the program holds.
set -euo pipefail
cd "$(dirname "$0")/../web"
# No package may run a program of its own while it is installed.
bun install --frozen-lockfile --ignore-scripts
bun run build
bun run build:new
