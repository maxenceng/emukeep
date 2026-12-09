#!/usr/bin/env bash
# Usage: check-release-version.sh <tag>
# Fails unless the tag (vX.Y.Z) minus the leading v equals the Cargo.toml workspace version.
set -euo pipefail
cd "$(dirname "$0")/.."

tag=${1:?usage: check-release-version.sh <tag>}
cargo_version=$(cargo metadata --no-deps --format-version 1 \
  | jq -re '.packages[] | select(.name == "emukeep") | .version')

if [[ "${tag#v}" != "$cargo_version" || "$tag" != "v$cargo_version" ]]; then
  echo "tag $tag does not match the Cargo.toml version $cargo_version" >&2
  exit 1
fi
