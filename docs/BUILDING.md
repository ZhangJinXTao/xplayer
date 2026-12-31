# Building Xplayer

[Home](../README.md) · [中文使用指南](USER_GUIDE.zh-CN.md) · [Tests](TESTING.md)

## Development build

The supported development target is Apple Silicon macOS. The main binary targets macOS 14. Linked libraries can have higher deployment targets. In particular the reference build's FFmpeg dependencies target macOS 27. Check your own build before assuming compatibility with an older release.

Install Xcode command line tools, rustup and Python 3.11 or newer. Run these commands from the repository root. Rustup uses the toolchain in [rust-toolchain.toml](../rust-toolchain.toml).

```sh
bash scripts/deps.sh
cargo fetch --locked
bash scripts/check.sh
MACOSX_DEPLOYMENT_TARGET=14.0 cargo build --release --locked
```

The dependency script verifies the SHA-256 of the IINA 1.5.2 image, mounts it without opening Finder and copies its playback libraries into `target/Frameworks/`. It reuses `target/vendor/media.dmg` on later runs. To work offline, populate that file and the Cargo cache first, then use `CARGO_NET_OFFLINE=true`. Use Cargo's default target directory so the executable can find the adjacent libraries.

Start a separate development profile with the following command. It opens a real player window.

```sh
XPLAYER_DATA="$PWD/target/dev-profile" ./target/release/xplayer
```

For previews and export, the executable looks for an adjacent `ffmpeg`, then checks the Homebrew locations and finally `PATH`. A development build can use a local FFmpeg installation.

## Build a local app and DMG

Review [third-party licensing](../THIRD_PARTY_NOTICES.md) before redistribution. Use Homebrew for the native build dependencies. The Python packages stay in the build directory.

```sh
brew install pkgconf x264 dav1d opus libvpx xz openssl
python3 -m pip install --target target/dmg-tools dmgbuild==2.0.0 ds-store==1.3.4 mac-alias==2.2.4
bash scripts/package.sh
python3 scripts/audit.py dist/Xplayer.app
```

[exporter.sh](../scripts/exporter.sh) downloads FFmpeg 9.0.2 and checks its digest. For an offline build, put the source archive in `target/vendor/ffmpeg-9.0.2.tar.xz`. Use `XPLAYER_JOBS=2 bash scripts/package.sh` to limit FFmpeg compilation. The cached exporter is keyed on the build recipe, architecture, compiler and linked packages.

The packaging script builds in a fresh directory, removes local symbols, signs the app ad hoc and checks the read-only image before copying it to `dist/`. It leaves installed applications and file associations alone.

| Output | Purpose |
| --- | --- |
| `dist/Xplayer.app` | Local application bundle |
| `dist/Xplayer-macOS-arm64.dmg` | Local drag-to-install image |
| `dist/Xplayer-macOS-arm64.zip` | Additional archive when passing `--zip` |

To install your build, open the disk image, drag Xplayer to Applications, then eject the image. The local signature does not establish publisher identity or Apple notarization.

## 中文速查

在项目根目录依次准备播放库、下载 Rust 依赖、运行检查并构建。开发版可用 `XPLAYER_DATA` 隔离个人设置。生成 DMG 还要准备上表之前列出的 Homebrew 和 Python 依赖。脚本会自动校验、签名和挂载检查，不会替你安装。遇到黑屏、找不到动态库或导出失败，请看[故障排查](TROUBLESHOOTING.md)。
