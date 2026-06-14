# Windows WASAPI 静态合同与真机验证策略

更新日期：2026-06-11  
负责人：Hubble（跨平台音频工程师）

## 1. 路线决定

Windows 第一阶段使用两个独立 WASAPI shared-mode 来源：

- 麦克风：选择的 `eCapture` 端点。
- 系统音频：选择的 `eRender` 端点，以 `AUDCLNT_STREAMFLAGS_LOOPBACK` 捕获。

两源分别提供样本、device position、QPC position、格式和设备身份。Rust 统一层负责有界队列、同步观测、分段、写盘和状态机。

用户模式仍只有 `microphone_only` 与 `microphone_and_system`。system-only 仅作为诊断实验，不扩大产品模式。

## 2. 与统一 Rust DTO 的映射

| WASAPI 信息 | 统一 Rust 目标 |
| --- | --- |
| capture/loopback 来源 | `AudioFrame.track_role` |
| `GetBuffer` frame count | `AudioFrame.frame_count` |
| device position | 来源原始帧位置诊断 |
| QPC position | `AudioFrame.monotonic_host_time` |
| silent flag | 静音标记，不当作程序失败 |
| data discontinuity | `BackendEvent.packet_gap` |
| 应用有界队列满 | `BackendEvent.queue_overflow` |
| timestamp error | 稳定原因码与同步数据失效标记 |
| endpoint ID | 设备稳定 ID |
| `IMMNotificationClient` | 结构化设备事件 |

WASAPI 通常交付单个交错缓冲区，但进入 Rust 后仍使用统一 `AudioPlane` 列表。平台后端不得把数据指针带出回调/取包生命周期。所有 C ABI 指针均为调用期借用，Rust 必须在回调或原生函数返回前复制。

## 3. 权限与开始门禁

- 麦克风权限观察映射为统一 `PermissionObservation`。
- loopback 不使用麦克风权限，映射为 `not_applicable`；但 render 端点和 loopback API 仍必须可用。
- 每个 permission observation 同时提供 `can_request_from_app`、`may_require_app_restart` 和稳定原因码。
- 双源 `StartPreflight` 必须同时满足麦克风权限/设备与 render/loopback 来源。
- 录音中任一来源失效进入 `degraded`，第一阶段不自动切换端点。

## 4. 设备事件

`IMMNotificationClient` 事件不应直接改变活动设备，只发送：

- 默认 capture/render 端点变化。
- 端点增加、移除、状态变化。
- 关键属性变化。

事件进入 Rust 后，由 RecordingService 决定继续 `degraded`、安全停止或提示用户。平台回调不得写 SQLite 或发送 UI 事件。

所有 start/pause/resume/stop 操作必须返回逐来源生命周期报告。双源整体成功只在 microphone 与 system loopback 两个请求来源均成功时成立。

`packet_gap` 与 `queue_overflow` 必须独立：前者来自 WASAPI/设备时间线，后者来自应用侧有界 frame sink。两者都需包含来源、单调时间与稳定原因码。

## 5. 静态与真机验证边界

Mac 当前只运行：

```sh
./experiments/probes/windows-audio-contract/verify-interface.sh
```

这证明平台中立 ABI 可消费，不证明 Windows SDK、WASAPI 或 loopback。

2026-06-11 已在 Mac 重新执行并通过平台中立 ABI 验证；Windows SDK 类型探针仍未编译。

当前 Rust RecordingService 若继续要求系统音频权限必须为 `granted`，会错误拒绝 Windows loopback。真实 Windows 后端接入前必须切换到来源级 `StartPreflight` 门禁。

Windows 真机先编译无设备访问的 `windows_type_probe.cpp`，再在用户允许后分开实现/运行只读枚举、麦克风、loopback 和双源探针。真实采集前必须保留明确确认点。

## 6. 真机验收数据

除统一验收数据外，Windows 每轨额外记录：

- endpoint stable ID、data flow、默认状态和 mix format。
- 每包 device position、QPC position、frame count 和 flags。
- discontinuity、timestamp error、静音包和无包间隔。
- 默认端点变化与设备状态事件。
- 5/15/30 分钟相对偏差和 5 到 30 分钟新增漂移。

同步标准继续使用冻结门槛：每点不超过 200 ms，新增漂移不超过 100 ms，非预期连续缺音超过 250 ms 判失败。

## 7. 当前结论

静态合同已为 Windows 麦克风、loopback、时间戳、多缓冲统一模型、权限与设备事件定义明确边界。Windows SDK 类型编译和所有真实行为仍必须在 Windows 11 x64 真机验证，不得由 Mac 静态检查替代。

## 8. 仍可推进与真机阻塞项

已完成的合同代码：

- 平台中立帧、事件、权限 observation 和逐来源生命周期 DTO。
- Mac 上平台中立 C ABI 编译测试。
- 不含 COM 初始化、设备激活和取样调用的 Windows SDK 类型探针源码。
- Windows x64 Native Tools 编译命令。

仍未验收：

- `windows_type_probe.cpp` 的 Windows SDK/x64 编译。
- Windows 麦克风隐私状态的具体只读 API 与映射。
- 只读端点枚举、稳定 ID、mix format 和 render 端点可用性。
- `IMMNotificationClient` 实际回调到统一 BackendEvent 的映射。
- start/pause/resume/stop 逐来源报告的 Windows 实现。
- stop 逐来源 drain 完成、保留帧数和丢弃帧数报告。
- `packet_gap` 与 `queue_overflow` 独立计数和验收。
- 任何真实麦克风、loopback 或双源采集。

无 Windows 真机时可继续编写 DTO 映射和合成事件测试，但不得宣称 WASAPI 编译、设备枚举或录音验收完成。
