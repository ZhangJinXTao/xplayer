#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
if [[ $# -gt 1 || (${1:-} != "" && $1 != --zip) ]]; then
    echo "Usage: bash scripts/package.sh [--zip]" >&2
    exit 2
fi
export PYTHONPATH="$PWD/target/dmg-tools${PYTHONPATH:+:$PYTHONPATH}"
python3 -c 'import dmgbuild' || {
    echo "Install the DMG build dependencies listed in README.md" >&2
    exit 1
}
test -f target/Frameworks/libmpv.2.dylib || bash scripts/deps.sh
bash scripts/exporter.sh
MACOSX_DEPLOYMENT_TARGET=14.0 cargo build --release --locked

# A fresh bundle can't pick up obsolete libraries from an earlier release.
mkdir -p dist target/Xplayer.iconset
stage=$(mktemp -d "$PWD/dist/.package.XXXXXX")
app="$stage/Xplayer.app"
mount="$stage/check"
mounted=false
cleanup() {
    if $mounted; then
        hdiutil detach "$mount" || return 1
    fi
    if [[ -d "$stage/previous.app" && ! -e dist/Xplayer.app ]]; then
        mv "$stage/previous.app" dist/Xplayer.app
    fi
    rm -rf "$stage"
}
trap cleanup EXIT
mkdir -p "$app/Contents/"{MacOS,Frameworks,Resources} "$mount"
arch=$(uname -m)
for src in target/Frameworks/*.dylib; do
    lib="$app/Contents/Frameworks/$(basename "$src")"
    if [[ $(lipo -archs "$src") == "$arch" ]]; then
        cp -p "$src" "$lib"
    else
        lipo -thin "$arch" "$src" -output "$lib"
    fi
    # Remove local symbols only. Keep exported names and machine instructions.
    strip -x "$lib"
    codesign --force -s - "$lib"
done
strip -x -o "$app/Contents/MacOS/Xplayer" target/release/xplayer
swift -module-cache-path "$PWD/target/SwiftModuleCache" scripts/icon.swift
python3 scripts/bundle.py "$app/Contents"
codesign --force --sign - "$app"
codesign --verify --strict --deep "$app"

name="Xplayer-macOS-$arch"
image="$stage/$name.dmg"
swift -module-cache-path "$PWD/target/SwiftModuleCache" scripts/installer.swift "$stage"
python3 scripts/dmg.py "$app" "$image"
hdiutil verify -quiet "$image"
hdiutil attach -quiet -readonly -nobrowse -noautoopen -mountpoint "$mount" "$image"
mounted=true
test "$(readlink "$mount/Applications")" = /Applications
diff -qr "$app" "$mount/Xplayer.app"
python3 scripts/audit.py "$mount/Xplayer.app"
hdiutil detach -quiet "$mount"
mounted=false

if [[ ${1:-} == --zip ]]; then
    ditto -c -k --keepParent "$app" "$stage/$name.zip"
    mv "$stage/$name.zip" dist/
fi
if [[ -d dist/Xplayer.app ]]; then
    mv dist/Xplayer.app "$stage/previous.app"
fi
mv "$app" dist/
mv "$image" dist/
stat -f '%N (%z bytes)' "dist/$name.dmg"
