<p align="center"><img src="docs/assets/xplayer.png" alt="Xplayer" width="112"></p>

# Xplayer

**为 macOS 打造的高性能全能影音播放器。**

全屏看电影，追剧时接着上次的进度播放，或逐帧细看一段镜头。Xplayer 将 PotPlayer 的经典操控体验融入 Mac 原生界面，采用 **Rust、GPUI 和 libmpv** 构建，在 Apple Silicon 上优先使用 VideoToolbox 硬件解码。

[English](README.md) · [文档索引](docs/README.md) · [使用指南与快捷键](docs/USER_GUIDE.zh-CN.md) · [构建](docs/BUILDING.md) · [贡献](CONTRIBUTING.md) · [许可证](LICENSE)

**0.7.0 · Apple Silicon · 源码公开**

界面使用简体中文。当前仓库只发布源码，未提供预编译安装包。Windows 和 Intel Mac 尚未验证。

## 核心功能

| 功能 | 使用体验 |
| --- | --- |
| 🎬 高品质播放 | 在支持的硬件上播放 4K 60 帧视频、解码 10 位 HEVC，还可以调色、裁剪、旋转和锐化画面。 |
| ⚡ 硬件加速 | 支持软硬解码切换。按 **Tab** 即可查看当前解码器和丢帧情况。 |
| 📁 格式与网络播放 | 支持 MP4、MKV、MOV、AVI、WebM、TS 等格式，以及 H.264、HEVC、VP9、AV1 等编码。可打开媒体直链和 HLS 播放列表。 |
| 🎛️ 精细操控 | 自定义快捷键、调整倍速、添加书签。用左右方括号设置 A-B 循环，按 **D** 或 **F** 逐帧后退或前进。 |
| 🎧 音频调节 | 切换音轨、加载外部音频、调整音画同步，使用十段均衡器微调音色。 |
| 💬 双字幕 | 同时显示两条字幕，支持外挂字幕，可调整时间、位置、大小和颜色。 |
| 🖥️ 沉浸全屏 | 按回车进入全屏，静止时控件自动隐藏。移动鼠标唤回控件，滑到右侧边缘打开播放列表。 |
| 📺 追剧与播放列表 | 按 **F6** 查看最近观看和自建列表。支持断点续播，可按季、集自动排序，也能识别中文数字。 |
| ✂️ 截图与导出 | 保存 PNG 截图、生成 4×4 缩略图，将本地视频片段导出为 MP4 或 GIF，或提取 M4A 音频。 |
| 🔒 本地隐私 | 播放本地文件无需注册。历史和偏好保存在 Mac 上，应用未内置遥测服务。[了解数据存储](PRIVACY.md) |

## 多画面并排看，也能跨屏播放

按 **⇧⌘N** 在当前窗口添加视频。底栏提供自动、并排、主次、网格和自由五种布局，支持拖拽排序和磁吸对齐。每个画面的播放进度、倍速和声音都可以独立调整。

- **控制单个画面** — 单击选中，再次单击或按空格暂停或继续。新加入的画面默认静音。
- **控制整个窗口** — 按 **Shift + 空格** 统一播放或暂停，底栏喇叭可一键静音或开启全部声音。
- **使用另一块屏幕** — 按 **⌘N** 新建独立窗口，或右击正在播放的视频，选择「复制到新窗口」，再拖到另一块屏幕上。

全屏自动布局可能裁切部分边缘。想看完整画面时，选择「视频 → 画面尺寸 → 适应窗口」。

## 本地运行

请先安装 Xcode 命令行工具和 rustup。依赖脚本会下载并校验 IINA 镜像，从中提取播放库。最后一条命令会打开播放器。

```sh
git clone https://github.com/ZhangJinXTao/xplayer.git
cd xplayer
bash scripts/deps.sh
MACOSX_DEPLOYMENT_TARGET=14.0 cargo build --release --locked
./target/release/xplayer
```

只做后台检查可在准备好播放库后执行 `bash scripts/check.sh`。封面、进度预览、视频导出及 DMG 打包所需依赖见[构建指南](docs/BUILDING.md)。

## 项目文档

- [使用指南](docs/USER_GUIDE.zh-CN.md) · [常见问题](docs/TROUBLESHOOTING.md) · [本地数据和隐私](PRIVACY.md)
- [技术架构](docs/ARCHITECTURE.md) · [测试方法](docs/TESTING.md) · [版本变更](CHANGELOG.md)
- [参与贡献](CONTRIBUTING.md) · [问题反馈](https://github.com/ZhangJinXTao/xplayer/issues/new/choose) · [私下报告安全问题](SECURITY.md)

## 许可证

Xplayer 原创代码和文档使用 [MITNA-1.0](LICENSE)。该协议排除 Anthropic，也限制通过 Claude Code 或第三方平台调用 Anthropic 模型来处理本项目。许可范围以英文原文为准。

第三方组件沿用各自许可证。本地构建包含 GPL 组件，公开分发应用或 DMG 前请先阅读[第三方组件说明](THIRD_PARTY_NOTICES.md)及[发布检查清单](docs/RELEASING.md)。
