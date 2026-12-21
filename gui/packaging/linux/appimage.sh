#!/usr/bin/env bash
#
# Makes the GUI's AppImage for the architecture it runs on, from a finished build:
#
#   gui/packaging/linux/appimage.sh <build folder>
#
# It writes Sharp-Data-Exchange-linux-<arch>.AppImage into the build folder. .github/workflows/release.yml and
# gui/packaging/linux/container.sh run it. Needs Qt 6, patchelf, qt6-wayland, qt6-gtk-platformtheme, qt6ct.
set -euo pipefail

build=$(cd "${1:?usage: appimage.sh <build folder>}" && pwd)
here=$(cd "$(dirname "$0")" && pwd)
arch=$(uname -m)
app=Sharp-Data-Exchange

# The AppImage tools, pinned (the same as Calc-U's .github/workflows/qt-desktop.yml). The runtime is handed over, as
# linuxdeploy would otherwise fetch the latest one each time.
linuxdeploy_tag=1-alpha-20251107-1
plugin_tag=1-alpha-20250213-1
runtime_tag=20251108
case "$arch" in
  x86_64)
    linuxdeploy_sha=c20cd71e3a4e3b80c3483cef793cda3f4e990aca14014d23c544ca3ce1270b4d
    plugin_sha=15106be885c1c48a021198e7e1e9a48ce9d02a86dd0a1848f00bdbf3c1c92724
    runtime_sha=2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d ;;
  aarch64)
    linuxdeploy_sha=620095110d693282b8ebeb244a95b5e911cf8f65f76c88b4b47d16ae6346fcff
    plugin_sha=bf1c24aff6d749b5cf423afad6f15abd4440f81dec1aab95706b25f6667cdcf1
    runtime_sha=00cbdfcf917cc6c0ff6d3347d59e0ca1f7f45a6df1a428a0d6d8a78664d87444 ;;
  *) echo "appimage.sh: no AppImage for $arch" >&2; exit 1 ;;
esac
tools=${XDG_CACHE_HOME:-$HOME/.cache}/sde-appimage-tools
mkdir -p "$tools"
fetch() {  # <url> <file> <sha256>
  if [ -f "$tools/$2" ] && echo "$3  $tools/$2" | sha256sum --check --status; then return; fi
  curl -fsSL --retry 5 --retry-all-errors --retry-delay 5 --connect-timeout 30 -o "$tools/$2.part" "$1"
  echo "$3  $tools/$2.part" | sha256sum --check --quiet
  chmod +x "$tools/$2.part"
  mv "$tools/$2.part" "$tools/$2"
}
github=https://github.com
fetch "$github/linuxdeploy/linuxdeploy/releases/download/$linuxdeploy_tag/linuxdeploy-$arch.AppImage" \
  linuxdeploy.AppImage "$linuxdeploy_sha"
fetch "$github/linuxdeploy/linuxdeploy-plugin-qt/releases/download/$plugin_tag/linuxdeploy-plugin-qt-$arch.AppImage" \
  linuxdeploy-plugin-qt.AppImage "$plugin_sha"
fetch "$github/AppImage/type2-runtime/releases/download/$runtime_tag/runtime-$arch" runtime "$runtime_sha"

export PATH="$tools:$PATH"                       # linuxdeploy looks for its Qt plugin there
export LDAI_RUNTIME_FILE="$tools/runtime"
export LDAI_OUTPUT="$build/$app-linux-$arch.AppImage"
export ARCH="$arch"
export QMAKE=${QMAKE:-/usr/lib/qt6/bin/qmake6}   # Ubuntu's name for it
export APPIMAGE_EXTRACT_AND_RUN=1                # no FUSE on the runners or in a container
# Without the Wayland plugins the application runs blurred through XWayland.
export EXTRA_PLATFORM_PLUGINS="libqwayland-egl.so;libqwayland-generic.so"

cd "$build"
appdir=$build/AppDir
rm -rf "$appdir" "$LDAI_OUTPUT"
cmake --install "$build" --prefix "$appdir/usr"
linuxdeploy.AppImage --appdir="$appdir" --executable="$appdir/usr/bin/$app" --plugin=qt
# What the Qt plugin leaves out: the Wayland shell (no window without it), decorations and EGL; the platform themes,
# which tell Qt the desktop's palette and dialogs; qt6ct's styles.
plugins=$("$QMAKE" -query QT_INSTALL_PLUGINS)
for dir in wayland-shell-integration wayland-decoration-client wayland-graphics-integration-client platformthemes styles; do
  if [ -d "$plugins/$dir" ]; then
    cp -r "$plugins/$dir" "$appdir/usr/plugins/"
    linuxdeploy.AppImage --appdir="$appdir" --deploy-deps-only="$appdir/usr/plugins/$dir"
  else
    echo "appimage.sh: warning: no $dir in $plugins" >&2
  fi
done
# The launch: linuxdeploy's AppRun sources each file of apprun-hooks/. Ours takes the place of the Qt plugin's.
mkdir -p "$appdir/apprun-hooks"
rm -f "$appdir/apprun-hooks/linuxdeploy-plugin-qt-hook.sh"
cp "$here/appimage-hook.sh" "$appdir/apprun-hooks/sde-launch.sh"
linuxdeploy.AppImage --appdir="$appdir" --output=appimage
ls -l "$LDAI_OUTPUT"
