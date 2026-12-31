<p align="center"><img src="docs/assets/xplayer.png" alt="Xplayer" width="112"></p>

# Xplayer

**The Ultimate Media Player for macOS.**

Watch a film in fullscreen, pick up a series where you left off, or step through a scene frame by frame. Xplayer brings PotPlayer-inspired controls to a native Mac interface. Built with **Rust, GPUI and libmpv**, it uses VideoToolbox for hardware decoding on Apple Silicon when supported.

[简体中文](README.zh-CN.md) · [Documentation](docs/README.md) · [Build](docs/BUILDING.md) · [User guide](docs/USER_GUIDE.md) · [Contribute](CONTRIBUTING.md) · [MITNA-1.0](LICENSE)

**0.7.0 · Apple Silicon · Source available**

The interface is in Simplified Chinese. This repository distributes source code only. Windows and Intel Macs have not been validated.

## Playback at a glance

| Feature | What you can do |
| --- | --- |
| 🎬 High-quality playback | Play 4K video at 60 fps and decode 10-bit HEVC on supported hardware. Adjust color, crop, rotation and sharpening. |
| ⚡ Hardware acceleration | Switch between hardware and software decoding. Press **Tab** to check the active decoder and dropped frames. |
| 📁 Formats and streams | Open MP4, MKV, MOV, AVI, WebM and TS files, direct media URLs and HLS playlists. Play H.264, HEVC, VP9 and AV1 video. |
| 🎛️ Playback controls | Customize shortcuts, adjust speed, set bookmarks and loop a selection with the left and right bracket keys. Use **D** and **F** to step backward and forward one frame. |
| 🎧 Audio | Switch tracks, load external audio, correct sync and fine-tune a ten-band equalizer. |
| 💬 Subtitles | Display two subtitle tracks at once. Load external subtitles and adjust timing, position, size and color. |
| 🖥️ Immersive fullscreen | Press **Return** to enter fullscreen. Controls hide when idle. Move the pointer to reveal them or go to the right edge for the playlist. |
| 📺 Series and playlists | Press **F6** for recent items and saved playlists. Resume playback and sort episodes by season and episode number, including Chinese numerals. |
| ✂️ Capture and export | Save PNG screenshots, create a 4×4 contact sheet, export local clips as MP4 or GIF, and extract audio as M4A. |
| 🔒 Local data | Play local files without an account. History and preferences stay on your Mac. Xplayer has no built-in telemetry. [Privacy details](PRIVACY.md) |

## Compare videos in one window or across displays

Use **⇧⌘N** to add videos to the current window. Choose automatic, side-by-side, primary, grid or free layout. Drag a pane to reorder it or snap it into place. Each pane keeps its own position, speed and audio settings.

- **One pane** — Click to select it, then click again or press **Space** to pause or resume. New panes start muted.
- **The whole window** — Press **Shift + Space** to pause or resume all panes. Use the bottom speaker icon to mute or unmute them together.
- **Another display** — Press **⌘N** for a separate window, or right-click a playing video and choose **复制到新窗口** to open a copy.

If automatic fullscreen layout crops a video, choose **视频 → 画面尺寸 → 适应窗口** to see the entire frame.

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
