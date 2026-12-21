#!/bin/sh
# Runs a cargo command against the cuasm checkout that `tools/pin-cuasm.sh --local` named, for
# trying a cuasm change before its release (ReleaseIt's `release train --local`, release.yaml's
# `local_build`; Calc-U's tools/sharpdx/refresh.sh --local). Without that patch file: against the
# pinned cuasm.
#
# The patch needs Cargo.lock to name the checkout's cuasm (`cargo update -p cuasm`, offline); the
# committed Cargo.lock is put back afterwards, so the checkout is as it was. Never for a release:
# the release builds don't read the patch.
#
# Usage: tools/build-local.sh                      cargo build --release --workspace
#        tools/build-local.sh CARGO-ARGS…          e.g. build --release -p sharpdx-ffi --features asm
set -eu
cd "$(git rev-parse --show-toplevel)"
patch=target/train-local/cuasm-patch.toml
[ $# -gt 0 ] || set -- build --release --workspace
if [ ! -f "$patch" ]; then
    echo "build-local: cuasm as pinned (no $patch)"
    exec cargo "$@"
fi
cp Cargo.lock target/train-local/Cargo.lock.saved
trap 'cp target/train-local/Cargo.lock.saved Cargo.lock' EXIT
echo "build-local: cuasm from $(sed -n 's/^cuasm = { path = "\(.*\)\/crates\/cuasm" }/\1/p' "$patch")"
cargo update --quiet --offline --config "$patch" -p cuasm
command=$1; shift
cargo "$command" --config "$patch" "$@"   # before a `--` of the arguments
