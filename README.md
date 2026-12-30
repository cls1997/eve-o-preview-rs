# EVE-O Preview RS

在 Windows 上同时查看多个 EVE Online 客户端。单击缩略图或按快捷键切换到一个角色，也可以把矿舱、矿枪等局部画面（ROI）单独置顶。

**v0.2.0 预览版** · Windows x64 · 无边框游戏窗口 · 需要 WebView2 Runtime

## 快速开始

1. 从 [GitHub Releases](https://github.com/cls1997/eve-o-preview-rs/releases/latest) 下载安装版 `setup.exe`，或直接运行免安装版 `eve-o-preview-rs.exe`。从源码开始请看[开发与构建](#开发与构建)。
2. 打开游戏，在「客户端」确认角色。未登录的窗口显示临时编号。识别冲突时可手动绑定，重新登录且标题变化后恢复自动识别。
3. 单击缩略图切换角色。拖动预览调整位置，拖动右边缘缩放。浮窗挡住控制面板时，可从托盘暂时隐藏全部浮窗。
4. 要单独查看一块画面，在「ROI 设置」中选择角色，点击「新建 ROI」，获取快照后框选、命名并点击「创建浮窗」。

默认关闭控制面板后程序仍在托盘运行。要完全退出，请在托盘菜单选择「退出」。

## 快捷键与布局

| 需要做什么 | 操作 |
| --- | --- |
| 直达某个角色 | 在「角色切换快捷键」点击录入，按下组合键后自动保存。Esc 或失焦取消，× 清除。发生冲突时保留原键 |
| 同一账号共用一个键 | 将角色加入同一账号组。共用键只在该组恰有一个角色在线时切换。合并时可选择保留哪个键，移出角色不会恢复旧键 |
| 按顺序轮换 | 在「轮换组」手动添加成员，拖动排序，分别录入上一位和下一位快捷键。轮换跳过离线角色 |
| 锁定某个浮窗 | 右键预览或 ROI，选择「锁定」「解锁」或「跟随全局」。前两项优先于全局设置 |
| 微调或复用选区 | 方向键逐像素移动，Shift 拖动平移画面，拖动选区右下角调整大小。另存为模板后可批量应用，各副本独立 |
| 对齐与保存布局 | 在「悬浮窗设置」调整网格或开启边缘吸附。松手时吸附，默认网格为 8 逻辑像素。在「布局方案」保存位置、尺寸、显隐和锁定状态 |

如果 Windows 拒绝激活窗口，先点击控制面板或目标预览。快捷键登记失败时，检查其他切窗工具是否占用同一组合键。

## 可选的状态监控

预览、切窗和 ROI 浮窗可独立使用。要把多个角色的指标汇总到同一面板，在「检测器管理」注册并启用可信的本地程序，在「ROI 设置」关联区域，再到「状态监控」显示面板。隐藏浮窗后检测仍会继续，可在面板右键菜单中暂停。

| A 标准紧凑 | C 极限紧凑 |
| --- | --- |
| ![标准布局示意，显示分段、进度和状态文字](docs/hud-standard.svg) | ![紧凑布局示意，缩小行高和列宽](docs/hud-compact.svg) |

右键面板切换布局、显示表头或编辑排序和列宽。解锁后按住 Alt 和鼠标左键拖动面板。单击角色名切窗，悬停指标查看详情。两种布局默认各自适应内容，手动调整窗口大小后可在右键菜单恢复自动适应。

安装包不含 Python 或检测器脚本。仓库提供以下独立示例，使用 uv 和 Python 3.12 或更高版本。

- [Mock 接入与多角色检测方案](docs/detector-development.md) · 用模拟指标调试面板，配置共享参数和角色覆盖。
- [矿枪和舰船仓库检测器](docs/eve-detectors.md) · 通过白色循环弧判断每把矿枪的状态，按容量条估算已用百分比。
- [检测器协议 v1 / v2](docs/detector-protocol.md) · 实现自己的 JSON Lines 检测器。

## 配置与数据

用户配置保存在系统「文档」下的 `EVE-O Preview RS` 文件夹，可在「应用设置」查看实际路径。升级前建议备份，手动编辑 TOML 前先退出程序。首次启动时如果目标文件夹不存在，程序会从 `%APPDATA%\io.eveopreview.rs` 复制旧配置并保留原件。配置损坏时程序进入只读模式，请备份并修复提示中的文件后重启。

预览和 ROI 浮窗由 DWM 显示。只有获取快照或检测需要像素时才启动 WGC，设置中的 5–15 FPS 仅限制 WGC 采样。主程序在内存中处理图像，外部检测器会收到关联区域的图像，并以当前用户的权限运行。提交问题时请隐去角色名、本机路径和截图中的私人信息。

## 自动更新

正式版启动时会在后台检查 GitHub Releases 的最新稳定版。侧栏出现「有新版」后，打开「应用设置」即可安装，也可手动检查。请先保存设置。确认安装后，工具会重新核对版本，下载并验证安装包签名，退出预览工具并启动 Windows 安装程序。检查失败不影响预览。

尚未包含更新功能的旧版本需手动安装一次。直接运行独立 EXE 的用户请注意，更新会运行 NSIS 安装程序。首次发布见[发布说明](docs/release.md)。

## 开发与构建

[GitHub Actions](.github/workflows/ci.yml) 在推送到 `main`、向 `main` 提交或更新 PR 时运行，也可手动触发。Windows x64 任务检查前端、Rust 和 Python Mock，并测试 Rust 与 Mock 的通信。只有推送稳定版标签才会触发签名打包和创建发布草稿。实机抓窗和切窗仍需单独验收。

在 Windows x64 上准备 Node.js、pnpm、Rust MSVC 工具链、Visual Studio C++ 构建工具、Windows SDK 和 WebView2 Runtime。以下命令均在仓库根目录执行。

```powershell
pnpm --dir frontend install --frozen-lockfile
pnpm --dir frontend tauri dev
```

退出开发实例后运行检查。

```powershell
pnpm --dir frontend lint
pnpm --dir frontend test
pnpm --dir frontend build
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

按需选择一种构建方式。若目标程序正在运行，请先从托盘退出。正式构建请勿启用 `simulator`。

| 目标 | 命令 | 输出目录 |
| --- | --- | --- |
| 仅生成 EXE | `pnpm --dir frontend tauri build --no-bundle` | `target/release/` |
| 生成 NSIS 安装包 | `pnpm --dir frontend tauri build --bundles nsis` | `target/release/bundle/nsis/` |

Rust 与 Tauri 工程位于根目录，React 和 Vite 位于 [frontend/](frontend/)。更多细节见[架构设计与 TOML 示例](docs/architecture.md)和[监控面板设计稿](docs/design/README.md)。

交互设计参考 [EVE-O-Preview](https://github.com/NekoLi3/eve-o-preview)。本工具只激活选中的单个客户端，不广播键鼠输入，不自动执行游戏操作。

## 许可证

本项目采用 [MIT 许可证](LICENSE)。
