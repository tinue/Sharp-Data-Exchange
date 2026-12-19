#!/bin/sh
# Pins cuasm to the build of the release TAG: both crates' git dependency on Calc-U-Asm (`rev`, with
# TAG as a comment) and Cargo.lock. ReleaseIt's `release pin cuasm` runs it (release.yaml, pins).
#
# The commit is what counts. TAG is the final one from the start: a pre-release is under the tag
# FROM (vX.Y.Z-pre) until it is released, and the pin is right before and after that.
#
# Verifies before it writes, and after:
# - Calc-U-Asm has FROM, at COMMIT when given (the tag's commit on GitHub);
# - Cargo.lock then names exactly that commit, and the workspace builds.
#
# Usage: tools/pin-cuasm.sh TAG [COMMIT [FROM]]     FROM: default TAG
#        tools/pin-cuasm.sh --local PATH
#
# --local points the builds at the Calc-U-Asm checkout PATH instead, for trying a cuasm change
# before its release (ReleaseIt's `release train --local`, release.yaml's `local`): it writes
# target/train-local/cuasm-patch.toml, a cargo `[patch]` of Calc-U-Asm's cuasm with PATH/crates/cuasm,
# which tools/build-local.sh and Calc-U's tools/sharpdx/refresh.sh --local pass to cargo
# (`--config`). The pin, the manifests and Cargo.lock stay as they are.
set -eu

repo=https://github.com/tinue/Calc-U-Asm

if [ "${1:-}" = --local ]; then
    path=${2:?usage: tools/pin-cuasm.sh --local PATH}
    [ -f "$path/crates/cuasm/Cargo.toml" ] || { echo "pin-cuasm: no Calc-U-Asm checkout at $path" >&2; exit 1; }
    path=$(cd "$path" && pwd)
    cd "$(git rev-parse --show-toplevel)"
    mkdir -p target/train-local
    printf '[patch."%s"]\ncuasm = { path = "%s/crates/cuasm" }\n' "$repo" "$path" \
        > target/train-local/cuasm-patch.toml
    echo "pin-cuasm: local builds use the cuasm of $path (target/train-local/cuasm-patch.toml)"
    exit 0
fi

tag=${1:?usage: tools/pin-cuasm.sh TAG [COMMIT [FROM]]}
commit=${2:-}
from=${3:-$tag}
cd "$(git rev-parse --show-toplevel)"
fail() { echo "pin-cuasm: $*" >&2; exit 1; }

grep -q "^\[patch\.\"$repo\"\]" Cargo.toml &&
    fail "Cargo.toml patches cuasm to a local path; remove the [patch] first"

refs=$(git ls-remote "$repo.git" "refs/tags/$from" "refs/tags/$from^{}")
have=$(printf '%s\n' "$refs" | awk -v t="refs/tags/$from^{}" '$2 == t { print $1 }')
[ -n "$have" ] || have=$(printf '%s\n' "$refs" | awk -v t="refs/tags/$from" '$2 == t { print $1 }')
[ -n "$have" ] || fail "Calc-U-Asm has no tag $from"
[ -z "$commit" ] || [ "$have" = "$commit" ] || fail "Calc-U-Asm's $from is $have, not $commit"

for f in crates/sharpdx-io/Cargo.toml crates/sharpdx-ffi/Cargo.toml; do
    n=$(grep -Ec "\"$repo\", (tag|rev) = \"" "$f" || true)
    [ "$n" = 1 ] || fail "$f: expected one cuasm line on $repo, found $n"
    sed -i.bak -E "s|(\"$repo\", )(tag\|rev) = \"[^\"]+\"([^}]*}).*|\1rev = \"$have\"\3 # $tag|" "$f" && rm "$f.bak"
    grep -q "\"$repo\", rev = \"$have\".* # $tag\$" "$f" || fail "$f: the cuasm line did not take"
done
# A Cargo.lock committed during a local build names cuasm without its source, and `cargo update -p`
# then finds no such package: let cargo resolve the manifests first.
cargo metadata --format-version 1 --quiet >/dev/null
cargo update -p cuasm --quiet

want="git+$repo?rev=$have#$have"
got=$(grep -o "git+$repo?[^\"]*" Cargo.lock | sort -u)
[ "$got" = "$want" ] || fail "Cargo.lock names $got, not $want"
cargo check --workspace --all-features --quiet
echo "pin-cuasm: cuasm $tag ($have)"
