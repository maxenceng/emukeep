#!/usr/bin/env bash
# Usage: smoke-glibc-floor.sh <binary>
# Runs <binary> --version on debian:bullseye (glibc 2.31). A binary that needs a newer glibc
# symbol fails to start there. Tests the binary passed in, never one installed on the machine.
set -euo pipefail

bin=${1:?usage: smoke-glibc-floor.sh <binary>}
dir=$(cd "$(dirname "$bin")" && pwd)
name=$(basename "$bin")

docker run --rm -v "$dir:/b:ro" "$BULLSEYE_IMAGE" "/b/$name" --version
