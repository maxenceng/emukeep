#!/usr/bin/env bash
set -euo pipefail

bin=${1:?usage: smoke-glibc-floor.sh <binary>}
dir=$(cd "$(dirname "$bin")" && pwd)
name=$(basename "$bin")

docker run --rm -v "$dir:/b:ro" "$BULLSEYE_IMAGE" "/b/$name" --version
