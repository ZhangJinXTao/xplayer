# Security policy

The current review target is the latest source on `main`. Older snapshots and unofficial binaries have no separate support track.

## Report privately

Use [GitHub private vulnerability reporting](https://github.com/ZhangJinXTao/xplayer/security/advisories/new). Describe the affected commit, macOS version, component, impact and the smallest safe way to reproduce it. Share a synthetic input or its generation steps when possible. Do not post an unpatched vulnerability, credential or private video in a public issue.

The maintainer will review the report privately, assess whether the fault belongs upstream and coordinate a fix and disclosure with the reporter. No response-time guarantee is offered.

## Building safely

Keep the dependency checksum checks enabled. Run media tests with local generated fixtures and separate profiles. Local ad hoc signing does not establish publisher identity. See [third-party software](THIRD_PARTY_NOTICES.md) for the media stack and [privacy](PRIVACY.md) for data locations.

## 中文说明

安全问题请通过上面的 GitHub 私密报告入口提交。标明影响范围、提交版本和最小复现条件，避免上传私人视频、令牌和完整用户配置。
