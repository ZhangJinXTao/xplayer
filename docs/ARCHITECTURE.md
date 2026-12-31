# Architecture

[Build](BUILDING.md) · [Test](TESTING.md) · [Contribute](../CONTRIBUTING.md)

A window owns its layout and controls. A pane owns a player session. Moving a pane between windows preserves its session. Opening a separate copy creates a new session with an independent timeline.

```mermaid
flowchart LR
    UI["GPUI window"] -->|pane ID and command| Session["Session registry"]
    Session --> Player["Player per pane"]
    Session --> Library["Shared library"]
    Player --> MPV["libmpv"]
    MPV -->|frame notification| Bridge["AppKit bridge"]
    Bridge -->|OpenGL render API| Surface["IOSurface"]
    Surface --> Layer["Core Animation"]
    UI -->|Metal controls| Layer
    Player -->|export| Tool["FFmpeg helper"]
    Session -->|preview| Tool
```

## Where to make changes

| Area | Entry points |
| --- | --- |
| Startup, native callbacks and command dispatch | [main.rs](../src/main.rs), [build.rs](../build.rs) |
| Windows, input and controls | [ui.rs](../src/ui.rs), [controls.rs](../src/ui/controls.rs), [menu.rs](../src/menu.rs) |
| Multi-view geometry and gestures | [layout.rs](../src/ui/layout.rs), [reorder.rs](../src/ui/reorder.rs), [multi.rs](../src/ui/multi.rs) |
| Playback and shared state | [session.rs](../src/session.rs), [player.rs](../src/player.rs), [library.rs](../src/library.rs), [playlist.rs](../src/playlist.rs) |
| Decoder events and video presentation | [mpv.rs](../src/mpv.rs), [mac.m](../native/mac.m), [views.h](../native/views.h) |
| Preview and export | [preview.rs](../src/preview.rs), [exporter.sh](../scripts/exporter.sh), [bundle.py](../scripts/bundle.py) |
| Release tooling and regression tests | [scripts](../scripts), [tests](../tests) |

## Frame delivery

GPUI draws the controls. VideoToolbox is preferred when available. libmpv signals frame readiness through the native bridge. The bridge renders into IOSurface buffers and hands them to Core Animation. This keeps full video frames out of the Rust UI event stream. Each pane can have one render in flight. The bridge checks whether a surface is still in use before writing to it again.

Multi-view controls float over the layout. Showing controls must preserve pane dimensions. A drag can change placement without recreating a decoder. Test geometry with both portrait and landscape clips.

## State and ownership

Only the main thread mutates the session registry. Asynchronous work identifies a pane by ID. A late callback must tolerate a closed pane. Named playlists and history share one library. A temporary queue belongs to a playback session. The library writes through a temporary file and rename. See [local data](../PRIVACY.md).

## Media dependencies

The playback path links libmpv. Previews, covers and exports invoke a separate FFmpeg process. When changing export options, update the helper's encoders, filters and muxers in the build script and the capability checks in [audit.py](../scripts/audit.py). Test a packaged app so an FFmpeg installation on the development machine cannot mask a missing component.
