# 真实音频后端接入实现清单

更新日期：2026-06-11  
负责人：Hubble（跨平台音频工程师）  
目标读者：Sartre（软件架构师）

## 1. 接入前置顺序

1. 增加统一 `PermissionObservation`，保留旧 `PermissionState` 仅作兼容投影。
2. 定义 Rust 所有权的 `AudioFrame` / `AudioPlane` 和有界 `FrameSink`。
3. 定义结构化 `BackendEvent` 与有界/非阻塞 `EventSink`。
4. 将后端生命周期返回值改为逐来源报告。
5. 引入 `RecordingEngine`，负责队列、同步观测、分段协调器和每轨 writer。
6. 修复 RecordingService 与持久化双提交失败路径。
7. 补齐片段/文件 DTO 的来源、派生、诊断与恢复字段。
8. 完成模拟测试后，才接入只读平台能力；真实采集需另行确认。

统一权限静态映射探针已位于 `experiments/probes/audio-permission-contract` 并验证通过。

门禁不得统一写成 `permission == granted`：Windows loopback 的正确权限状态是 `not_applicable`，其可用性由 loopback API 与 render 端点共同决定。

## 2. 最小领域类型

```text
PermissionObservation
  state
  can_request_from_app
  may_require_app_restart
  stable_reason_code

AudioFrame
  track_role
  source_timestamp
  monotonic_host_time
  frame_count
  sequence_number
  flags
  format
  owned_planes

BackendEvent
  kind
  track_role
  monotonic_host_time
  stable_reason_code
  retryable
  source_can_continue

SourceLifecycleResult
  track_role
  state
  stable_reason_code
  retryable
  last_source_timestamp

LifecycleReport
  source_results
  all_requested_sources_succeeded
```

## 3. 后端端口建议

```text
capabilities() -> BackendCapabilityReport
list_devices() -> DeviceListResult
preflight(config) -> StartPreflight
start(config, frame_sink, event_sink) -> LifecycleReport
pause() -> LifecycleReport
resume() -> LifecycleReport
stop() -> LifecycleReport
```

规则：

- 双源 start 只有两个来源均 started 才成功。
- sink 必须非阻塞；队列满产生计数和事件。
- 平台借用指针必须在回调/取包返回前复制。
- 平台层不写 WAV、SQLite、SHA-256，不发 Tauri 事件。

## 4. RecordingEngine 边界

```text
RecordingEngine
  FrameRouter
  SynchronizationObserver
  SegmentCoordinator
  microphone SegmentWriter
  system SegmentWriter
  optional MixedPreviewCoordinator
```

职责：

- 按有效录音时长协调统一逻辑片段边界。
- 保存每轨原始时间戳、帧数、丢帧、包缺口和格式变化。
- 片段 writer 安全关闭后把完成事实交给应用层提交。
- 在 5/15/30 分钟生成同步观测数据。
- 不直接决定 RecordingService 状态或发送 UI 事件。

## 5. RecordingService 双提交清单

需要为以下每个边界定义补偿/恢复结果：

| 操作 | 后端结果 | 持久化结果 | 必须结果 |
| --- | --- | --- | --- |
| start | 成功 | 失败 | 尽力停止所有源，内存 `failed`，留下恢复事实 |
| pause | 成功 | 失败 | 不显示仍正常录音；报告状态分裂并安全停止/恢复 |
| resume | 成功 | 失败 | 不显示仍暂停；报告状态分裂并安全停止/恢复 |
| stop | 尚未调用 | `→stopping` 失败 | 仍执行紧急物理停止，逐源报告结果，进入明确 `failed` |
| stop | 成功 | `→stopped` 失败 | 物理已停止，进入可恢复 `failed`，持久化恢复事实 |

持久化失败不能通过回滚物理音频流假装事务一致，必须有明确补偿和恢复事实。

当前 `RecordingService` 已覆盖开始阶段三类持久化失败与停止阶段两类持久化失败的状态观察测试；但 `→stopping` 失败路径会在调用后端停止前返回。Sartre 接入真实后端前，应优先把该路径改为“状态提交失败也继续紧急停止”，并用可计数的 fake backend 验证 `stop()` 确实被调用一次。

## 6. 分段与文件提交

1. 会话和片段配置在开始时冻结。
2. `create_writing_bundle` 原子创建逻辑片段与必需原始轨。
3. writer 写 `.part`，关闭、刷新、修复头、原子改名。
4. 记录来源设备、格式、帧数、时长、大小和 SHA-256。
5. 必需轨全部完成后，片段与会话有效时长同事务提交。
6. 提交后才发送 `segment-finalized`。
7. `mixed_preview` 后台派生并带来源 manifest，不阻塞原始片段 ready。

## 7. 平台差异

| 概念 | macOS | Windows |
| --- | --- | --- |
| 麦克风 | AVAudioEngine/Core Audio | WASAPI capture endpoint |
| 系统音频 | ScreenCaptureKit audio | WASAPI render loopback |
| 单调时间 | PTS + host time | device position + QPC position |
| 权限特殊值 | restricted、模糊 preflight | loopback not_applicable |
| 设备事件 | Core Audio/SCK 中断 | IMMNotificationClient |

平台差异必须在适配层映射到同一 Frame/Event/Lifecycle 类型。

## 8. 无真实录音的最小验收

- 合成多平面帧可复制并经过有界队列。
- 队列满不阻塞生产回调。
- 双源第二源启动失败返回整体失败和逐源结果。
- backend 与持久化各阶段失败均有状态一致性测试。
- restricted、模糊 preflight、not_applicable、unknown 权限映射测试通过。
- Windows loopback `not_applicable + render available` 可通过来源门禁；render unavailable 时因来源不可用拒绝。
- 合成时间戳能计算 200/100/250 ms 门槛。
- 分段协调器用合成帧验证暂停不计时和 5/10 分钟边界。

完成这些静态/模拟门禁后，再分别接入 macOS 与 Windows 真实后端。

平台中立同步与分段判定探针位于 `experiments/probes/audio-timing-contract`；它固定整段边界属于下一片段，并验证 30 分 30 秒默认分段对应前三个完整片段和末段。

平台中立音频引擎边界探针位于 `experiments/probes/audio-engine-boundary-contract`；它已用合成数据验证借用多平面复制、有界 sink 溢出事件、逐来源生命周期和 stop/drain 摘要。该结果不代表 Rust 产品代码已经实现这些类型。

## 9. 最新骨架状态

已存在：

- RecordingService 可注入持久化端口。
- 原子初始片段 writing bundle。
- start/pause/stop 纯后端失败基础测试。
- 开始与停止持久化阶段失败的基础状态观察测试。
- 结构化快照与模拟故障。
- 待恢复记录扫描入口。

仍需实现：

- `PermissionObservation` 与准确 UI 映射。
- frame/event sink。
- 逐来源生命周期报告。
- SynchronizationObserver 与 SegmentCoordinator。
- 后端成功、持久化失败的双提交补偿测试。
- `→stopping` 持久化失败后仍执行紧急物理停止的调用验证。
- 文件/片段来源、派生、诊断与恢复字段完整读写。

## 10. Sartre 可直接实施的最小批次

### 批次 A：只加领域合同，不接真实平台

- 新增 `PermissionObservation`、`StartPreflight`、`AudioFrame`、`AudioPlane`、`BackendEvent`、`SourceLifecycleResult`、`LifecycleReport`。
- `AudioFrame` 必须拥有 plane 数据；任何原生借用指针不得进入领域层。
- `BackendEvent` 明确区分 `packet_gap` 与 `queue_overflow`。
- 用合成值覆盖 restricted、模糊 preflight、Windows loopback not_applicable 与 unknown。

验收：纯 Rust/静态测试通过；没有权限 API、设备激活或采集调用。

### 批次 B：加入 RecordingEngine 内部边界

- 提供有界、非阻塞 `FrameSink` / `EventSink`。
- 加入 `SynchronizationObserver`，消费两轨时间戳并生成 5/15/30 分钟观测。
- 加入 `SegmentCoordinator`，只按有效录音时长协调逻辑片段。
- writer 完成后返回结构化文件事实，不直接写仓储。

验收：合成多平面帧、队列满、暂停不计时、分段边界和同步门槛测试通过。

其中拥有帧复制、队列满和逐来源 stop/drain 语义已有平台中立 C 探针；Rust 实现仍需相同矩阵的单元测试。

### 批次 C：改造 RecordingService 生命周期

- `preflight/start/pause/resume/stop` 接收或返回逐来源报告。
- 双源 start 半成功必须补偿停止已启动来源。
- pause/resume 保存暂停前状态并处理后端成功、持久化失败。
- `→stopping` 持久化失败后仍执行紧急停止；stop 报告包含逐来源 drain 与保留数据事实。

验收：可计数 fake backend 证明每条补偿路径调用次数、最终状态和恢复事实。

### 批次 D：最后接真实平台适配器

- macOS 仅把 ScreenCaptureKit/Core Audio 借用样本复制进统一 sink。
- Windows 仅把 WASAPI 包、QPC/device position 和设备事件映射进统一合同。
- 平台适配器不得写 SQLite、分段、混音或发送 UI 事件。

验收：先做类型/链接和只读能力检查；真实权限请求与采集必须另行批准。
