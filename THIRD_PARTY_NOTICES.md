# Third-party software and redistribution

[MITNA-1.0](LICENSE) covers the original Xplayer material. It does not change any third-party license. This repository publishes source and build recipes. It does not ship the IINA disk image, media libraries, a compiled app or a test video collection.

## Rust

[Cargo.lock](Cargo.lock) pins the Rust dependency graph. The [Apple Silicon inventory](docs/RUST_DEPENDENCIES.md) lists package versions, registry links and license declarations, including build dependencies. Regenerate it with `python3 scripts/rust_licenses.py` after updating Cargo.lock. An inventory alone does not fulfill binary notice or source obligations.

Direct dependencies include [GPUI](https://crates.io/crates/gpui/0.3.0) and [gpui_platform](https://crates.io/crates/gpui_platform/0.3.0) under Apache-2.0, plus serde, serde_json, async-channel, futures, url and raw-window-handle under the alternatives recorded in the inventory.

## Playback, export and packaging

| Component | How Xplayer uses it | Upstream terms |
| --- | --- | --- |
| IINA 1.5.2 | Local source for the playback libraries extracted by [deps.sh](scripts/deps.sh). The IINA app itself is not bundled | [Release](https://github.com/iina/iina/releases/tag/v1.5.2) · [License](https://github.com/iina/iina/blob/master/LICENSE) |
| libmpv | Dynamically linked by the player | [mpv copyright and build options](https://github.com/mpv-player/mpv/blob/master/Copyright) |
| FFmpeg playback libraries | Used by libmpv. The reference libavcodec, libavformat and libavfilter builds report GPL v2 or later | [FFmpeg licensing](https://ffmpeg.org/legal.html) |
| FFmpeg 9.0.2 helper | Separate local process for previews and exports. [Build flags](scripts/exporter.sh) include GPL and version 3, libx264 and OpenSSL | [FFmpeg license notes](https://github.com/FFmpeg/FFmpeg/blob/master/LICENSE.md) · [x264](https://www.videolan.org/developers/x264.html) · [OpenSSL](https://openssl-library.org/source/license/) |
| Other helper libraries | AV1, VP8/9, Opus and compressed inputs | [dav1d](https://code.videolan.org/videolan/dav1d) · [libvpx](https://chromium.googlesource.com/webm/libvpx/) · [Opus](https://opus-codec.org/license/) · [XZ](https://tukaani.org/xz/) |
| dmgbuild, ds_store, mac_alias | Python tooling used to create local disk images | [dmgbuild](https://github.com/dmgbuild/dmgbuild) · [ds_store](https://github.com/dmgbuild/ds_store) · [mac_alias](https://github.com/dmgbuild/mac_alias) |

## Distribution boundary

The local playback stack contains GPL components. The additional exclusions in MITNA raise a compatibility issue for distributing a combined player. Do not assume dynamic linking or a separate notices file resolves it. No public binary is offered here.

Before distributing a build, review its entire dependency graph, exact source revisions, configure flags and linking relationships. Resolve incompatible terms, provide the required license texts, notices and corresponding source as applicable, and verify the actual artifact. See the [release checklist](docs/RELEASING.md).

The license template comes from [MITNA-1.0 at the pinned upstream revision](https://github.com/Learnmore-smart/mitna/blob/8aa90e8bf7b7dfa25a3311cc9b0eb29ea1aeee5c/LICENSE). The copyright line identifies Xplayer contributors.
