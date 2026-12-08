#!/bin/sh
# Pins cuasm to the release TAG: both crates' dependency on the SHA-1 mirror
# (Calc-U-Asm is a SHA-256 repository, which cargo cannot fetch) and Cargo.lock.
# ReleaseIt's `release pin cuasm` runs it (release.yaml, pins).
#
# Verifies before it writes, and after:
# - the Calc-U-Asm checkout ($CUASM_DIR) has TAG at COMMIT (its SHA-256 commit, when given);
# - the mirror's TAG has the same files as Calc-U-Asm's (tools/sha1-mirror.sh --verify);
# - Cargo.lock then names exactly the mirror's commit for TAG, and the workspace builds.
#
# Usage: tools/pin-cuasm.sh TAG [COMMIT]
set -eu

tag=${1:?usage: tools/pin-cuasm.sh TAG [COMMIT]}
commit=${2:-}
cd "$(git rev-parse --show-toplevel)"
cuasm=${CUASM_DIR:-../../../calc-u/Calc-U-Asm}
mirror=https://github.com/tinue/Calc-U-Asm-sha1
fail() { echo "pin-cuasm: $*" >&2; exit 1; }

grep -q '^\[patch\."https://github.com/tinue/Calc-U-Asm-sha1"\]' Cargo.toml &&
    fail "Cargo.toml patches cuasm to a local path; remove the [patch] first"
[ -x "$cuasm/tools/sha1-mirror.sh" ] || fail "no Calc-U-Asm checkout at $cuasm (set CUASM_DIR)"

if [ -n "$commit" ]; then
    git -C "$cuasm" fetch -q --force origin "refs/tags/$tag:refs/tags/$tag" || fail "Calc-U-Asm has no tag $tag"
    have=$(git -C "$cuasm" rev-parse "$tag^{commit}")
    [ "$have" = "$commit" ] || fail "Calc-U-Asm's $tag is $have, not $commit"
fi
out=$("$cuasm/tools/sha1-mirror.sh" --verify "$tag") || fail "the SHA-1 mirror does not have $tag as Calc-U-Asm has it"
sha1=$(printf '%s\n' "$out" | tail -n 1)

for f in crates/sde/Cargo.toml crates/sharpdx-ffi/Cargo.toml; do
    n=$(grep -c "\"$mirror\", tag = \"" "$f" || true)
    [ "$n" = 1 ] || fail "$f: expected one cuasm line on the mirror, found $n"
    sed -i.bak -E "s|(\"$mirror\", tag = \")[^\"]+\"|\1$tag\"|" "$f" && rm "$f.bak"
done
cargo update -p cuasm --quiet

want="git+$mirror?tag=$tag#$sha1"
got=$(grep -o "git+$mirror?tag=[^\"]*" Cargo.lock | sort -u)
[ "$got" = "$want" ] || fail "Cargo.lock names $got, not $want"
cargo check --workspace --all-features --quiet
echo "pin-cuasm: cuasm $tag (mirror commit $sha1)"
