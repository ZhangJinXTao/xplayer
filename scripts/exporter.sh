#!/bin/bash
# Build the private thumbnail/export helper. Playback uses libmpv's own libraries.
set -euo pipefail
cd "$(dirname "$0")/.."
version=9.0.2
source="ffmpeg-$version.tar.xz"
sha=8c3850283eb25fa026482078a04051e0be17347b09ef81a0849bec15a96e002e
mkdir -p target/vendor
export PATH="$PWD/target/tools/bin:$PATH"
pkg=$(command -v pkg-config || command -v pkgconf) || {
    echo "Install pkgconf to build the FFmpeg helper" >&2
    exit 1
}
"$pkg" --exists --print-errors x264 dav1d opus vpx liblzma openssl
xz_prefix=$("$pkg" --variable=prefix liblzma)
# Refresh when the recipe, linked libraries, architecture or compiler changes.
key=$(
    {
        cat "$0"
        uname -m
        clang --version
        "$pkg" --modversion x264 dav1d opus vpx liblzma openssl
        "$pkg" --libs x264 dav1d opus vpx liblzma openssl
    } | shasum -a 256 | cut -d' ' -f1
)
if [[ -x target/exporter/ffmpeg && -f target/exporter/key && $(cat target/exporter/key) == "$key" ]]; then
    exit 0
fi
work=$(mktemp -d target/ffmpeg-build.XXXXXX)
trap 'rm -rf "$work"' EXIT
if [[ ! -f target/vendor/$source ]]; then
    curl --fail --location --retry 2 "https://ffmpeg.org/releases/$source" -o "$work/$source"
    echo "$sha  $work/$source" | shasum -a 256 -c -
    mv "$work/$source" target/vendor/
fi
echo "$sha  target/vendor/$source" | shasum -a 256 -c -
tar -xf "target/vendor/$source" -C "$work"
(
    cd "$work/ffmpeg-$version"
    # Keep TLS, DTLS and encrypted RTMP. Link only the OpenSSL objects used by this CLI.
    ssl=$("$pkg" --variable=libdir openssl)
    mkdir static-ssl
    ln -s "$ssl/libcrypto.a" "$ssl/libssl.a" static-ssl/
    # Keep input decoders/demuxers. Output paths are defined by player.rs and preview.rs.
    ./configure --pkg-config="$pkg" \
        --disable-doc --disable-debug --disable-ffprobe --disable-ffplay \
        --enable-gpl --enable-version3 --enable-pthreads --enable-static --disable-shared \
        --enable-libx264 --enable-libdav1d --enable-libopus --enable-libvpx \
        --disable-libxcb --disable-xlib --disable-sdl2 --enable-lzma --extra-cflags="-I$xz_prefix/include" \
        --enable-videotoolbox --enable-audiotoolbox --enable-openssl --optflags=-O2 \
        --disable-encoders --enable-encoder=libx264,aac,mjpeg,gif \
        --disable-muxers --enable-muxer=mp4,ipod,image2,image2pipe,gif \
        --disable-filters --enable-filter=aresample,scale,crop,pad,fps,tile \
        --extra-ldexeflags=-Wl,-no_exported_symbols \
        --extra-ldflags="-L$PWD/static-ssl -L$xz_prefix/lib -Wl,-dead_strip,-headerpad_max_install_names"
    make -j"${XPLAYER_JOBS:-5}" ffmpeg
)
mkdir -p target/exporter
mv "$work/ffmpeg-$version/ffmpeg" target/exporter/ffmpeg
echo "$key" > target/exporter/key
