# 录音核心边界增量审计

更新日期：2026-06-11  
负责人：Hubble（跨平台音频工程师）  
审查对象：最新 `src-tauri` 持久化仓储、`RecordingService`、领域 DTO 与 macOS 音频合同  
边界：只提出建议，不修改 `src/` 或 `src-tauri/`

## 1. 审计结论

最新骨架已经统一 source mode、冻结分段值，实现持久化端口、原子初始片段 bundle、恢复待办扫描、结构化快照和基础失败注入测试；但真实音频后端接入前仍缺少一个关键中间层：**平台后端只负责来源生命周期和样本交付，RecordingService 负责会话状态，音频引擎/片段协调器负责队列、分段和提交，仓储负责持久化事实。**

`RecordingService` 已具备注入持久化的路径，但当前 App 仍明确使用无持久化的模拟服务。`AudioCaptureBackend` 仍只有无返回细节的生命周期方法。直接把 macOS 或 Windows 后端塞进当前 trait，会迫使平台层越界处理队列、SQLite、片段或 UI 状态。

## 2. PermissionState 映射

### 2.1 当前问题

当前 Rust 枚举只有：

```text
granted | denied | not_determined | unavailable
```

macOS 麦克风还可能返回 `restricted`。ScreenCaptureKit 的 `CGPreflightScreenCaptureAccess() == false` 不能区分“拒绝”与“尚未决定”，探针只能可靠输出 `not_granted_or_not_determined`。

将该值压扁为 `denied` 会错误提示用户；压扁为 `not_determined` 则可能反复建议请求权限。

### 2.2 建议模型

权限状态与能力/来源可用性分开：

```text
PermissionObservation
  state:
    granted
    denied
    not_determined
    restricted
    not_granted_or_not_determined
    unavailable
  can_request_from_app: bool
  may_require_app_restart: bool
  stable_reason_code: optional
```

映射规则：

| 原生结果 | Rust 状态 | 开始门禁 |
| --- | --- | --- |
| 麦克风 authorized | `granted` | 继续检查设备 |
| 麦克风 denied | `denied` | 拒绝需要麦克风的开始 |
| 麦克风 restricted | `restricted` | 拒绝开始；不可当成普通拒绝 |
| 麦克风 not determined | `not_determined` | 只在显式用户操作后请求 |
| ScreenCaptureKit preflight=true | `granted` | 继续检查 API/来源 |
| ScreenCaptureKit preflight=false | `not_granted_or_not_determined` | 双源不得开始；UI 提供显式授权动作 |

能力查询不得请求权限；权限状态不得跨进程永久缓存。

### 2.3 与当前 Rust `PermissionState` 的冻结兼容投影

当前 `PermissionState` 仍只有四值。它的 `Granted` 精确门禁目前会保守阻止其他状态开始，这是安全的；但它不能向 UI 准确解释 `restricted`、ScreenCaptureKit 模糊 preflight、Windows loopback `not_applicable` 或未知未来值。

P1-03 已在 `docs/11-P1-03-macOS-restricted权限映射冻结合同-Hubble.md` 冻结投影规则。不要继续把所有概念塞进单一枚举；优先增加 `PermissionObservation`，并暂时保留旧字段作为兼容投影：

| Observation | 旧 `PermissionState` 临时投影 | 是否允许开始 |
| --- | --- | --- |
| `granted` | `Granted` | 是 |
| `denied` | `Denied` | 否 |
| `not_determined` | `NotDetermined` | 否 |
| `restricted` | `Unavailable`，同时保留 reason=`restricted` | 否 |
| `not_granted_or_not_determined` | `Unavailable`，同时保留模糊 reason | 否 |
| `not_applicable` | 兼容投影为 `Unavailable`，同时标记必须走来源级 preflight | 视来源可用性决定 |
| `unknown` | `Unavailable`，同时保留 unknown reason | 否 |

临时投影只为兼容旧 DTO，不得作为长期领域事实。`restricted` 固定投影为 `Unavailable`、标记信息损失、保留稳定原因码且拒绝开始。静态映射测试位于 `experiments/probes/audio-permission-contract`。

### 2.4 当前 RecordingService 的跨平台冲突

当前双源门禁要求 `system_audio_permission == Granted`。这对 macOS 可作为保守门禁，但会错误拒绝 Windows loopback：loopback 权限语义是 `not_applicable`，是否可用应由 loopback API 和 render 端点状态决定。

建议把门禁改为来源级 `StartPreflight`：

```text
microphone.can_start =
  api_available && permission.state == granted && device_available

system.can_start =
  macOS: api_available && permission.state == granted
  Windows: loopback_api_available && permission.state == not_applicable && render_device_available
```

不能使用一个跨平台 `permission == granted` 条件判断所有来源。

### 2.5 建议测试方案

无需真实权限或设备：

| 合成输入 | 预期 |
| --- | --- |
| macOS microphone restricted | 不能开始；reason 保留 restricted；不建议重复请求 |
| macOS ScreenCaptureKit preflight=false | 不能开始；保持模糊状态；允许显式授权动作 |
| Windows microphone denied | 仅麦克风与双源均不能开始 |
| Windows loopback not_applicable + render 可用 | 不因权限字段拒绝双源 |
| Windows loopback not_applicable + render 不可用 | 双源拒绝，原因是来源/设备而非权限 |
| 未知未来枚举值 | 映射 unknown，默认拒绝开始，不 panic |

Rust 单元测试应分别验证平台映射函数与 `StartPreflight::can_start(source_mode)`，避免只测试最终错误文本。

## 3. 音频帧与后端事件接口

### 3.1 当前问题

当前 `AudioCaptureBackend::start(&StartRecordingRequest) -> Result<()>` 没有 frame sink 或 event sink，无法：

- 交付麦克风与系统轨 PCM。
- 保存 PTS、host/QPC time、帧数和格式。
- 统计包缺口、丢帧、静音和格式变化。
- 通知单源失效并进入 `degraded`。
- 量化冻结的同步门槛。

### 3.2 建议 Rust 所有权模型

原生回调中的所有指针只在回调期间有效。桥接回调首先复制成 Rust 拥有的数据，再尝试送入有界队列：

```text
Native borrowed packet
→ validate sizes/counts
→ copy every plane into owned AudioFrame
→ try_send(frame)
→ queue full: increment drop counter + send BackendEvent
```

建议领域类型：

```text
AudioFrame
  track_role
  presentation_time
  monotonic_host_time
  frame_count
  sequence_number
  flags
  format
  owned_planes

BackendEvent
  source_interrupted
  device_changed
  format_changed
  packet_gap
  queue_overflow
  stream_stopped
```

事件必须含稳定原因码、受影响来源、是否可继续和单调时间；不含原始异常文本、敏感绝对路径或音频内容。

### 3.3 建议后端端口

```text
preflight(config) -> StartPreflight
start(config, frame_sink, event_sink) -> StartCaptureReport
pause() -> PauseCaptureReport
resume() -> ResumeCaptureReport
stop() -> StopCaptureReport
```

`StartCaptureReport` 必须逐来源说明是否已启动。双源模式只有两源均启动才能提交 `recording`；不能把半成功返回当成成功后再立即 `degraded`。

## 4. 文件记录与仓储缺失字段

### 4.1 当前缺失

SQL 已定义但当前 `AudioSegmentFileRecord` 和仓储没有读写：

- `device_stable_id`
- `device_display_name`
- `derivation_manifest_json`
- 文件级 `recovery_status`
- 文件级 `recovery_reason_code`

因此当前仓储不能满足来源诊断与 `mixed_preview` 数据合同。`mixed_preview` 插入时缺派生清单还会被 SQL 拒绝。

`AudioSegmentRecord` 同样未表达 SQL 已有的：

- `pause_count`
- `dropped_frame_count`
- `interruption_json`
- 恢复状态与原因码

### 4.2 建议边界

- 平台后端只报告来源设备和事件，不构造数据库记录。
- 音频引擎在片段开始时冻结每轨来源设备信息，并创建 `writing` 记录。
- 写盘完成后由片段协调器填入格式、帧数、时长、大小和 SHA-256。
- 混音协调器只在源轨完成后生成受控 derivation manifest。
- 仓储 DTO 使用枚举/结构化 manifest，不接受任意 `file_role` 或任意 JSON 字符串。

### 4.3 已有原子性与后续约束

仓储现已有事务化 `create_writing_bundle`，初始片段会一次创建逻辑片段和必需文件记录。单独的片段/文件 `create_writing` 端口仍公开；后续真实分段轮转必须强制走 bundle，避免应用异常退出后只留下半套记录。

## 5. 开始、暂停、继续、停止失败一致性

最新骨架已解决：

- 单纯 `backend.start()` 失败后进入 `failed`，不再停在 `preparing`。
- 单纯 `backend.pause()` 失败时有效时钟保持活动。
- 单纯 `backend.stop()` 失败后进入 `failed`，不再停在 `stopping`。
- `create_preparing`、初始 bundle、开始状态提交失败均观察到 `preparing→failed`。
- 停止状态提交和最终停止状态提交失败均观察到 `stopping→failed`。
- 已增加上述基础 failure-injection 测试。

### 5.1 开始

当前已在后端启动前生成 session ID、创建会话目录，并可通过注入的持久化端口创建 `preparing` 会话与原子初始片段 bundle。

仍存在的问题：

- `create_preparing` 与 `create_writing_bundle` 失败现已进入 `failed` 并设置结构化 `last_fault`；但失败会话能否落库、可恢复事实如何持久化仍取决于失败点。
- 后端启动成功、SQLite `preparing→recording` 失败时会尝试停止后端并将内存置 `failed`，但 SQLite 可能仍是 `preparing`，需要明确恢复事实。
- 后端启动成功后的补偿停止仍只返回 `Result<()>`，无法确认双源是否全部停止。
- 初始文件记录在真实来源启动前创建，设备稳定 ID 等来源事实尚不可填入。

建议提交顺序：

```text
校验请求与 StartPreflight
→ 生成 session_id 和会话目录
→ 仓储 create_preparing
→ 内存状态提交为 preparing
→ backend.start
→ 成功：仓储 preparing→recording，再提交内存 recording
→ 失败：尽力停止已启动来源，仓储 preparing→failed，内存 failed
```

双源任一来源不满足应在创建活动采集前拒绝。是否创建失败会话记录由应用层统一决定，不能由平台后端决定。

### 5.2 暂停

当前已在 `backend.pause()` 成功后才清空有效时钟，纯后端失败路径已正确。

仍存在的问题：

- 后端暂停成功后，若持久化 `recording→paused` 失败，物理流已暂停、有效时钟已停止，但内存仍显示 `recording`。
- 从 `degraded` 暂停时，持久化 expected status 仍硬编码为 `recording`，未来真实降级状态落库后会 CAS 冲突。

若双源只有一源暂停成功，后端必须返回逐源结果；应用层应停止会话或进入明确故障处理，不能显示正常 `paused`。

### 5.3 继续

当前 resume 成功后仍无条件回到 `recording`，会丢失暂停前的 `degraded` 状态。若后端恢复成功但持久化失败，还会出现物理流已运行、内存仍为 `paused` 的分裂。

建议保存“暂停前状态”或由 `ResumeCaptureReport` 返回活动来源集合。恢复后缺一源则进入 `degraded`，不能无条件 `recording`。

### 5.4 停止

纯后端停止失败已经进入 `failed`。仍存在的双提交风险：

- `recording/paused→stopping` 持久化失败时，内存现会进入 `failed`；但代码在此路径不会调用 `backend.stop()`，物理流可能仍在采集，而服务已报告失败。这是当前最高优先级停止缺陷。
- 后端停止成功后，SQLite `stopping→stopped` 失败时内存现会进入可恢复 `failed`；仍需记录“物理已停止”的恢复事实，避免恢复流程误判。
- `stop()` 仍没有逐源排空和已保留数据摘要。

- `stopping` 是可持久化状态；若其状态提交失败，仍必须执行紧急物理停止并报告结果，不能因仓储失败跳过停止。
- `StopCaptureReport` 逐源报告停止、排空、最后帧/时间戳和错误。
- 无论后端停止是否完全成功，应用层都必须继续尝试关闭 writer、提交可用片段并最终进入 `stopped` 或 `failed`。
- 重复停止在已有 stop task 上等待/读取结果，不能仅返回中间快照。

## 6. RecordingService 接入仓储前的音频边界

建议在接入真实平台后端前先引入以下协作关系：

```text
RecordingService
  ├─ AudioCaptureBackend
  ├─ RecordingRepository
  └─ RecordingEngine
       ├─ bounded frame queue
       ├─ SegmentCoordinator
       ├─ SegmentWriter per track
       └─ SynchronizationObserver
```

责任边界：

| 模块 | 负责 | 不负责 |
| --- | --- | --- |
| 平台后端 | 权限观察、设备、来源生命周期、借用样本回调 | SQLite、WAV、分段、SHA-256、UI |
| RecordingEngine | 复制后帧、队列、统计、片段协调、同步观测 | 权限请求、UI、任意数据库 SQL |
| RecordingService | 状态机、前置门禁、失败编排、仓储提交、快照 | 处理原生音频指针 |
| 仓储 | CAS 状态和原子持久化 | 调用平台 API、决定业务状态 |

真实后端接入门禁：

1. `StartPreflight` 与权限映射完成。
2. 有界 frame/event sink 完成。
3. 开始/暂停/继续/停止失败测试完成。
4. `RecordingService` 接入仓储，内存与 SQLite 状态提交顺序确定。
5. 文件/片段 DTO 补齐来源、派生和诊断字段。

## 7. 建议最小测试矩阵

| 用例 | 预期 |
| --- | --- |
| persistence.create_preparing 失败 | 最终 `failed` 且结构化错误存在；当前已有基础测试 |
| 双源第二源启动失败 | 尽力停止第一源，最终 `failed`，不进入 `recording` |
| backend.pause 失败 | 原状态和有效时钟继续；当前已有测试 |
| backend.pause 成功、持久化失败 | 不允许物理流与权威状态分裂 |
| degraded 会话暂停后继续 | 缺源时恢复为 `degraded` |
| backend.stop 失败 | 最终 `failed`；当前已有基础测试 |
| `→stopping` 持久化失败 | 仍调用紧急停止；报告逐源物理结果；当前缺失 |
| backend.stop 成功、`→stopped` 持久化失败 | 最终可恢复 `failed`，保留“物理已停止”事实 |
| frame queue 满 | 不阻塞原生回调；计数并发事件 |
| 非交错多平面帧 | 每平面正确复制，回调后不持有原生指针 |
| mixed_preview 创建 | 有受控派生清单；原始轨派生字段为空 |
| 设备查询失败 | 返回结构化错误，不当作空设备列表 |

## 8. 当前结论

最安全的下一集成步仍是只读 macOS 能力与设备查询。真实后端生命周期不能直接接入当前 `AudioCaptureBackend`，应先补齐 frame/event sink、逐来源生命周期报告和 RecordingService/仓储提交边界。
