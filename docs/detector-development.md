# 接入本地检测器

实际游戏画面的注册和框选步骤见[矿枪和仓库检测器](eve-detectors.md)。

## 运行示例

从仓库根目录执行，需 uv 和 Python 3.12 或更新版本。

```powershell
uv --directory detectors/mock sync
uv --directory detectors/mock run python -m unittest
uv --directory detectors/mock run main.py
```

最后一条用于手工调试，粘贴[协议示例](detector-protocol.md)中的 describe 和 detect 单行请求即可。按 Ctrl+C 退出。桌面程序会自行启动进程。

1. 在「检测器管理」注册检测器，名称任意，命令填 uv，参数数组填 `["run","main.py"]`，工作目录填本机 `detectors/mock` 的绝对路径。保存后启用。仅运行可信程序，注册命令拥有当前用户权限，可以访问送检图片。
2. 在「ROI 设置」框选并保存区域。展开「关联检测器」，添加已注册的检测器。取消区域前的显示勾选仍可继续监控。
3. 选择场景并保存参数，点击「测试已保存参数」查看送检图片、参数和原始响应。单帧测试绕过变化门控，不修改正式指标。排查异常时查看检测器管理中的进程日志。
4. 在「状态监控」显示置顶面板。按住 Alt 拖动移动面板，右键管理 A/C 模式、表头、编辑和适应内容，拖动边缘调整大小。锁定后禁止移动和缩放。点击角色切窗。面板隐藏时继续监控，暂停监控会释放无其他消费者的 WGC 会话。托盘也能切换面板显隐。
5. 对静止区域测试动态指标时，将帧差阈值设为 0。相同检测器、指标和列别名会跨角色合并；同一角色重复使用时，指定不同别名以获得稳定列名。

## Mock 场景

| mode | 行为 |
|---|---|
| fixed、multiple | v1 输出原有五种类型。v2 增加计数、逐格状态、数量分段和剩余时间。multiple 的第四格未知 |
| dynamic、random | 进度随请求变化，或随机改变严重程度 |
| pulse | 每七次请求出现一次瞬时异常 |
| slow | 按 delay 毫秒延迟，超过超时将重启 |
| invalid_json、wrong_id、crash | 故意输出非法响应、错误 ID 或退出 |
| uncertain | 返回低置信度，面板显示未知 |

故障场景会影响同进程所有关联。测试后恢复 fixed 或 dynamic，如已停止请点击重启。

## 实现自己的模块

参考 [Python 示例](../detectors/mock/main.py) 实现握手和检测分支。通过独立项目管理依赖。保持指标 id 稳定，使用不同参数支持多个关联。输出到 stdout 前序列化为一行并刷新，将诊断写入 stderr。处理失败时返回带原请求 ID 的错误。更改声明后重启检测器并检查关联参数。主程序不附带 Python，也不代为安装第三方依赖。

## 选择参数作用域

同一方案必须一致的参数可用 `shared`，随角色或画面变化的参数用 `local`。一般阈值可省略 scope 或声明 `overridable`。详见[协议](detector-protocol.md)。

```json
{"id":"count","label":"数量","type":"integer","min":1,"max":8,"default":2,"scope":"local"}
```
