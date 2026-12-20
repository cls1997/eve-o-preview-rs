# EVE-O-Preview RS

为 Windows 上多开 EVE Online 的玩家设计的窗口预览工具。目标是通过缩略图和快捷键切换单个客户端，并把矿舱、矿枪等兴趣区域（ROI）单独置顶显示。

**Windows x64 v0.1.0 预览版**　面向无边框 EVE Online 窗口。macOS 只预留接口。

## 使用

1. 运行构建生成的 `EVE-O Preview RS_0.1.0_x64-setup.exe`，也可以直接启动 Release 目录下的 `eve-o-preview-rs.exe`。需安装 WebView2 Runtime。
2. 在「客户端」确认当前角色。未登录时会显示临时编号，识别冲突时可手动绑定。重新登录且标题变化后恢复自动识别。在「轮换组」新建组并手动加入成员，拖拽排序，分别录入上一位和下一位按键。旧版自动顺序不会导入，原轮换键迁入空组。
3. 单击预览切窗。拖动时实时跟随，松开后吸附定位，拖动右侧边缘调整预览宽度。右键可锁定、隐藏、恢复尺寸或新建 ROI。若浮窗挡住控制面板，从托盘暂时隐藏浮窗。
4. 在「ROI 设置」选择角色，获取快照，拖拽框选，方向键逐个像素微调。Shift 拖动平移，拖动选区右下角改变尺寸。命名后创建浮窗，或另存为模板再勾选目标角色批量应用。模板复制后独立编辑。
5. 在「角色切换快捷键」「轮换组」或「全局操作快捷键」点击「点击录入」或原快捷键，按下组合后自动校验并保存。Esc 或失焦取消，点 × 直接解除绑定。冲突时保留原键并提示。Windows 拒绝激活时先点击控制面板或对应预览。其他切窗工具可能占用相同快捷键。
6. 全局预览与 ROI 浮窗默认使用 DWM，刷新由系统控制。只有框选器获取或刷新快照时才启动 WGC，完成或失败后释放。设置中的 5–15 FPS 只限制 WGC 采样。旧版 `preview.backend` 自动忽略并在保存时移除。未来检测器需要像素时才会按需使用 WGC，当前未实现。默认关闭面板退到托盘，从托盘菜单退出程序。
7. 「悬浮窗设置」可设置正方形网格边长，默认 8 逻辑像素，边框在浮窗内绘制，开启边缘吸附后拖近其他预览或 ROI 可贴合或对齐。托盘和诊断在「应用设置」中。
8. 「布局方案」可另存、更新、加载或删除方案。按角色和 ROI 实例恢复位置、大小、显隐和锁定。临时隐藏与暂停独立生效。
9. 在「角色切换快捷键」添加账号组，勾选同一账号的角色并录入共用键，自动保存后直达唯一在线成员。若多个成员同时在线则提示检查分组。无需提供账号密码。

首次升级前建议备份配置，旧版程序无法识别新增配置。用户配置保存在系统「文档」下的 `EVE-O Preview RS` 文件夹。首次启动时若该文件夹不存在，会从 `%APPDATA%\io.eveopreview.rs` 复制七份已有 TOML 配置，保留旧文件。可在「应用设置」查看实际路径。程序运行时用面板修改，手动编辑 TOML 前先退出。配置损坏时进入只读模式，保留原文件。备份后修复提示的文件并重启。图像只在内存中处理。

## 开发与构建

安装 Node.js、pnpm、Rust MSVC 工具链、Visual Studio C++ 构建工具和 Windows SDK。在仓库根目录执行下列命令。

```powershell
pnpm --dir frontend install --frozen-lockfile
pnpm --dir frontend tauri dev
```

退出开发实例后执行检查与打包。

```powershell
pnpm --dir frontend lint
pnpm --dir frontend test
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
pnpm --dir frontend tauri build --bundles nsis
```

安装包位于 `target/release/bundle/nsis/`。正式构建不要启用 `simulator`。

## 项目结构

仓库根目录是 Rust 和 Tauri 项目，`src/` 管理窗口、快捷键和配置。`frontend/` 是独立的 React + Vite 项目，构建输出为 `frontend/dist/`。前端的 `tauri` 脚本从根目录运行锁定版本的 CLI，也可以在根目录使用已安装的 `cargo tauri dev` 或 `cargo tauri build --bundles nsis`。

详见[架构设计与 TOML 配置](docs/architecture.md)。

交互设计参考 [EVE-O-Preview](https://github.com/NekoLi3/eve-o-preview)。本项目只适配 EVE Online，不广播键鼠输入，不自动执行游戏操作。
