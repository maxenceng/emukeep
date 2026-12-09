#!/usr/bin/env bash
# Fails when rust-toolchain.toml and workspace rust-version name different Rust versions.
set -euo pipefail
cd "$(dirname "$0")/.."

toolchain=$(sed -n 's/^channel *= *"\(.*\)"/\1/p' rust-toolchain.toml)
msrv=$(sed -n 's/^rust-version *= *"\(.*\)"/\1/p' Cargo.toml)

if ! [[ "$toolchain" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
  echo "rust-toolchain.toml channel '$toolchain' is not an exact x.y.z version" >&2
  exit 1
fi
if [[ "$toolchain" != "$msrv" ]]; then
  echo "rust-toolchain.toml pins $toolchain but Cargo.toml rust-version is '$msrv'" >&2
  exit 1
fi
