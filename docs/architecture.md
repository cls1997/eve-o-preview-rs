# EVE-O Preview RS v0.2.0 架构设计

Rust 主程序和 Tauri 配置位于仓库根目录，React 控制面板和 Windows 浮窗界面位于 `frontend/`。Windows 全局预览及独立 ROI 浮窗均使用 DWM。WGC 按需提供快照与检测像素。Mac 开发版的整窗预览和 ROI 使用 AppKit 原生浮窗，事件与绘制实现位于 `src/platform/mac/`。

## 职责与数据流

```text
EVE 客户区 → DWM ┬─ 全客户区 → 全局预览
                  └─ rcSource → ROI 独立浮窗
框选器请求 → Rust 校验角色与窗口 → WGC 新帧 → 释放快照引用 → 二进制快照
共享 WGC → ROI 裁切 → Binding 门控与队列 → Detector → 指标状态 → Dashboard
```

Tauri v2 承载 React、TypeScript、Zustand、Tailwind CSS 和 shadcn/ui。Rust 使用独立管理线程和 Tauri 异步运行时管理后台任务，thiserror 区分错误，tracing 记录诊断信息。系统操作集中在平台适配层。Windows 使用 windows 和 windows-capture，WGC 直接请求 RGBA8，Rust 依据行跨度复制原始快照，仅送检时编码 PNG。macOS 开发版使用 ScreenCaptureKit、Metal 和辅助功能。[Mac 端说明](macos.md)列出了平台差异、构建及验收方法。

| 接口 | 职责与生命周期 |
| --- | --- |
| `WindowEnumerator` | 枚举游戏窗口，获取标题、进程和真实前台窗口 |
| `WindowSwitcher` | 请求激活一个 WindowId，核实结果并报告失败 |
| `WindowCapturer` | 按需启动捕获，报告尺寸变化、停帧和关闭，取消后释放会话 |
| `OverlayRenderer` | 创建、更新、显示、隐藏、销毁预览及 ROI 宿主 |

## Windows 预览路径与资源管理

- **DWM 显示**。每个可见浮窗注册一张客户区缩略图。全局预览按整个客户区推导外框比例。按边框物理宽度同步裁去目标边缘和相应源像素（取最近整像素），不将完整画面挤入内框。默认行距至少为最高预览高度加 8，保留已有布局坐标，ROI 用 DWM_TNP_RECTSOURCE 指定半开区间。源矩形改变时即使目标尺寸不变也更新。预览宽度按逻辑像素换算，ROI 目标尺寸为源像素乘倍率。隐藏、暂停、换源或销毁时释放缩略图。刷新由系统控制，失败报告错误，不自动切换为持续捕获。
- **WGC 快照**。主面板获取或刷新时验证角色、窗口及最小化状态。同源请求共享捕获会话。工作线程取请求后的新帧，释放本次引用后返回二进制数据。启动失败、等待超时（4 秒）、暂停、窗口变化或退出均清理请求。浮窗不请求帧。
- **兼容性**。旧 preview.backend（包括 wgc）读取时忽略，保存时移除。preview.fps 只控制 WGC 回调采样，与 DWM 无关。检测与快照共享同源会话，最后一个消费者离开后释放。

### Tauri 接口边界

| 操作 | Tauri 命令 |
| --- | --- |
| 角色与切窗 | `status`、`bind`、`action` |
| WGC 快照 | `frame`（仅主面板单帧） |
| ROI 模板、布局和设置 | `save`、`view`、`overlay_action` |
| 快捷键录入 | `record_shortcut`、`stop_recording` |
| 监控与调试 | `monitor`（status、pause、restart、test、debug） |

监控界面每 400 ms 读取指标和进程摘要。仅单帧调试时通过 debug 按关联读取最近一次测试图片。主面板每 700 ms 读取状态，浮窗约每 200 ms 更新元数据，edit-roi 事件负责跳转到编辑器。前端传递内部 ID，后端验证映射是否仍有效。DWM 宿主直接由系统合成，不调用像素拉取接口。

## 角色与焦点

1. 通过每秒一次的枚举和约每 60 ms 的前台查询发现 `exefile.exe` 的游戏主窗口，排除工具自身窗口。以进程实例和窗口句柄跟踪生命周期，生成仅在本次运行有效的 WindowId。
2. 对标题分隔符兼容短横线和长破折号，保留角色名本身。未登录时显示 Client 01 等临时编号。登录、换角或标题改变后重新绑定持久角色 ID，恢复布局和快捷键。无法确定身份时允许手动修正，冲突时停止自动绑定。
3. 点击或按快捷键时重新验证目标。按自定义角色顺序轮换并跳过离线角色。使用 [SetForegroundWindow](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setforegroundwindow) 请求激活，以实际前台窗口为准。失败提示用户，不伪造高亮。
4. 前台为游戏时立即显示并高亮。焦点转到本工具浮窗、编辑器或主面板时保持显示。其他应用持续占据前台 200 ms 后隐藏，延迟结束前再次核实焦点。

## ROI 与 DPI

使用客户区原始像素，不含边框和阴影。编辑器先扣除居中留白、平移和缩放，再按原始宽高归一化。NormRect 的 x、y、w、h 必须为有限数，宽高为正，矩形在单位正方形内。计算时处理浮点舍入，裁切边界限制在有效像素范围。

```text
left = floor(x × W)       right  = ceil((x + w) × W)
top  = floor(y × H)       bottom = ceil((y + h) × H)
裁切范围 [left, right) × [top, bottom)
```

1× 时每个源像素占一个显示器物理像素。外框、拖拽和吸附使用桌面逻辑坐标。保存显示器标识及相对工作区位置，断屏时移回可见工作区。模板复制后生成独立实例，编辑副本不影响来源。

## 配置持久化

在 Windows 已知文件夹「文档」下的 `EVE-O Preview RS` 目录中用 **serde + TOML** 保存十份用户配置。以下是格式示例，角色名、快捷键和坐标仅用于演示。首次启动不创建示例角色或注册示例热键。

### settings.toml

```toml
schema_version = 1

[preview]
width = 320
fps = 10
display_fps = 15 # 仅 macOS 的预览及 ROI 显示上限，允许 1 至 60
always_on_top = true
show_character_name = true
hide_when_inactive = true
hide_delay_ms = 200

[highlight]
enabled = true
color = "#22C55E"
width = 2

[layout]
grid_enabled = true
grid_size = 8
edge_enabled = true
edge_distance = 8
locked = false

[roi]
default_scale = 1.0

[application]
close_to_tray = true
```

### characters.toml

```toml
schema_version = 1


[[characters]]
id = "pilot-a"
name = "Pilot A"
preview_enabled = true

[[characters.rois]]
id = "cargo-a"
name = "矿舱容量"
enabled = true
scale = 1.0
rect = { x = 0.721, y = 0.815, w = 0.164, h = 0.032 }
```

### roi-templates.toml

```toml
schema_version = 1

[[templates]]
id = "cargo"
name = "矿舱容量"
rect = { x = 0.721, y = 0.815, w = 0.164, h = 0.032 }
```

### layouts.toml

```toml
schema_version = 1

[[overlays]]
character_id = "pilot-a"
kind = "preview"
monitor = "display-1"
x = 16
y = 16
width = 320
locked = false
unlocked = true

[[overlays]]
character_id = "pilot-a"
kind = "roi"
roi_id = "cargo-a"
monitor = "display-1"
x = 16
y = 208
locked = true
```

预览和 ROI 的单窗设置优先于全局设置，布局方案也保留此设置。`locked = true` 表示单独锁定，`unlocked = true` 表示单独解锁。两者均默认 false，此时跟随全局。旧配置缺少 unlocked 时保持原行为。右键菜单固定显示「解锁」「锁定」「跟随全局」，勾选表示当前模式。

选择「跟随全局」，清除两个锁定标记，立即采用当前全局锁定状态。

### hotkeys.toml

```toml
schema_version = 1

[[accounts]]
id = "account-a"
name = "账号 1"
members = ["pilot-a"]
shortcut = "Ctrl+Alt+2"

[global]
toggle = "Ctrl+Alt+T"
lock = "Ctrl+Alt+L"

[characters]
"pilot-a" = "Ctrl+Alt+1"
```

### rotation.toml

```toml
schema_version = 1

[[groups]]
id = "alpha"
name = "组 1"
members = ["pilot-a"]
previous = "Ctrl+Alt+Left"
next = "Ctrl+Alt+Right"
```

### profiles.toml

```toml
schema_version = 1
current = "双屏"

[[profiles]]
name = "双屏"
locked = false

[[profiles.entries]]
enabled = true
scale = 1.0
[profiles.entries.layout]
character_id = "pilot-a"
kind = "preview"
x = 16
y = 16
width = 320
locked = false

[[profiles.entries]]
enabled = true
scale = 2.0
[profiles.entries.layout]
character_id = "pilot-a"
kind = "roi"
roi_id = "cargo-a"
x = 16
y = 208
locked = true
```

配置保持 schema_version = 1。网格为正方形，旧版 grid_x 和 grid_y 取较小值迁移为 grid_size，默认边长 8。拖动中读取系统光标物理坐标并更新窗口位置，松手再吸附。边框内绘，外框宽高与边框粗细无关。贴边默认关闭，开启后按目标屏幕缩放距离，选择最近的可见浮窗边缘，仅命中的轴优先贴边。旧 cycle_order 不导入，旧前后切换键迁入空组。仅手动加入的角色参与组内轮换，离线和身份冲突时跳过。角色直达和全局操作分别使用 hotkeys.toml 中的 characters 与 global 表。轮换组按键随组保存。账号共用键使用 hotkeys.toml 的 accounts 数组，每个角色最多属于一个账号组。只有唯一在线且无冲突的成员可以被激活。账号组与轮换组相互独立。勾选角色或并入另一账号组时，合并双方组键和成员直达键。只有一个键时自动继承，多个不同键时由用户选择，取消不写入。确认后一次保存目标组、移除来源组并清除成员直达键。移出成员不恢复旧键。

current 指上次保存或加载的方案。工作布局单独保存，修改后不会自动覆盖方案。全局临时隐藏、暂停、捕获设置、组和 ROI 内容不随方案切换。离线角色按 ID 恢复，已删除的实例跳过。

角色引用统一使用稳定 ID，热键界面展示角色名称。预览宽度按源比例推导高度，ROI 尺寸由原图和倍率推导。每份配置独立校验版本和字段，新增可选字段使用 `serde(default)`。保存时防抖写入同目录临时文件，再原子替换。损坏文件保留并提示恢复，禁止静默覆盖更高版本。窗口句柄、PID 和图像不写入配置。

## 上游参考

参考 EVE-O-Preview 的 [进程监控](https://github.com/NekoLi3/eve-o-preview/blob/HEAD/src/Eve-O-Preview/Services/Implementation/ProcessMonitor.cs)、[DWM 缩略图](https://github.com/NekoLi3/eve-o-preview/blob/HEAD/src/Eve-O-Preview/Services/Implementation/DwmThumbnail.cs) 和[窗口管理](https://github.com/NekoLi3/eve-o-preview/blob/HEAD/src/Eve-O-Preview/Services/Implementation/WindowManager.cs)。只借鉴单窗切换、窗口变化检测和缩略图生命周期，不同步或自动最小化其他客户端。

### 预览角色名称

使用归属于全局预览窗的 Win32 分层弹窗显示角色名称，避免网页文字被 DWM 缩略图覆盖。标签位于边框内左下角，不激活、鼠标穿透，随宿主移动和销毁。关闭名称、隐藏预览或打开菜单时移除。ROI 不创建标签。沿用 preview.show_character_name。

### 快捷键录入

主窗口按需创建录入通道。普通按键从聚焦页面的键盘事件组合，本应用已注册的按键由全局回调通过通道回填，录入期间不执行切窗等操作。失焦、关闭面板或结束录入时释放通道。录入或清除按键立即提交，按顺序读取最新配置并校验冲突。注册失败时保持原绑定，成功后按既有防抖机制写入 TOML。系统保留或被其他程序拦截的按键可能无法捕获。

## 通用监控

检测器以独立进程注册，启动时通过[协议 v1 / v2](detector-protocol.md)声明参数与指标。每个关联按角色 ID、ROI 实例 ID 和检测器 ID 选择输入和处理程序。指标按关联 ID 与指标 ID 隔离。每个进程串行消费各关联的最新任务。16×16 灰度采样与上次送检样本计算均方误差，阈值为零时不跳过。默认每 500 毫秒采样，静默心跳 10 秒。调试图片仅暂存于内存。

面板独立于预览布局。列由检测器 ID、指标 ID、别名组合，重复列追加关联 ID。全局暂停捕获也会暂停检测，面板暂停只影响检测。已有七份配置无需迁移，缺少以下文件时自动使用空注册表、空关联和隐藏面板。

### detectors.toml

```toml
schema_version = 1
[[detectors]]
id = "mock"
name = "Mock Detector"
command = "uv"
args = ["run", "--frozen", "main.py"]
working_directory = "D:/detectors/mock"
timeout_ms = 2000
enabled = false
```

### bindings.toml

```toml
schema_version = 1
[[plans]]
id = "plan-001"
name = "测试方案"
detector_id = "mock"
interval_ms = 500
debounce_count = 3
gate = 4.0
heartbeat_ms = 10000
[plans.params]
mode = "fixed"
ratio = 60.0

[[bindings]]
id = "binding-001"
plan_id = "plan-001"
overrides = ["p:ratio"]
character_id = "pilot-a"
roi_id = "cargo-a"
detector_id = "mock"
enabled = true
interval_ms = 500
debounce_count = 3
gate = 4.0
heartbeat_ms = 10000
[bindings.params]
mode = "fixed"
ratio = 80.5
```

同一检测器的多个关联可引用一个共享检测方案。加载和保存时，Rust 按 plan_id 解析方案，将生效值写入各关联。overrides 中的字段保留本地值，参数键使用 p: 前缀。退出或删除方案保留生效值。旧关联缺少 plan_id 时保持独立。Rust 在调度和保存时按在线检测器声明过滤 local、calibration 与 circles 字段，移除 shared 和 local 的覆盖标记。overridable 的覆盖标记由继承开关决定，与数值是否相等无关。ROI、浮窗、列别名和启停状态独立保存。

### dashboard.toml

默认 standard，compact 为极限紧凑。两者共用角色、位置、列顺序、显隐和表头。geometry 前两项是桌面物理位置，后两项为 A 的物理尺寸，compact_size 为 C 的物理尺寸。两种模式默认持续适应可见行列和表头，最小逻辑尺寸 120 × 36。仅在原生窗口收到 WM_SIZING 并结束交互后保存该模式的手动尺寸，移动和程序缩放不退出自动模式。旧配置缺少 auto_fit 时将标准列宽 140 迁移为 0，写回后不再迁移。opacity 是背景不透明度百分比。每列的 width 沿用旧版 A 列宽，compact_width 保存 C 列宽，0 表示采用类型推荐值。show_value 控制 A 模式的附加数值。

```toml
schema_version = 1
visible = false
locked = false
mode = "standard"
auto_fit = true
compact_auto_fit = true
header = false
opacity = 92
geometry = [80, 100, 416, 220]
compact_size = [274, 180]
order = ["pilot-a"]
columns = []
```
