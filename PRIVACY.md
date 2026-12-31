# Local data and privacy · 隐私与数据

Xplayer keeps a local profile. You can play a local file without signing in. This source snapshot does not configure a telemetry service.

| Data | Default location or destination |
| --- | --- |
| Recent media, queues, named playlists, bookmarks, resume points and preferences | `~/Library/Application Support/Xplayer/library.json` |
| Screenshots, contact sheets, recordings and exports | `~/Pictures/Xplayer` or your selected output folder |
| Test profiles and generated clips | `target/` in a development checkout |

When no profile exists and `XPLAYER_DATA` is unset, the app checks for a legacy Ember profile under Application Support. It writes subsequent changes to the Xplayer directory. Set `XPLAYER_DATA` to an empty directory to use a separate profile without importing the old one.

Clearing **最近观看** leaves resume positions intact. Use the preference to clear both history and resume points. Removing a playlist leaves the original media in place. Exported files are independent of the profile.

Network playback contacts the requested server. A playlist may reference additional servers, redirects, keys or segments. Media paths and URLs can contain identifying details or temporary credentials. Local profiles are regular files. Keep them out of reports and shared folders.

**Before filing an issue**, reproduce with generated media when possible. Remove full paths, usernames, signed URLs, account details and unrelated window contents. Do not attach an entire profile, system report or private video.

## 中文说明

播放记录、播放列表、书签、续播位置和设置保存在本地。清空「最近观看」不会清除续播点。删除自建列表不会删除视频。首次启动可能读取旧版 Ember 配置。网络媒体和播放列表会访问相应服务器。反馈问题时请使用合成素材，隐去用户名、文件名、完整路径、访问令牌和带签名的网址。
