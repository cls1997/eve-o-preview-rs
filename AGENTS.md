# 仓库协作指南

本文件适用于整个仓库。项目说明、设计文档和验收记录使用中文，代码标识符使用英文。

## 开始工作

1. 查看 `git status --short`，保留已有修改。阅读 [README](README.md) 和[架构设计](docs/architecture.md)。若本地有 `.agents/`，先读其中的阶段一清单，再按任务查阅相关阶段清单和验收方案。
2. `main` 面向 Windows x64，包含多开预览、单窗切换、ROI 浮窗、监控面板与检测器。macOS 实验在独立分支进行。
3. Windows 全局预览和 ROI 浮窗默认均由 DWM 合成。旧 `preview.backend` 忽略并在保存时移除。参考上游行为时记录来源，独立实现，避免直接搬运上游代码和资产。

## 实现约定

- 使用 pnpm 管理前端依赖，保留 pnpm 和 Cargo 锁文件。React / TypeScript 负责控制面板，Rust 管理窗口、帧、配置与系统资源。
- 将 Win32、WGC、DWM、原生句柄和相关 `unsafe` 封装在 Windows 平台模块中。标明安全前提，明确释放句柄、回调、捕获会话及快捷键的时机。
- Mac 原生接口限定在 `src/platform/macos.rs` 和 `src/platform/mac/` 内。同一窗口的预览、ROI 和按需快照共用 ScreenCaptureKit 流。显示帧率独立可调。按 Mac 清单分别检查同桌面、跨空间及原生全屏。
- Windows 仅获取或刷新框选快照及已启用的检测任务需要像素时启动 WGC。每个客户端至多一个会话，最后一个消费者完成、失败或取消后释放。preview.fps 只限制 WGC。慢消费者只取最新帧。禁止在捕获回调中等待 WebView、文件写入或其他消费者。禁止通过 JSON 事件持续传输整帧。
- 区分运行时窗口、持久角色和 ROI 实例。切窗前核实目标，切窗后根据实际前台窗口更新高亮。只激活用户选中的单个客户端，不转发游戏输入，不自动最小化其他窗口。
- 用户配置统一使用 **serde + TOML**。修改字段时同步更新默认值、版本兼容测试及文档示例。保留损坏的原文件。不得提交本机角色配置、截图、日志或构建产物。
- DWM ROI 使用客户区源矩形，快照和检测使用相同的原始客户区像素坐标。区分源图物理像素、桌面逻辑坐标和归一化坐标，覆盖混合 DPI 与跨屏场景。

## 验证与交接

- 文档改动检查本地链接、示例语法和阶段边界。仅在工程及脚本存在后运行下列代码检查。
- Rust 在仓库根目录执行 `cargo fmt --check`、`cargo clippy --locked --all-targets -- -D warnings`、`cargo test --locked`。前端在 `frontend/` 目录执行 `pnpm install --frozen-lockfile`、`pnpm lint`、`pnpm test`、`pnpm build`。
- 检测器按[检测协议](docs/detector-protocol.md)收发 JSON Lines，保持 v1 兼容。使用 `uv --directory detectors/mock run --locked python -m unittest` 和 `cargo test --locked mock_stdio -- --ignored` 验证。
- 修改抓窗、浮窗、焦点或快捷键时，按测试方案补充相应模拟或实机验证。记录实际客户端数量、测试环境、失败及跳过项。模拟结果不能替代 EVE 实机结果。
- 若本地有对应阶段清单，完成后更新清单，区分已实现、已验证和待验收。仅报告实际运行过的命令及观察到的结果。

## 提交与发布

- 提交遵循 [Conventional Commits 1.0.0](https://www.conventionalcommits.org/en/v1.0.0/)。类型和可选范围使用英文，摘要使用中文，例如 `fix(hud): 修复未知读数导致的滚动条`。功能用 `feat`，修复用 `fix`，文档、测试和工作流分别用 `docs`、`test` 和 `ci`。破坏性变更用 `!` 或 `BREAKING CHANGE:` 标注并说明迁移方法。
- 提交前用 `git diff --cached --check` 和 `git diff --cached --stat` 核对提交范围。不要提交私钥、凭据或本地验收记录。
- 按[发布说明](docs/release.md)核对版本和稳定版标签。推送 `vX.Y.Z` 会触发 [GitHub Actions](.github/workflows/ci.yml) 检查、签名打包、清单验签并生成草稿。正式包禁止启用 `simulator`。不要在日志中输出签名密钥，发布前核对免安装版、安装包、安装包签名和更新清单四个附件。
