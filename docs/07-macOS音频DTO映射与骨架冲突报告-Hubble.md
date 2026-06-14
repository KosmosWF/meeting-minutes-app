# macOS 音频 DTO 映射与骨架冲突报告

更新日期：2026-06-11  
负责人：Hubble（跨平台音频工程师）  
审查范围：`experiments/probes/macos-audio-contract` 与当前 Rust 录音骨架  
写入边界：本文仅提出集成建议，不修改 Sartre 的 `src/` 或 `src-tauri/`

## 1. 冻结合同

本报告采用 `docs/06-第一阶段执行看板.md` 的冻结值：

- 用户模式：`microphone_only`、`microphone_and_system`；system-only 仅诊断。
- 双源缺任一来源不得开始；录音中单源失效进入 `degraded`。
- 默认分段 10 分钟；只允许 5/10/15/20/30 分钟；自定义验收使用 5 分钟。
- WAV、PCM 16-bit、内部目标 48 kHz；麦克风单声道；系统轨保留输出声道数。
- 双源片段保留两个原始轨，安全关闭后后台生成并验证混音预览。
- 同步点为 5/15/30 分钟；每点相对偏差不超过 200 ms；5 到 30 分钟新增漂移不超过 100 ms；非预期连续缺音超过 250 ms 即失败。
- 不自动切换设备，不静默续录，不删除真实原录音。

## 2. 原生 DTO 到 Rust 领域映射

### 2.1 能力 DTO

探针当前输出字段建议映射为：

| 原生只读字段 | Rust/前端目标 | 映射规则 |
| --- | --- | --- |
| `platform` | `AudioCapabilitiesDto.platform` | 固定 `macos` |
| `runtimeTypes.SCStream*` | 系统音频能力 | 类型存在且系统版本 >= 13 才表示 API 可用 |
| `runtimeTypes.AVAudioEngine` | 麦克风能力 | 只表示 API 可用，不表示权限已授予或设备可打开 |
| `permissions.microphone` | `microphone_permission` | `granted/denied/not_determined/restricted/unavailable` |
| `permissions.systemAudio` | `system_audio_permission` | preflight=false 必须保留 `not_granted_or_not_determined`，不能伪装成 `denied` |
| `frozenDefaults` | 设置/请求校验规则 | 属于领域配置，不应依赖自由文本 `note` |

能力必须区分三个概念：

1. API/平台是否支持。
2. 权限是否允许。
3. 当前来源是否可用。

单个 `microphone: bool` 或 `system_audio: bool` 不能同时表达三者。

### 2.2 输入设备 DTO

| 原生字段 | 当前 `AudioDeviceDto` | 建议 |
| --- | --- | --- |
| `stableId` | `id` | 直接映射；显示名不可代替稳定 ID |
| `displayName` | `display_name` | 直接映射 |
| `isDefault` | `is_default` | 直接映射 |
| `available` | `available` | 直接映射 |
| `inputChannelCount` | 当前缺失 | 增加，用于格式诊断和单声道转换决策 |
| `nativeSampleRateHz` | 当前缺失 | 增加，用于判断是否需要回调外重采样 |
| 设备传输类型 | 探针尚未输出 | 后续增加，用于蓝牙/连续互通风险诊断 |

`recording_list_devices` 只列麦克风输入。系统音频不是用户侧可选择的独立 MVP 来源，不应伪装成麦克风设备。

设备查询失败必须与成功返回空列表区分。当前受限执行环境已实测返回 `core_audio_device_list_unavailable`；这不能解释为“没有麦克风”，也不能允许双源开始。

### 2.3 音频包 DTO

`MMAudioPacketDto` 是原生到 Rust 的回调边界：

| 字段 | Rust 责任 |
| --- | --- |
| `track_role` | 映射为 `microphone` 或 `system` |
| `presentation_time_value/scale` | 保存原始 PTS，转换时防止精度丢失 |
| `host_time` | 保存原始单调 host time，用于跨轨观测 |
| `frame_count` | 累计收到/写入帧数和时长核对 |
| `sequence_number` | 检测包缺口与乱序 |
| `flags` | 静音、离散点和格式变化诊断 |
| `format` | 保存实际样本率、声道、位深、交错信息 |
| `buffers/buffer_count` | 支持非交错多平面 PCM；回调返回前逐平面复制 |

禁止 Rust 在回调返回后持有 `buffers`、plane.data、`CMSampleBuffer` 或 Objective-C 对象地址。

## 3. 与当前 Rust 骨架的冲突

本节原始审查结论已由最新增量审计更新。以 `docs/08-录音核心边界增量审计-Hubble.md` 为准；以下仅保留尚未解决的音频适配层问题。

已复核并从冲突列表移除的项目：

- Rust、SQLite 与仓储的 `source_mode` 已统一为 `microphone_only` / `microphone_and_system`。
- Rust 服务与 SQLite 已同时限制分段时长为 5/10/15/20/30 分钟，并有服务层测试。
- RecordingService 已具备注入持久化端口、原子初始片段 bundle、结构化快照和基础 start/pause/stop 后端失败测试。

### P0：双源开始缺少“两个来源均可用”的门禁

RecordingService 已检查能力与权限，但当前 `AudioCaptureBackend::start` 仍只返回 `Result<()>`，不能逐来源证明麦克风和系统音频均已启动。

建议：开始前生成结构化 `StartPreflight`，双源任一来源不满足即拒绝，不从 `preparing` 进入 `recording`。

### P0：后端接口不能传递音频帧、错误或来源变化

当前 trait 的 `start` 没有 sink/callback，无法交付双轨 PCM、时间戳、格式、丢帧或单源失效，也无法满足同步门槛和 `degraded`。

建议：`start` 接收有界 frame sink 和结构化 backend event sink；原生回调先复制，再由 Rust 队列消费。

### P0：权限枚举无法表达 macOS ScreenCaptureKit preflight 的不确定状态

当前 `PermissionState` 缺少 `Restricted` 和 `NotGrantedOrNotDetermined`。macOS 系统音频 preflight=false 不能可靠区分 denied 与 not-determined。

P1-03 已冻结无权限静态映射合同：`restricted` 权威事实保持独立，向当前四值 Rust 枚举兼容投影为 `Unavailable` 时必须保留原因码、标记信息损失并拒绝开始；详见 `docs/11-P1-03-macOS-restricted权限映射冻结合同-Hubble.md`。

仍未解决：Rust 领域尚未实现 `PermissionObservation`，当前状态机/DTO 仍无法原生表达 restricted 与模糊 preflight。

### P0：后端与持久化双提交仍可能状态分裂

纯后端 start/pause/stop 失败的基础路径已有测试。仍需解决后端操作成功但持久化失败，以及持久化状态变更失败后是否继续调用后端的问题。具体矩阵见最新增量审计。

### P1：快照真实数据来源尚未接通

最新快照已增加当前片段序号、活动/失效来源、已保留数据、恢复动作和持久错误。但 `completed_segments`、`last_saved_at` 与 preserved data 仍是模拟值或未由真实片段提交更新。

建议：由片段协调器的安全提交结果更新这些结构化字段，不从平台后端或自由文本 `message` 推断。

### P0：文件记录 DTO 缺少已冻结的来源与派生字段

最新 SQL 已有 `device_stable_id`、`device_display_name` 和 `derivation_manifest_json`，但当前 `AudioSegmentFileRecord` 与仓储读写没有这些字段。这样无法持久化来源设备，也无法为 `mixed_preview` 提供源文件 ID 与 SHA-256 清单；插入 `mixed_preview` 还会因数据库约束失败。

建议：补齐明确类型字段并由仓储写入；原始轨的派生清单必须为空，`mixed_preview` 必须有合法、受控的来源清单。

### P1：能力和设备 DTO 诊断字段不足

当前能力布尔值含义模糊，设备 DTO 缺采样率、声道和传输类型。它们不足以解释格式变化、设备风险或重采样需要。

### P1：模拟后端无双源失败与降级注入

模拟后端永远成功，不能在真实录音未获授权时验证双源开始门禁、单源失效、睡眠结束会话和写盘失败。

### P1：恢复与完整会话提交仍需扩展

仓储已增加待恢复记录扫描和原子初始片段 bundle，但文件核验、恢复状态更新、停止提交摘要和后续片段协调仍需扩展。真实后端不能绕过应用层直接操作数据库。

### P1：系统音频声道策略需避免固定为 2

探针验证路线可请求 ScreenCaptureKit 48 kHz，但冻结合同要求系统轨保留原输出声道数。实现不能无条件把系统轨合同固定为双声道；实际 ScreenCaptureKit 输出能力与“保留”含义需在真实采集时验证并记录。

## 4. 可交给 Sartre 的最小 FFI 集成边界

### 4.1 第一批：只读能力与设备，不启动采集

建议只集成以下 C ABI：

```c
uint32_t mm_macos_audio_contract_abi_version(void);
char *mm_macos_copy_readonly_capabilities_json(void);
char *mm_macos_copy_input_devices_json(void);
void mm_string_free(char *value);
```

Rust 侧职责：

1. 调用后立即把 UTF-8 内容复制到 Rust 所有权。
2. 集成初始化时要求 C ABI version 为 `1`，并校验能力/设备 JSON 的 `schemaVersion`。
3. 无论解析成功或失败都调用 `mm_string_free`。
4. 将原生 DTO 显式映射到领域 DTO；不直接把 JSON 透传前端。
5. 只暴露读取命令，不调用权限 request API。
6. 为未知枚举值和缺字段返回结构化内部错误，不 panic。

这批集成可替换模拟后端的能力/设备查询，但不得改变 `start` 行为。

### 4.2 第二批：采集生命周期，需另行获得真实录音与权限确认

未来最小 ABI 建议包含不透明句柄：

```c
typedef struct MMAudioCaptureHandle MMAudioCaptureHandle;

MMAudioCaptureHandle *mm_macos_capture_create(
    const MMAudioCallbacks *callbacks,
    const char *configuration_json,
    char **error_json
);
bool mm_macos_capture_start(MMAudioCaptureHandle *handle, char **error_json);
bool mm_macos_capture_pause(MMAudioCaptureHandle *handle, char **error_json);
bool mm_macos_capture_resume(MMAudioCaptureHandle *handle, char **error_json);
bool mm_macos_capture_stop(MMAudioCaptureHandle *handle, char **result_json);
void mm_macos_capture_destroy(MMAudioCaptureHandle *handle);
```

边界规则：

- `create` 只构造配置，不应请求权限。
- 所有权限请求由独立、显式用户操作 API 承担。
- `start` 只有在所有请求来源成功启动后才成功；双源不得半成功开始。
- 回调线程只复制到 Rust 有界队列；不得写盘、重采样、哈希、访问 SQLite 或发 UI 事件。
- 音频包支持多平面，指针只在回调期间有效。
- `stop` 返回每轨停止/排空结果；Rust 决定片段提交和最终会话状态。
- `destroy` 只能释放原生资源，不得删除文件。

### 4.3 Rust 侧最小新增概念

建议 Sartre 在领域/端口层引入：

```text
BackendCapabilityReport
StartPreflight
AudioFrame / AudioPlane
BackendEvent
StopCaptureReport
```

其中 `BackendEvent` 至少包括：

- 来源中断/恢复可能性。
- 设备变化。
- 格式变化。
- 离散点或包缺口。
- 原生流终止与稳定原因码。

## 5. 交接结论

当前探针已经证明 macOS 13 最低目标下，ScreenCaptureKit 系统音频路线、AVAudioEngine/Core Audio 麦克风路线、多缓冲区 C ABI 和纯 C 消费者可以编译链接。它没有证明真实采集成功，也没有触发任何权限请求。

Sartre 可以先安全集成只读能力和输入设备查询。进入采集生命周期前，必须先解决本报告 P0 冲突，并在用户允许真实录音和权限交互后继续。

本次尝试运行现有 Rust 测试时，Cargo 因本机缓存缺少 `rusqlite` 且当前网络受限而无法解析依赖；未联网或安装依赖。已解决项与现存冲突均已对照最新 Rust、SQL 和仓储源码静态复核。
