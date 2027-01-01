#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

tag=${1:?usage: check-release-version.sh <tag>}
if ! [[ "$tag" =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
  echo "tag $tag is not vX.Y.Z; pre-release tags are not published" >&2
  exit 1
fi
cargo_version=$(cargo metadata --no-deps --format-version 1 \
  | jq -re '.packages[] | select(.name == "emukeep") | .version')

if [[ "${tag#v}" != "$cargo_version" || "$tag" != "v$cargo_version" ]]; then
  echo "tag $tag does not match the Cargo.toml version $cargo_version" >&2
  exit 1
fi
