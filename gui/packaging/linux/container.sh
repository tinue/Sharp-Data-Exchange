#!/bin/sh
# Tries on a Mac what the gui-linux job of .github/workflows/release.yml does, in Podman and for aarch64: builds the
# GUI on Ubuntu 24.04, runs its tests, makes the AppImage, starts it on a virtual screen and takes a picture of it.
#
#   gui/packaging/linux/container.sh        into build/linux/: the AppImage and window.png
#
# The Podman machine is Calc-U's (its ci/linux/run.sh says how to create it); start it before and stop it after:
#   podman machine start calcu
# The checkout is copied into the volume sde-gui, where the build stays for the next run. With the cuasm checkout of
# `tools/pin-cuasm.sh --local`, when there is one.
set -eu
repo=$(cd "$(dirname "$0")/../../.." && pwd)
machine=${CALCU_PODMAN_MACHINE:-calcu}
pm() { podman --connection "$machine" "$@"; }
image=localhost/sde-gui:$(shasum -a 256 "$repo/gui/packaging/linux/Containerfile" | cut -c1-12)
pm image exists "$image" || pm build -t "$image" - < "$repo/gui/packaging/linux/Containerfile"

cuasm=""
patch=$repo/target/train-local/cuasm-patch.toml
# The path in the patch is the Mac's, so the checkout gets the same one in the container.
[ ! -f "$patch" ] || cuasm=$(sed -n 's/^cuasm = { path = "\(.*\)\/crates\/cuasm" }/\1/p' "$patch")
mkdir -p "$repo/build/linux"
# label=disable: SELinux in the Podman machine would keep the next container from reading the volume.
pm run --rm --security-opt label=disable -v "$repo":/src:ro -v "$repo/build/linux":/out -v sde-gui:/work \
  ${cuasm:+-v "$cuasm:$cuasm:ro"} "$image" bash -euo pipefail -c '
    # By content, and with the time of the copy: an older file that differs must count as changed.
    rsync -a --no-times --checksum --delete --exclude=/target --exclude=/build --exclude=/cache --exclude=node_modules /src/ /work/
    mkdir -p target/train-local
    rm -f target/train-local/*
    [ ! -f /src/target/train-local/cuasm-patch.toml ] || cp /src/target/train-local/cuasm-patch.toml target/train-local/
    git config --global --add safe.directory "*"
    export CARGO_HOME=/work/cache/cargo XDG_CACHE_HOME=/work/cache
    cargo fetch --quiet
    cmake -S gui -B build/gui -G Ninja -DCMAKE_BUILD_TYPE=Release
    cmake --build build/gui
    ctest --test-dir build/gui -j 4 --output-on-failure
    gui/packaging/linux/appimage.sh build/gui
    cp build/gui/*.AppImage /out/
    # Started as a user would, with a home of its own
    Xvfb :7 -screen 0 1440x900x24 >/dev/null 2>&1 & 
    sleep 1
    export DISPLAY=:7 HOME=$(mktemp -d) APPIMAGE_EXTRACT_AND_RUN=1
    build/gui/*.AppImage & app=$!
    for i in $(seq 20); do
      sleep 1
      if xwininfo -root -tree | grep -q "Sharp-Data-Exchange\""; then break; fi
    done
    sleep 2
    kill -0 $app
    xwininfo -root -tree | grep "Sharp-Data-Exchange"
    import -window root /out/window.png
  '
