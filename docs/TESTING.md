# Testing Xplayer

[Build prerequisites](BUILDING.md) · [Report a problem](../CONTRIBUTING.md)

## Checks without a window

From the repository root, prepare the native libraries once with `bash scripts/deps.sh`. Then run `bash scripts/check.sh`. This checks shell and Python syntax, Rust unit tests and the Rust dependency inventory. With an existing Cargo cache, prefix the command with `CARGO_NET_OFFLINE=true`.

## Offscreen integration tests

Use a logged-in macOS session. The runner creates a separate profile, disables activation and audio output, and records player counters. The full-screen test exercises application state without switching macOS Spaces. These tests still consume GPU time, CPU time and memory.

Install `ffmpeg` and `ffprobe` with support for libx264, libx265, libsvtav1, libvpx-vp9, libmp3lame and libopus. The fixture generator overwrites synthetic files under `target/fixtures/`.

```sh
MACOSX_DEPLOYMENT_TARGET=14.0 cargo build --release --locked
bash tests/fixtures.sh
python3 tests/multiview.py --only lists
python3 tests/multiview.py --only seven --strict
```

To test the packaged binary, supply `dist/Xplayer.app/Contents/MacOS/Xplayer` before the flags. Omit `--only` to run the full suite.

| Selection | What to watch |
| --- | --- |
| `lists` | Shared playlists, deletion, history protection and thumbnails |
| `ui`, `cycles` | Pane controls, audio state, transfer between windows, teardown |
| `seven`, `motion` | Mixed orientations, hover stability, drag targets and animated layout |
| `gaps` | Opt-in handling of long gaps in muted video |
| `performance` | One and four 1080p streams, two 4K streams at 24 or 60 fps |
| `twenty` | Two windows with ten streams each, controls while loading and resource release |

For additional playlist regression checks run `python3 tests/interaction.py dist/Xplayer.app/Contents/MacOS/Xplayer --background-lists`.

**Interpreting results.** Record the fixture, stream count, decoder, display size, playback speed and sample interval. Report startup drops separately from steady-state deltas. The strict checks in performance scenarios also compare submitted frames with expected cadence. Memory is the process footprint. A hidden-window pass cannot confirm display composition, HDR, audio output or long-session stability.

## Foreground tests

The following commands can open windows, switch fullscreen, trigger dialogs, capture test frames or use audio devices. Run them only on an available desktop. They use synthetic media and separate profiles.

```sh
python3 tests/smoke.py
python3 tests/interaction.py dist/Xplayer.app/Contents/MacOS/Xplayer
swift -module-cache-path target/SwiftModuleCache tests/launch.swift dist/Xplayer.app/Contents/MacOS/Xplayer
python3 tests/bench.py dist/Xplayer.app/Contents/MacOS/Xplayer --stress --strict
```

The smoke test starts a loopback HLS server and calls [verify.py](../tests/verify.py) to inspect saved states and exports. Pass its printed output directory to `python3 tests/verify.py` to repeat validation. To compare two builds, use `python3 tests/compare_frames.py <old-binary> <new-binary>`. Keep generated files under `target/` out of reports.

## 中文提示

先用 `scripts/check.sh` 做无窗口检查。`tests/multiview.py` 使用独立配置和空音频，适合后台测试。上面的前台测试会操作桌面，请在屏幕空闲时单独运行。报告卡顿时区分启动丢帧和稳定播放丢帧，并附上采样时长。
