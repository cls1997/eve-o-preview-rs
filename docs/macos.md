# Mac 开发版

当前目标为一台 M4 Pro、48 GiB 内存、macOS 26.5.2 的 Mac，日常使用 4～6 个 EVE 客户端。其他机型、系统版本和 4～6 开仍待验收。Windows 的检测器与监控面板不在 Mac 首版范围内。

## 双客户端实测范围

开发期间在同一桌面、不同桌面和原生全屏下分别完成了双客户端切换测试。同桌面重叠测试中两个窗口的位置相差 1 个逻辑点，完全遮挡仍待验证。

改用 AppKit 原生浮窗后，在两个 5120×2820 原生全屏客户端上复测了点击切窗、右键菜单、整窗与 ROI 共享捕获、原尺寸快照、隐藏释放和恢复绘制。两种队列深度均通过捕获检查，默认深度 5 下交替切换 20 次，焦点和高亮均正确。原生浮窗的跨屏拖动、快捷键冲突及长期稳定性仍需按文末清单验证。

## 构建与启动

使用 Apple Silicon 原生终端、Xcode、支持 Rust 2024 的工具链、Node 和 pnpm。构建脚本通过 xcrun 编译 Objective-C 模块。Core Image 使用 Metal 设备和命令缓冲区，不需要离线编译自定义着色器。

```sh
cd frontend
pnpm install --frozen-lockfile
pnpm lint
pnpm test
pnpm tauri build --debug --bundles app --no-sign
cd ..
app="target/debug/bundle/macos/EVE-O Preview RS.app"
codesign --force --sign - "$app"
codesign --verify --strict "$app"
open "$app"
```

本地临时签名仅用于开发。重新构建后可能需要重新授权。进入「客户端」，按提示在「系统设置 → 隐私与安全性」授予屏幕录制及辅助功能权限。前者用于发现窗口和读取画面，后者用于切窗、焦点确认与最小化判断。系统提示重启时，从菜单栏退出后重新打开。配置位于 `~/Library/Application Support/io.eveopreview.rs/`。

## 窗口和图像

- 按游戏应用标识 `com.ccpgames.eveonline` 过滤，运行时使用进程号和窗口编号定位。枚举包含其他空间。切换前核对标题和辅助功能窗口，匹配有歧义时拒绝切换。实际焦点决定高亮。未授予辅助功能权限时无法可靠判断游戏焦点，因此不按失焦自动隐藏。
- 整窗预览和 ROI 使用 AppKit 的非激活式 NSPanel。只有控制面板和其中的编辑器使用 WebView。每个源的整窗和 ROI 共享一条 SCStream，图像通过 IOSurface 交给 Core Image 和 Metal。每个浮窗只保留一张等待绘制的最新图像。最后一个消费者退出时停止捕获。
- 原生内容视图接收点击、拖动和右键操作。拖动右侧边缘改变整窗尺寸，松手后保存。右键菜单使用 NSMenu，打开菜单时保留捕获和显示。Rust 在后台核对浮窗及来源，调用与 Windows 共用的布局和锁定逻辑。隐藏或暂停时仍释放订阅。
- 只有整窗预览时，按最大的浮窗物理像素需求等比缩小输出，宽高向上对齐到偶数，最高为原图大小。高亮边框按原图坐标计算后映射到实际帧。ROI 或框选快照要求原图，立即申请升档，最后一个原图消费者离开后等 500 毫秒再核对需求。每条流只允许一个配置更新在途。过渡时保留同一来源的最后有效画面，快照只接受请求时间之后的原尺寸有效帧。
- `preview.display_fps` 限制显示，默认 15，范围 1～60。`preview.fps` 保持独立，默认 10，范围 5～15。仅框选时按采样上限临时开流，已有预览时直接请求下一张新帧。首版没有周期检测。Windows 的 DWM 不受这两个配置影响。
- 原始快照按行跨度从 BGRA 转成 RGBA，通过二进制接口返回。源矩形用左上原点和物理像素，渲染转换到 Core Image 坐标，再按 Metal 纹理行方向显示。显示倍率 1× 时保持裁剪像素尺寸。

### 实现参考

参考侧对话对 [ciws/eve-o-preview-macos](https://github.com/ciws/eve-o-preview-macos) 的调研。涉及 `mac/EveOPreview.Mac/Native/WindowCapture.m` 和 `Services` 下的 `NativeWindowCapture.cs`、`OverlayWindowManager.cs`、`MacWindowService.cs`、`RunningApplicationActivator.cs`。本项目独立实现按需缩放和绘制，继续使用原生图像与 Metal，前台预览持续刷新。

点击与快捷键已在工作线程提交切换。开发机上一次原生全屏实测中，观察到前台进程和确认窗口焦点的中位耗时分别为 72 和 463 毫秒。提前返回只会缩短调用等待，无法证明游戏窗口更快取得焦点。继续串行校验单一目标并按真实前台更新高亮，不引入 System Events 或额外权限。观察到目标进程已退到后台时停止补发激活。

## 双屏布局和交互诊断

拖动浮窗后，布局中的 `monitor` 使用 `mac:` 加显示器 UUID 的 32 位十六进制表示。恢复时按此标识找屏，显示器未连接时暂用第一块屏幕。旧版 `Monitor #型号` 仍按原顺序匹配，同型号旧记录不能还原具体屏幕。将浮窗拖到目标屏一次即可更新。不要手动填写或公开设备标识。

调试版可在普通版退出后启用交互日志。普通版使用现有配置，测试前先备份。不要同时启动另一个实例。

```sh
open --env EVE_MAC_INTERACTION=1 "target/debug/bundle/macos/EVE-O Preview RS.app"
```

每次启用时重建 `~/Library/Application Support/io.eveopreview.rs/interaction.log`。时间为启动后的毫秒数，`source` 是运行时窗口编号。记录不含角色名、具体键值或画面。普通启动不写该日志。

- 对照 `hotkey`、`switch`、`foreground` 与 `style`，分别判断全局键回调、切换请求结果、实际前台和高亮状态。回调到达不代表目标获焦。
- 对照 `panel` 的移动、缩放、锁定拦截与 `frame` 的布局目标。后者使用桌面物理像素，还需核对实际窗口位置和保存结果。队列满时记录可丢弃，缺少日志不能独立证明插件或程序失效。
- 原生检查直接调用测试浮窗的手势处理函数，不向其他应用发送事件。启动检查用真实屏幕列表做布局序列化、逆序恢复和旧标识回退。两项都不能替代 EVE 实机拖放和重启复测。

## 自动检查

在项目根目录执行。启动检查使用临时配置，约 6 秒后自动退出。检查面板是否调用后端、无游戏窗口时是否没有捕获流，以及是否出现应用错误。

```sh
cargo fmt --check
cargo clippy --locked --features custom-protocol --all-targets -- -D warnings
cargo test --locked --features custom-protocol
open -W --env EVE_MAC_SMOKE=1 --stderr "$PWD/target/launch-smoke.log" "target/debug/bundle/macos/EVE-O Preview RS.app"
grep -E 'displays=|panel_calls=' target/launch-smoke.log
xcrun clang -fobjc-arc -fmodules -Wall -Werror -O2 src/platform/mac/Smoke.m -framework AppKit -framework ApplicationServices -framework CoreImage -framework CoreMedia -framework CoreVideo -framework ScreenCaptureKit -framework Metal -framework QuartzCore -framework CoreGraphics -o target/mac-smoke
target/mac-smoke
```

原生检查使用合成 IOSurface 图像，验证九处裁剪的像素、快照通道、原生浮窗和订阅释放。它不读取桌面，也不验证 ScreenCaptureKit 在 EVE 中的实际回调。

## 单实例与快捷键

同一 Mac 用户下的新版普通包和验收包共用一个实例锁。启动时先尝试锁定 `~/Library/Application Support/io.eveopreview.rs/instance.lock`，再检查两个应用标识对应的 Tauri 单实例套接字。若已有实例，通知已有面板后退出，跳过快捷键和捕获初始化。文件可以保留，进程退出时系统自动释放文件锁。无需手动删除锁文件。

关掉面板后应用可能还在菜单栏运行。切换普通版和验收版时请先在菜单栏点「退出」。已经运行的早期版本可由新版检测到，但旧版主动启动时不认识另一个应用标识。两个入口都应使用新版。

## 双客户端验收包

使用独立标识 `io.eveopreview.check` 和临时角色配置。只在本地测试时启用，普通开发包不包含验收命令。以下命令适用于本机只有一个可用 Apple Development 身份的情况。请在本机终端执行签名，以便钥匙串显示确认框。重复构建时保持签名身份、应用标识和启动路径一致。首次从临时签名切换后可能需要重新授权。

```sh
cd frontend
pnpm tauri build --debug --bundles app --no-sign --features mac-acceptance --config tauri.acceptance.conf.json
cd ..
app="target/debug/bundle/macos/EVE Preview Check.app"
codesign --force --sign "Apple Development:" "$app"
codesign --verify --strict "$app"
open "$app"
```

在「客户端」确认两项权限和两个不同的已登录角色。暂停游戏操作后点「开始验收」。程序依次按队列深度 3 和 5 测试，每轮先隐藏窗口、确认旧流释放，再创建新流。记录整窗尺寸，在第一路临时创建两个 ROI，分别请求两路快照，检查整窗与 ROI 共存、关闭第一个整窗、全部隐藏、恢复两路预览。随后在深度 5 下交替切换前台 20 次，核对实际焦点和高亮。点击「暂停」可中止后续步骤。结束后恢复验收包的临时布局，焦点可能停在最后一个被激活的客户端。

`initial` 依次记录每路实际图像宽、高、队列深度、配置更新次数和已绘制的 ROI 数量。`probe` 的 `pixels` 来自最后收到的有效图像。第一路开启 ROI 后应为原尺寸，第二路快照完成后应回到缩小尺寸。核对 `changes` 避免切换前台或移动浮窗时重复更新。默认深度保留 5，比较时结合首帧、持续绘制和待绘帧替换次数。

每次启动会重建 `~/Library/Application Support/io.eveopreview.check/acceptance.log`，只记录权限掩码、窗口数量和尺寸、帧率、资源计数、快照结果和切换结果。日志不包含角色名或截图。核对每个阶段的实际绘制速率及画面内容，不能仅凭 `completed=true` 判定预览正常。此检查经由应用切窗接口发起，点击和系统快捷键仍需另测。

`native_panel` 的 `menu_and_subscription` 检查两路整窗在快照前后是否均为可见的原生面板、能构建菜单且保持同一订阅。实际鼠标点击、拖动和弹出菜单仍需手动验证。核对 WebKit 进程归属时，分别统计主面板和浮窗数量，避免把其他应用计入。

验收日志中的 `rate_after` 表示前两次切换后的采样，`source` 是本轮固定的窗口序号。系统帧率只计 ScreenCaptureKit 的完整新帧，输入帧率统计主线程实际接收的有效图像。替换次数依次为主线程接收前和绘制前的丢弃数。比较同一窗口切换前后的在屏状态、系统帧率、输入和绘制，避免把没有新画面的空闲回调当作新帧。离屏状态本身不能确定窗口所在空间。

恢复预览时，验收包在约 1 秒和 2.1 秒各读取一次 `restore_ms`。从解除隐藏开始计时，`first_ms` 为第一次收到 GPU 绘制完成通知的时间，尚未绘制时为 -1。`draws` 是本次恢复后的累计绘制数。两路均需在第二次检查前完成绘制。首次绘制和实际显示器呈现之间仍可能有延迟。

切窗记录 `timing` 中的数值均为从请求开始算起的毫秒数。`validated_ms` 表示完成目标检查，`sent_ms` 表示应用激活调用返回，`ax_return_ms` 表示辅助功能置前调用返回，`front_ms` 表示首次观察到目标进程在前台。未执行的步骤记为 0。最终的 `elapsed_ms` 包含焦点检查。各项不相加，比较跨空间切换时单列首次激活。

## 实机验收

每项记录系统版本、实际角色数量、窗口模式、是否获焦、画面是否刷新及失败原因。不要向仓库提交角色名、快照和日志。

1. 使用两个客户端，分别测试同桌面完全遮挡、两个空间、Mission Control 中可见的独立全屏空间。跨空间需覆盖启动时发现和运行中移入。游戏若无法进入原生全屏，记录阻塞，保留该项未通过。
2. 每种模式分别用点击、角色直达、分组循环往返切换 10 次，检查实际焦点与高亮一致，其他角色不被激活。覆盖录入冲突、撤销权限、最小化、关闭、换角及切换分辨率。
3. 同一角色开一个预览和两个 ROI。检查四角、中心、倍率和 Retina 清晰度。关闭整窗后 ROI 仍刷新，关闭全部后流归零。重新获取快照，检查成功、超时和取消后资源释放。重启核对布局、锁定和帧率。
4. 4 开、6 开分别固定场景和画质，依次关闭浮窗、仅整窗、每角色增加一个 ROI。每档预热后测 5 分钟，6 开混合负载再测 30 分钟。记录前台游戏帧率、CPU、GPU、内存、切换耗时和各路刷新率。「应用设置」列出最近采样间隔内的捕获输入速率、各浮窗平均 GPU 绘制完成速率和被新帧替换的等待帧数量。这些值不等于显示器刷新率或游戏源帧率。
