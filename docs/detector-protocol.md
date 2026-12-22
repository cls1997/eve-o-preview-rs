# Detector 协议 v1

## 可选的圆环标定

能力声明可增加 `"calibration":"geometry"`，指向一个默认值为空串的 string 参数。参数的 `editor:"circles"` 启用内置圆环编辑器，`count_from` 可指定数量参数名，`min_radius`、`max_radius` 与 `margin` 分别限制半径和圆心到边缘的最小距离倍率。各坐标以 ROI 左上角像素中心为 (0,0)，单位为原始物理像素。

空串表示需要自动定位。成功响应可以附加如下对象，每个三元组依次为 X、Y、半径。

```json
{"calibration":{"width":144,"height":55,"circles":[[42.5,27.5,21],[96.5,27.5,21]]}}
```

首次正式检测返回有效指标后，主程序按关联和采集代次缓存该对象的 JSON 字符串，后续自动填入指定参数。显式保存的参数优先。缓存上限 8192 字节，不跨代复用。声明标定时单帧请求附加 `"debug":true`，响应可另带同结构的 `suggestion` 表示重新定位建议。单帧请求不改运行缓存。前端仅绘制内置 SVG 图元，不接受外部代码。未声明此扩展的检测器维持原流程。

主程序为每个启用的注册项启动一个常驻进程。双方使用 UTF-8 JSON Lines，一行一个对象，每次发送后立即刷新。stdout 仅用于协议，stderr 用于诊断。每个进程串行处理请求，必须原样返回字符串 request_id。每条响应含换行最多 1 MiB。默认超时 2000 ms，包含写入和读取。进程退出、超时、乱码或错误 ID 会触发重连。连续失败五次停止，手动重启可恢复。

## 能力声明

主程序在每次启动时发送

```json
{"type":"describe","protocol_version":1,"request_id":"hello"}
```

响应示例

```json
{"type":"description","protocol_version":1,"request_id":"hello","name":"Example","version":"1.0.0","description":"示例","parameters":[{"id":"level","label":"等级","type":"enum","options":["low","high"],"default":"low"}],"metrics":[{"id":"ratio","label":"进度","type":"progress","min":0,"max":100,"unit":"%"}]}
```

两个数组都必填，可以没有参数，至少声明一个指标。各数组内 id 为唯一非空字符串，label 为界面显示文本。声明仅提供数据，不能执行脚本或插入 HTML。

| 声明 | 类型与约束 |
|---|---|
| 参数 | string、boolean、integer、number、enum。必须有同类型 default。enum 提供字符串数组 options，默认值属于该数组。 |
| 指标 | text 与 status 使用字符串，boolean 使用布尔值，number 与 progress 使用数字。可指定 unit。 |
| 数值范围 | 可给出 min 和 max，包含边界。progress 必须同时提供且 min 小于 max。 |

## 单个 ROI 检测

```json
{"type":"detect","request_id":"42","roi_id":"region-1","timestamp_ms":1735689600123,"image":{"format":"png_base64","width":1,"height":1,"data":"iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII="},"params":{"level":"low"}}
```

图像是原始客户区物理像素的 PNG，Base64 无前缀。时间为采集时的 Unix 毫秒时间。params 包含合并默认值后的关联参数。roi_id 只在所属角色内唯一，不能据此跨角色关联。主程序管理角色映射，协议不包含角色名和窗口句柄。

```json
{"type":"result","request_id":"42","status":"ok","metrics":[{"id":"ratio","value":87.5,"severity":"warning","confidence":0.96}]}
```

成功时每个声明的指标恰好返回一次。severity 允许 normal、info、warning、critical、unknown。confidence 必须在 0 到 1 之间。低于 0.5 或显式 unknown 会立即清空该指标。数值实时显示，离散值和严重程度默认连续三次一致后确认。

无法生成有效指标时可返回

```json
{"type":"result","request_id":"42","status":"error","error":"画面不可用"}
```

检测失败清空该关联的候选状态。停用、换角、重启或关联变更会使旧结果失效。发送侧每个关联最多保留一个最新待检任务。静态画面在心跳到达后再次发送，防抖候选确认期间继续采样。

## 参数作用域（v1 可选扩展）

`description.parameters[]` 可声明 `scope`。省略时为 `overridable`，其他未知值会导致握手失败。未加入检测方案的关联直接设置自己的值。

| scope | 加入方案后的行为 |
|---|---|
| shared | 方案统一管理，角色只读。不能通过批量修改成员覆盖。 |
| overridable | 默认继承，取消勾选后可设独立值。即使与方案值相等也保持覆盖。 |
| local | 每个关联独立保存，不进入方案或批量表单。 |

`calibration` 指向的参数和 `editor="circles"` 始终按 local 处理。检测请求仍只发送最终参数值。作用域改变后请重启检测器重新握手。改为 shared 时旧覆盖失效，改为 local 时保留各关联已有值。
