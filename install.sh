#!/usr/bin/env bash
# macOS-only: builds the release binary and installs it to ~/.local/bin, where
# `release` installs the signed one (roughly the equivalent of `mvn install`).
set -euo pipefail

if [[ "$(uname -s)" != "Darwin" ]]; then
    echo "install.sh is macOS-only." >&2
    exit 1
fi

script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$script_dir"

cargo build --release -p sde

install_dir="$HOME/.local/bin"
mkdir -p "$install_dir"
cp "target/release/sde" "$install_dir/sde"

echo "Installed $install_dir/sde"
