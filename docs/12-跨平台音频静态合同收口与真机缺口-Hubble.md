# 跨平台音频静态合同收口与真机缺口

更新日期：2026-06-12  
负责人：Hubble（跨平台音频工程师）  
边界：只汇总静态合同与真机缺口；不触发权限或真实录音

## 1. 当前结论

跨平台音频的权限、帧所有权、背压、逐来源生命周期、时间/分段和平台 ABI 路线已形成可重复静态合同。当前 Rust 产品骨架尚未实现这些统一音频领域类型，也没有真实 macOS/Windows 后端。

因此：

- **合同存在**不等于**产品代码已接入**。
- **Mac 上静态验证通过**不等于**Windows 编译通过**。
- **类型/链接通过**不等于**真实设备或录音通过**。
- REC-01 至 REC-16 的真实音频核心条件均未完成双平台验收。

## 2. 已完成的静态合同

| 合同 | 位置 | 静态验收 |
| --- | --- | --- |
| restricted、模糊 preflight、not_applicable、unknown 与旧 Rust 投影 | `audio-permission-contract` | 通过 |
| 200/100/250 ms 同步门槛、有效时长与分段边界 | `audio-timing-contract` | 通过 |
| 借用多平面复制、有界 sink、packet gap/queue overflow 区分、双源 start 聚合、逐来源 stop/drain 摘要 | `audio-engine-boundary-contract` | 通过 |
| macOS ScreenCaptureKit/Core Audio 类型、多缓冲 C ABI 与安全审计 | `macos-audio-contract` | arm64/macOS 13 类型链接通过；未运行采集 |
| Windows 麦克风/loopback DTO、QPC/device position 与事件 ABI | `windows-audio-contract` | Mac 平台中立 C ABI 通过；Windows SDK 未编译 |

统一回归入口：

```sh
./experiments/probes/verify-audio-static-contracts.sh
```

## 3. restricted 复核

P1-03 冻结规则保持有效：

- 权威 observation：`restricted`。
- `can_request_from_app=false`。
- `may_require_app_restart=false`。
- 原因码：`macos_microphone_restricted`。
- 当前四值 Rust 兼容投影：`Unavailable`，同时标记信息损失并拒绝开始。

静态映射与安全审计已通过。真实受管 macOS 返回 restricted、策略变化事件和产品 UI/状态机处理均未验收。

## 4. 与当前 Rust 骨架的差距

当前 `AudioCaptureBackend` 仍只返回 `Result<()>`，没有：

- `PermissionObservation` / `StartPreflight`。
- 拥有型 `AudioFrame` / `AudioPlane`。
- 非阻塞 `FrameSink` / `EventSink`。
- 区分 `packet_gap` 与 `queue_overflow` 的结构化事件。
- start/pause/resume/stop 逐来源生命周期报告。
- stop 逐来源 drain、保留帧数、丢弃帧数和最后时间戳摘要。
- `SynchronizationObserver` / `SegmentCoordinator`。

当前 RecordingService 仍存在 `→stopping` 持久化失败后跳过 `backend.stop()` 的风险；真实后端不得在该路径修复前接入。

## 5. REC 双平台验收缺口

| REC 范围 | 静态合同可证明 | 仍需真机/真实实现证明 |
| --- | --- | --- |
| REC-01/03 | 来源角色、帧和逐来源生命周期形状 | 麦克风/双源真实文件、格式、播放与 mixed-preview |
| REC-02/11 | 有效时长与分段边界算法 | 真实暂停不录音、真实 5/10 分钟切段和文件可播放 |
| REC-04 | 5/15/30 分钟门槛与 30:30 分段期望 | 双平台 30:30 双源同步、漂移、缺音与资源数据 |
| REC-05/15 | 逐来源失败/停止报告语义 | 真机设备断开、degraded、仍可用轨保留 |
| REC-07/08 | restricted、模糊 preflight、loopback not_applicable 映射 | 真实权限拒绝/恢复、Windows render/loopback 可用性 |
| REC-09/13/14 | stop/drain 与恢复事实所需字段 | 真实写入失败、磁盘不足、异常退出与文件恢复 |
| REC-12 | 生命周期报告和整体成功规则 | 并发/重复操作下真实后端和文件幂等 |
| REC-16 | 静音、packet gap、queue overflow 必须区分 | Windows/macOS 真实静音/无包行为 |

REC-10 属于界面与辅助技术验收，不由音频静态合同判定。

## 6. 可立即交给 Sartre 的实现顺序

1. 将权限 observation、frame/event 和 lifecycle 类型加入 Rust 领域层；只使用合成测试。
2. 实现拥有帧复制与有界非阻塞 sink；队列满产生 `queue_overflow`。
3. 实现逐来源 stop/drain 摘要，最后时间戳作为累计事实，不依赖队列仍有帧。
4. 实现 SynchronizationObserver 与 SegmentCoordinator，并复用现有时间探针门槛。
5. 修复 RecordingService 双提交补偿，特别是 `→stopping` 失败仍必须紧急停止。
6. 完成上述静态/模拟门禁后，再分别接平台适配器；真实权限和采集需明确批准。

## 7. 不得宣称已完成

- Windows SDK/WASAPI 类型编译、设备枚举或 loopback。
- macOS/Windows 真实麦克风或系统音频录制。
- 真实 restricted 场景。
- 30:30 双轨同步、真实分段、混音预览或恢复。
- REC-01 至 REC-16 双平台通过或 M1 音频验收通过。
