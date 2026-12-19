#!/bin/sh
# Makes the icons of all platforms from the one drawing, macos/AppIcon.icon (Apple's Icon
# Composer; its picture is Assets/exchange.svg). Run by hand on a Mac with Xcode 26 and
# ImageMagick after a change of the drawing; the results are committed, as CI can't make them.
set -eu
cd "$(dirname "$0")"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
# Assets.car for macOS 26 and later, AppIcon.icns for older ones
xcrun actool macos/AppIcon.icon --compile "$tmp" --app-icon AppIcon --platform macosx \
  --minimum-deployment-target 15.8 --output-partial-info-plist "$tmp/partial.plist" \
  --output-format human-readable-text --errors --warnings
cp "$tmp/Assets.car" "$tmp/AppIcon.icns" macos/
# Windows and Linux: the same drawing on a rounded square of its own, without Apple's margin
{
  echo '<svg xmlns="http://www.w3.org/2000/svg" width="1024" height="1024" viewBox="0 0 1024 1024">'
  echo '<rect x="16" y="16" width="992" height="992" rx="200" fill="#2c2720"/>'
  echo '<g transform="translate(72 72) scale(.859)">'
  sed -e '/^<svg/d' -e '/^<\/svg/d' macos/AppIcon.icon/Assets/exchange.svg
  echo '</g></svg>'
} > "$tmp/icon.svg"
for n in 16 24 32 48 64 128 256; do rsvg-convert -w $n -h $n "$tmp/icon.svg" -o "$tmp/$n.png"; done
magick "$tmp/16.png" "$tmp/24.png" "$tmp/32.png" "$tmp/48.png" "$tmp/64.png" "$tmp/128.png" "$tmp/256.png" \
  windows/sharp-data-exchange.ico
cp "$tmp/256.png" linux/sharp-data-exchange.png
