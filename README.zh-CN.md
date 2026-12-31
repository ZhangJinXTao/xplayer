<p align="center"><img src="docs/assets/xplayer.png" alt="Xplayer" width="112"></p>

# Xplayer

**在 Mac 上并排观看多个视频。** 你可以把视频放进独立窗口，拖到另一块屏幕上，也可以在同一窗口中加入多个画面，分别控制进度、倍速和声音。

[English](README.md) · [文档索引](docs/README.md) · [使用指南与快捷键](docs/USER_GUIDE.zh-CN.md) · [构建](docs/BUILDING.md) · [贡献](CONTRIBUTING.md) · [许可证](LICENSE)

**0.7.0 · Apple Silicon · 源码公开**
界面使用简体中文。当前仓库只发布源码，未提供预编译安装包。Windows 和 Intel Mac 尚未验证。

## 从第一个画面开始

| 想做什么 | 如何操作 |
| --- | --- |
| 在另一块屏幕上播放 | 按 ⌘N 新建窗口，或右击视频，选择「复制到新窗口」 |
| 在同一窗口并排看 | 按 ⇧⌘N 添加画面，在底栏切换自动、并排、主次、网格或自由布局 |
| 调整画面位置 | 拖动画面到目标位置，出现蓝色提示后松手。按 Esc 取消 |
| 单独暂停一路 | 先点击选中，再次单击或按空格。新加入的画面默认静音 |
| 统一控制 | Shift + 空格控制本窗口全部播放或暂停，底栏喇叭控制全部声音 |
| 管理剧集 | 按 F6 查看最近观看、新建播放列表或按集数排序 |

全屏移动鼠标会显示浮动控件，靠近右侧边缘可打开列表。若需要看清被裁掉的边缘，请选择「视频 → 画面尺寸 → 适应窗口」。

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
