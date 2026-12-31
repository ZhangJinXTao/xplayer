#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p target/vendor/mnt target/Frameworks
image=target/vendor/media.dmg
if [ ! -s "$image" ]; then
  curl --fail --location --retry 2 https://github.com/iina/iina/releases/download/v1.5.2/IINA.v1.5.2.dmg -o "$image.part"
  mv "$image.part" "$image"
fi
echo "59f72c0ce3d70f929ced4e4343124705db55fb2aa1acf46d7c8dd1e5b7134b17  $image" | shasum -a 256 -c -
mount="$PWD/target/vendor/mnt"
hdiutil attach -nobrowse -readonly -noautoopen -mountpoint "$mount" "$image"
trap 'hdiutil detach "$mount"' EXIT
cp -p "$mount"/IINA.app/Contents/Frameworks/*.dylib target/Frameworks/
