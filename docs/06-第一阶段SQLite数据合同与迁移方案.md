# 第一阶段 SQLite 数据合同与迁移方案

更新日期：2026-06-10  
负责人：Halley（AI/API、后端数据与安全工程师）  
可执行 migration：`docs/sql/0001_recording_metadata.sql`

## 1. 目标与边界

本规格把第一阶段录音元数据固定为三张最小表：

- `recording_sessions`：录音会话及会话级恢复状态。
- `audio_segments`：统一时间边界下的逻辑片段。
- `audio_segment_files`：片段下的麦克风、系统声音和可选派生混音预览文件。

第一阶段不创建 Provider、API Key、转写、摘要、正式归档或删除任务表，不调用真实 API，不读取真实凭据，不执行真实原录音删除。

SQLite 保存应用查询、提交状态与恢复索引；`session.json`、`journal.jsonl`、`segment.json` 和音频文件保存文件级恢复事实。两者必须核对，不能互相替代。

## 2. 关键决定

### 2.1 状态分层

`recording_status` 只表达会话录音状态：

```text
preparing | recording | paused | degraded | stopping | stopped | failed
```

`capture_status` 只表达逻辑片段提交状态：

```text
writing | ready | recovered | corrupt | missing
```

`file_status` 只表达单个文件事实：

```text
writing | complete | recovered | corrupt | missing
```

三张表各自都有独立 `recovery_status`：

```text
not_required | pending | in_progress | completed | failed
```

崩溃后发现的 `writing` 记录先将 `recovery_status` 改为 `pending`。文件扫描和最小完整性检查完成前，不得把逻辑片段标为 `ready`。

### 2.2 `ready` 是唯一处理入口

`complete` 是文件事实；`ready` 是应用确认逻辑片段具备所需源轨后的提交状态。

SQL trigger 强制：

- 逻辑片段必须先以 `writing` 创建，不能直接插入为 `ready`。
- `microphone_only` 模式至少有可用麦克风文件。
- `microphone_and_system` 模式至少有可用麦克风和系统声音文件。
- 必需文件只能是 `complete` 或经过检查的 `recovered`。
- 可选 `mixed_preview` 文件失败不阻塞原始双轨片段进入 `ready`。
- 已 `ready` 片段的必需源轨不能直接降级为 `corrupt` 或 `missing`；恢复流程必须先使父片段失效。

### 2.3 路径与派生文件

- `session_directory` 和 `file_path` 可保存在本地 SQLite，供恢复使用，但不得进入普通日志、错误文案、前端事件或诊断包。
- `temporary_file_path` 保存 `.part` 文件位置；文件完成原子改名后必须清空。
- SQLite 拒绝相对路径、明显的 `..` 穿越和会话目录外路径；Rust 在任何文件 I/O 前仍必须做规范化、符号链接逃逸检查和目录授权检查。
- `mixed_preview` 必须带 `derivation_manifest_json`，至少列出源文件 ID 与 SHA-256，避免派生文件失去来源追踪。
- `microphone` 与 `system` 文件不得填写 `derivation_manifest_json`。

建议的混音来源清单：

```json
{
  "schema_version": 1,
  "source_file_ids": ["<microphone-file-id>", "<system-file-id>"],
  "source_sha256": ["<sha256>", "<sha256>"]
}
```

## 3. 字段合同

### 3.1 `recording_sessions`

| 字段 | 写入时机与约束 |
| --- | --- |
| `id` | 应用生成 UUID；创建后不修改 |
| `recording_status` | 创建时为 `preparing`；Rust 核心权威写入 |
| `recovery_status` / `recovery_reason_code` | 崩溃恢复状态与稳定原因码；不保存异常堆栈或敏感文本 |
| `source_mode` | `microphone_only` 或 `microphone_and_system`；与现有 Rust/TypeScript DTO 一致 |
| `session_directory` | 已通过路径门禁的会话目录；不得用于日志或事件 |
| `segment_duration_ms` | 本会话冻结的分段时长；只允许 `5 / 10 / 15 / 20 / 30` 分钟，活动录音中不修改 |
| `effective_duration_ms` | 不包含暂停时间的已提交有效录音时长 |
| `retain_audio` | 第一阶段由 SQL 限定为 `1`，禁止自动删除 |
| `started_at` / `stopped_at` | UTC ISO 8601；`preparing` 时尚无 `started_at` |
| `created_at` / `updated_at` | UTC ISO 8601 |

数据库使用 partial unique index 保证同一时间最多一个活动会话。

### 3.2 `audio_segments`

| 字段 | 写入时机与约束 |
| --- | --- |
| `id` | 应用生成 UUID |
| `session_id` / `segment_index` | 创建后不可修改；会话内索引从 `0` 稳定递增且唯一 |
| `started_offset_ms` / `duration_ms` | 使用有效录音时间线，不包含暂停 |
| `capture_status` | 创建为 `writing`；核对必需文件后事务内改为 `ready` |
| `recovery_status` / `recovery_reason_code` | 文件扫描与恢复进度 |
| `pause_count` / `dropped_frame_count` | 非负诊断计数 |
| `interruption_json` | 合法 JSON 数组；只保存设备/权限/时间边界原因码，不保存正文 |
| `created_at` / `finalized_at` / `updated_at` | UTC ISO 8601 |

`UNIQUE(session_id, segment_index)` 是后续按片段重试和排序合并的稳定依据。

### 3.3 `audio_segment_files`

| 字段 | 写入时机与约束 |
| --- | --- |
| `id` / `segment_id` / `file_role` | 文件身份；`segment_id` 与 `file_role` 创建后不可修改 |
| `file_path` | 正式文件绝对路径；全库唯一 |
| `temporary_file_path` | `writing` 时必填、必须以 `.part` 结尾且不同于正式路径；完成原子改名后清空 |
| `mime_type` / `codec` | 文件完成或恢复成功时必填 |
| `sample_rate_hz` / `channel_count` / `frame_count` / `duration_ms` | 文件完成或恢复成功时必填 |
| `device_stable_id` / `device_display_name` | 来源诊断；显示名不作为稳定身份 |
| `file_size_bytes` / `sha256` | 文件完成或恢复成功时必填；SHA-256 为 64 位十六进制 |
| `file_status` | `writing`、`complete`、`recovered`、`corrupt`、`missing` |
| `recovery_status` / `recovery_reason_code` | 文件恢复进度与稳定原因码 |
| `derivation_manifest_json` | `mixed_preview` 必填且必须为合法 JSON；原始轨必须为空 |
| `created_at` / `finalized_at` / `updated_at` | UTC ISO 8601 |

## 4. 原子提交与恢复

### 4.1 新片段提交

1. 在一个短事务中插入 `audio_segments(capture_status='writing')` 和所需 `audio_segment_files(file_status='writing')`，记录正式路径与 `.part` 路径。
2. 提交事务，再由写盘线程写 `.part`；音频回调不得写 SQLite。
3. 每个文件完成写入、刷新、关闭、修复 WAV 头并原子改名。
4. 计算文件大小、SHA-256 和音频参数。
5. 在一个短事务中把文件改为 `complete`，清空 `temporary_file_path`。
6. 核对本会话 `source_mode` 所需文件集合。
7. 在同一事务中把逻辑片段改为 `ready`，更新会话 `effective_duration_ms` 和 `updated_at`。

只有第 7 步提交成功，才发送 `recording://segment-finalized`。

### 4.2 启动恢复

每次启动时先把异常遗留活动状态标记为待恢复：

```sql
BEGIN IMMEDIATE;

UPDATE recording_sessions
SET recording_status = 'failed',
    recovery_status = 'pending',
    recovery_reason_code = 'app_exit_during_recording',
    updated_at = :now
WHERE recording_status IN (
    'preparing', 'recording', 'paused', 'degraded', 'stopping'
);

UPDATE audio_segments
SET recovery_status = 'pending',
    recovery_reason_code = 'app_exit_during_segment_write',
    updated_at = :now
WHERE capture_status = 'writing';

UPDATE audio_segment_files
SET recovery_status = 'pending',
    recovery_reason_code = 'app_exit_during_file_write',
    updated_at = :now
WHERE file_status = 'writing';

COMMIT;
```

随后按会话目录核对 SQLite、`segment.json`、正式文件和 `.part`：

- 只能证明文件完整且可读取时，文件改为 `recovered`。
- 文件不存在时改为 `missing`；无法通过检查时改为 `corrupt`。
- 所需文件全部可用后，片段先改为 `recovered`，再通过正常 `ready` 提交路径。
- 不得依据 SQLite 中旧的 `writing`、文件名存在或前端进度直接推断成功。
- 对同一记录重复恢复必须得到相同结果，不生成新 ID 或新片段序号。

## 5. Migration 方案

### 5.1 `0001_recording_metadata.sql`

首次 migration 原子创建三张表、索引、约束与 trigger，并设置 `PRAGMA user_version = 1`。

`0001` 本身故意不是可重复裸执行脚本。Migration runner 必须先读取 `PRAGMA user_version`：

- `0`：在独占 migration 流程中执行 `0001`。
- `1`：跳过 `0001`，不得再次执行。
- `> 1`：当前应用拒绝写入，提示使用支持该版本的应用。
- 执行失败：连接关闭或显式 `ROLLBACK` 后版本仍为 `0`，不得带着半张表继续启动。

每个数据库连接必须执行：

```sql
PRAGMA foreign_keys = ON;
PRAGMA busy_timeout = 5000;
```

数据库首次创建后，建议在 migration 事务外设置：

```sql
PRAGMA journal_mode = WAL;
PRAGMA synchronous = FULL;
```

应用启动必须读取 `PRAGMA user_version`。版本高于应用支持版本时拒绝写入并提示升级；版本低于目标版本时按编号顺序执行 migration，不允许启动时临时猜测字段。

### 5.2 回滚与后续 migration

- 发布环境不自动执行 destructive down migration。
- 开发测试如需回滚 `0001`，只能在明确丢弃测试数据库时按外键逆序删除三表。
- 后续新增字段或表必须使用新的 `0002+` migration，不修改已发布的 `0001`。
- SQLite 需要收紧 CHECK、删除字段或改变状态集合时，使用“建新表、复制验证、替换表”的单事务迁移方式。

## 6. 安全约束

- 此 migration 没有 `api_key`、`secret`、`token`、`authorization`、Provider 配置或凭据引用字段。
- 数据库 trigger 同时拒绝 `interruption_json` 与 `derivation_manifest_json` 中常见秘密键；Rust 仍需使用固定 DTO 白名单，不能依赖关键词拦截代替输入验证。
- 仓储层只接受明确 DTO，不接受任意键值或任意 JSON 写入三张表。
- `interruption_json` 与 `recovery_reason_code` 只允许稳定原因码和数值诊断，不写原始异常响应、环境变量、请求头、正文或绝对路径。
- SQLite 文件、`-wal` 和 `-shm` 文件均按本地敏感业务数据保护；诊断包默认不包含它们。
- 第一阶段 `retain_audio` 被数据库约束为 `1`；任何真实删除能力都必须由后续独立 migration 和明确用户确认引入。
- 外键使用 `ON DELETE RESTRICT`，第一阶段不得级联删除会话、片段或文件记录。
- 三张表均有禁止 `DELETE` 的第一阶段 trigger；未来删除功能必须通过独立 migration 明确替换这些门禁。

## 7. 仓储集成最小接口

现有架构接口可直接映射到本合同：

```text
RecordingSessionRepository.create_preparing
RecordingSessionRepository.update_snapshot
RecordingSessionRepository.mark_stopped
AudioSegmentRepository.create_writing
AudioSegmentRepository.mark_ready
AudioSegmentRepository.mark_recovery_state
AudioTrackFileRepository.create_writing
AudioTrackFileRepository.mark_complete
AudioTrackFileRepository.list_by_segment
```

实现要求：

- 所有状态更新使用 compare-and-set，例如 `WHERE id = ? AND capture_status = 'writing'`，受影响行数不是 `1` 时返回状态冲突。
- `mark_ready` 必须与会话有效时长更新放在同一事务。
- 不向前端直接返回 `session_directory`、`file_path`、`temporary_file_path`；需要展示时只返回经明确授权的脱敏路径 DTO。
- Rust 层校验 UTC ISO 8601、UUID、JSON 结构与允许的恢复原因码；SQL 负责最终枚举、关系和提交门禁。

## 8. 待集成事项

1. 架构师确定最终 migration runner 后，将 `docs/sql/0001_recording_metadata.sql` 复制或注册到 runner 约定目录；SQL 内容保持版本不可变。
2. 音频工程师确认创建 `writing` 文件记录时能否提前确定正式路径与 `.part` 路径。
3. 音频工程师按冻结看板在双源片段关闭后生成 `mixed_preview`；它是 M1 验收产物，但不是原始双轨片段进入 `ready` 的必要条件。
4. 测试工程师为单活动会话、双源必需文件、崩溃恢复、重复恢复和禁止删除建立数据库级测试。
5. 第二阶段另建 migration 添加处理任务和 Provider 配置；API Key 仍只进入系统凭据存储。
