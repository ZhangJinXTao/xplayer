# Contributing to Xplayer

Questions, documentation fixes, reproducible bugs and code changes are welcome in English or Chinese. Read [MITNA-1.0](LICENSE) first. Only submit material you can license under those terms. The exclusions include processing this project through Claude Code or routing it to Anthropic models.

## Before you start

- Search [existing issues](https://github.com/ZhangJinXTao/xplayer/issues) for the same behavior. For a substantial change, describe the desired interaction and affected macOS versions before writing code.
- Read the [architecture](docs/ARCHITECTURE.md) and [build guide](docs/BUILDING.md). Create a focused branch from `main`.
- Use synthetic clips and an isolated profile. Follow [the privacy guide](PRIVACY.md) and [community guidelines](CODE_OF_CONDUCT.md).

## Before submitting

1. Explain what changes for a user and how to reproduce the old behavior. Keep unrelated refactoring separate.
2. Run `bash scripts/check.sh`. If Cargo.lock changed, regenerate the [inventory](docs/RUST_DEPENDENCIES.md) with `python3 scripts/rust_licenses.py`.
3. Run the relevant [integration tests](docs/TESTING.md). For playback changes, include stream count, resolution, decoder, sample length and both startup and steady-state drops. Identify what you could not test.
4. Update the relevant user guide and change log. Check both languages for changes to controls.
5. Review `git diff --cached --check`, staged files and commit email before pushing. Keep credentials, personal paths, binaries, private fixtures, profiles and generated output out of commits.

Open a pull request against `main`. A contributor retains copyright in their original contribution. By submitting it, they agree to license it under the project license. Report security issues [privately](SECURITY.md).

## 中文说明

可用中文提交问题和 PR。请先阅读许可条款，基于 `main` 创建分支，聚焦一个改动。提交前运行检查，列出复现步骤、测试条件、结果和尚未验证的部分。请勿附上私人媒体、账号、带签名的网址或完整日志。
