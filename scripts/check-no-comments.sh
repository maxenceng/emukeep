#!/usr/bin/env bash
set -euo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
cd "${1:-$here/..}"

fail() {
    printf 'check-no-comments: %s\n' "$1" >&2
    exit 1
}

command -v python3 >/dev/null || fail 'python3 is not installed, and the check for comments is written in it'

files=() rust=0
while IFS= read -r -d '' file; do
    [[ -f $file && ! -L $file ]] || continue
    files+=("$file")
    [[ $file != *.rs ]] || rust=$((rust + 1))
done < <(git ls-files -z --cached --others --exclude-standard -- . ':(exclude,glob)crates/*/tests/fixtures/**')
wait "$!" || fail "git could not list the files of $PWD, so there is nothing to check"

((rust)) || fail "git lists no Rust file in $PWD, so there is nothing to check"

python3 "$here/check-comments.py" --files "${files[@]/#/./}" ||
    fail 'code carries no comment: put the reason in a name, a test, an ADR, docs/research/ or the ticket'
echo "no comment in ${#files[@]} files"
