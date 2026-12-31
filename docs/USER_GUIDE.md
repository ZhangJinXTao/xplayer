# Watching videos with Xplayer

[中文完整指南](USER_GUIDE.zh-CN.md) · [Build from source](BUILDING.md) · [Troubleshooting](TROUBLESHOOTING.md)

## Start a comparison

1. Press **⌘O** to open a file. Press **⇧⌘N** to add a second video to the same window. A new pane starts muted.
2. Click a pane to select it. A second click toggles playback. The highlighted pane receives keyboard commands. Each pane has its own seek bar and playback rate.
3. Drag a pane until a blue target appears. Release to move it or press **Esc** to cancel. Use the layout menu for automatic, side-by-side, primary, grid or free placement.
4. Press **Shift + Space** to pause the window if any pane is playing, or resume all if all are paused. Use the bottom speaker to mute or unmute the window.
5. Use **⌘N** to open an independent window. The arrow in a pane moves it to a new window. The context menu can also open a separate copy.

The controls hide when idle in fullscreen. Moving the pointer reveals them. Move to the right edge for the playlist. Automatic fullscreen layout may crop a video to fill its cell. For the complete frame select **视频 → 画面尺寸 → 适应窗口**.

## Manage a series

Press **F6** to open the sidebar. **最近观看** collects recent media across windows. Clearing it removes entries but keeps resume points. Use the preference for clearing both history and playback positions to remove both.

Create a named list with **+**. Drag entries for a custom order or sort by episode. The sorter recognizes Chinese episode numbers, full-width numbers and names like `S01E02`. Clearing a list keeps its name. Deleting a list leaves the media files in place.

## Quick reference

| Keys | Action |
| --- | --- |
| ⌘O / ⇧⌘O / ⌘U / ⌘L | Open file, folder, URL or subtitle |
| Space / Return / Esc | Play or pause, toggle fullscreen, leave fullscreen |
| ← / → | Seek 5 seconds. Shift, Control and Option change the step to 1, 30 and 60 seconds |
| D / F / G | Previous frame, next frame, jump to time |
| Z / X / C | Reset speed, slow down, speed up |
| ↑ / ↓ / M / A | Volume up, volume down, mute, audio tracks |
| S / P / H | Toggle subtitles, add bookmark, open chapters and bookmarks |
| `[` / `]` / `\` | Set the two ends of a loop or clear it |
| K / F5 / F6 / Tab | Capture and recording, preferences, playlist, playback statistics |

## Export a clip

Open a local video, mark the start and end with `[` and `]`, then choose MP4, GIF or M4A in the capture menu. The contact sheet uses the whole file. Player-only filters, overlays and external subtitles are not burned into the export. See [where files are saved](../PRIVACY.md).
