# Troubleshooting · 常见问题

## Missing libmpv or a dyld error

Run `bash scripts/deps.sh` from the repository root. Keep the executable in `target/release/` with `target/Frameworks/` in place. The test executable has a deeper path, so use `bash scripts/check.sh` to set its library search path. If the image digest fails, verify the file and release version against [IINA](https://github.com/iina/iina/releases/tag/v1.5.2) before replacing the cached download.

## No preview, export or cover

The packaged app requires a working helper alongside Xplayer. Run `python3 scripts/audit.py dist/Xplayer.app`. Check the minimum macOS version of its libraries with `otool -l dist/Xplayer.app/Contents/Frameworks/Export/*.dylib | grep minos`. A development build can fall back to the local FFmpeg. Try a local MP4 first. Remote items do not use the local interval export path.

## Stuttering or missing frames

Open the statistics overlay with Tab. Compare the same clip in one pane and then several. Check whether VideoToolbox is active, whether a CPU filter is enabled and whether drops continue after startup. A filter or screenshot can switch decoding to a copy path. If a file fails in hardware mode, try disabling hardware decoding in preferences for diagnosis.

## Cropped fullscreen image

Automatic fullscreen layout fills each cell. To see the full frame select **视频 → 画面尺寸 → 适应窗口**. The original video is unchanged.

## Reproduce a problem with a fresh profile

Run `XPLAYER_DATA="$(mktemp -d)" ./target/release/xplayer` after building. This opens a window with an isolated profile. If the issue disappears, include the relevant setting names in the report. Keep the original history file private.

## 中文速查

- 提示缺少动态库时，先运行 `bash scripts/deps.sh`，保持原构建目录结构。
- 预览与导出异常时，检查 FFmpeg 和动态库的系统版本要求。区间导出请使用本地文件。
- 多画面掉帧时按 Tab 记录解码器与丢帧增量，再对比单路播放。全屏画面被裁切时选择「适应窗口」。
- 如仍有问题，请用[反馈表](https://github.com/ZhangJinXTao/xplayer/issues/new/choose)提供最小复现步骤和合成素材参数。
