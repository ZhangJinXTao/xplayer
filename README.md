<p align="center"><img src="docs/assets/xplayer.png" alt="Xplayer" width="112"></p>

# Xplayer

**A macOS video player for watching several videos side by side.** Open a new window on a second display, or add a video to the current window and drag it into position. Each pane keeps its own playback position, speed and audio settings.

[简体中文](README.zh-CN.md) · [Documentation](docs/README.md) · [Build](docs/BUILDING.md) · [User guide](docs/USER_GUIDE.md) · [Contribute](CONTRIBUTING.md) · [MITNA-1.0](LICENSE)

**0.7.0 · Apple Silicon · Source available**
The interface is in Simplified Chinese. This repository distributes source code only. Windows and Intel Macs have not been validated.

## Choose how to watch

| To… | Use… |
| --- | --- |
| Put a video on a second display | **⌘N** for a separate window, or right-click a playing video and choose **复制到新窗口** |
| Compare videos in one window | **⇧⌘N** to add panes. Select automatic, side-by-side, primary, grid or free layout |
| Control one video | Click to select a pane. Click it again or press **Space** to pause or resume |
| Control the whole window | **Shift + Space** to pause or resume all panes. Use the bottom speaker icon for audio |
| Pick up where you left off | **F6** for recent items, saved playlists and episode sorting |

In fullscreen, move the pointer to reveal controls or to the right edge for the playlist. The controls float over the video. For a source with a different aspect ratio, use **视频 → 画面尺寸 → 适应窗口** to keep every edge visible.

## Run from source

Use an Apple Silicon Mac with Xcode command line tools and Rust installed via rustup. The first command below downloads and verifies an IINA disk image to extract playback libraries. See the [build guide](docs/BUILDING.md) for the pinned versions, full export support and local DMG packaging.

```sh
git clone https://github.com/ZhangJinXTao/xplayer.git
cd xplayer
bash scripts/deps.sh
MACOSX_DEPLOYMENT_TARGET=14.0 cargo build --release --locked
./target/release/xplayer
```

The last command opens the app. For a check that stays offscreen, use `bash scripts/check.sh` after preparing the libraries.

## Project guide

| For | Start here |
| --- | --- |
| Watching videos | [Controls and shortcuts](docs/USER_GUIDE.md) · [Troubleshooting](docs/TROUBLESHOOTING.md) · [Local data](PRIVACY.md) |
| Working on Xplayer | [Architecture](docs/ARCHITECTURE.md) · [Testing](docs/TESTING.md) · [Contribution guide](CONTRIBUTING.md) |
| Reviewing a build | [Change log](CHANGELOG.md) · [Release checklist](docs/RELEASING.md) · [Third-party components](THIRD_PARTY_NOTICES.md) |
| Reporting problems | [Bug reports](https://github.com/ZhangJinXTao/xplayer/issues/new/choose) · [Private vulnerability reports](SECURITY.md) |

## License

Xplayer's original code and documentation use the [MIT + NO ANTHROPIC License (MITNA-1.0)](LICENSE). Its exclusions cover Anthropic and use through Claude Code, including indirect routing to Anthropic models. Read the full terms before using or contributing. This is a source-available license with restrictions.

Third-party software retains its own licenses. The local build uses GPL components. Review the [distribution notes](THIRD_PARTY_NOTICES.md) before sharing any compiled app or disk image.
