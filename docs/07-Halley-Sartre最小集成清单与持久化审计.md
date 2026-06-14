# Sartre 最小集成清单与持久化安全审计

更新日期：2026-06-12  
审计人：Halley（AI/API、后端数据与安全工程师）  
审计范围：审计并补充 `src-tauri` 恢复仓储、脱敏 DTO 与测试；未修改命令签名和录音状态机  
合同与验证：`docs/sql/0001_recording_metadata.sql`、`tests/sqlite-contract/run.sh`

## 1. 审计结论

Sartre 已新增：

- `rusqlite` 与本地数据库初始化。
- 基于 `PRAGMA user_version` 的 `0001` migration 门禁。
- 三类最小仓储接口与 SQLite 实现。
- 片段 `mark_ready` 和会话有效时长更新的事务。
- 基础 migration、双源缺轨和禁止删除测试。

当前模拟录音应用服务仍未接入持久化，这能隔离模拟事实与正式恢复库，但真实录音流程也仍不会产生 SQLite 会话、片段或轨道文件记录。启动 pending 标记、脱敏摘要和保守文件存在性检查已经接入；文件检查器不验证音频完整性，因此 M1-P0-04 不能据此判定完成。

## 2. 高信号缺陷

### P0：主程序保持模拟隔离，正式持久化服务尚未接入

证据：

- `RecordingService::with_persistence` 及开始/停止持久化失败处理代码和测试已经存在。
- `AppState` 持有 `recording_repository`，但主程序明确使用无持久化的 `RecordingService::new()`。
- 当前命令调用该模拟服务，因此模拟录音不会创建正式恢复事实。

影响：

- 模拟隔离符合当前阶段安全要求，不会污染正式恢复库。
- 但主程序仍不能证明真实录音的 SQLite 会话、片段和轨道事实与音频状态一致。
- 不能仅凭服务级故障注入测试判定正式持久化集成完成。

修复要求：

- 保持模拟入口不写正式库。
- 切换到真实后端时，显式使用 `with_persistence` 或等价正式服务装配，并完成真实 App 集成验收。
- SQLite 创建或状态迁移失败时不得显示录音中；后端失败时保留 `failed` 记录，不删除。

### P0：片段与必需轨道不能在同一事务创建

证据：

- `AudioSegmentRepository::create_writing` 与 `AudioTrackFileRepository::create_writing` 是独立调用。
- `SqliteRecordingRepository` 的两个实现分别取得连接并单独执行。

影响：

- 在逻辑片段创建后、必需轨道记录创建前崩溃，会留下无法区分“尚未建轨”与“轨道记录丢失”的半初始化片段。
- 双源片段可能只建立一个轨道记录，不满足第一阶段原子准备边界。

修复要求：

- 新增应用层或仓储层原子操作 `create_writing_segment_bundle(segment, required_files)`。
- `microphone_only` 同事务创建片段和麦克风文件。
- `microphone_and_system` 同事务创建片段、麦克风文件和系统文件。
- `mixed_preview` 是片段提交后的派生产物，不放入原始双轨准备事务。

### P0：异常退出恢复已接入只读存在性检查，完整性核验尚未实现

证据：

- `Database::open` 已执行遗留活动记录 pending 标记，`recording_recover` 已注册并返回脱敏聚合摘要。
- `ConservativeRecoveryFileInspector` 已实现目录规范化、符号链接/越界拒绝和存在性分类。
- 文件检查器已通过仓储报告接入 `recording_recover`；它仍不校验 SHA-256、大小、音频头、时长或可解码性。

影响：

- 遗留状态会被保守标为 pending，恢复命令只执行路径和存在性检查，不执行文件完整性核验。
- `PresentUnverified` 只证明受控目录内存在普通文件，不能证明音频完整，也不能作为 `ready` 或 `recovered` 依据。

修复要求：

- 保持 App 启动时原子标记遗留活动会话及 `writing` 片段/文件为 `recovery_status='pending'`。
- 将内部恢复候选交给文件检查器时，路径不得跨出 Rust 边界；公开 DTO 只返回聚合计数。
- `PresentUnverified`、`Missing`、`UnsafePath` 均不得直接改变 SQLite 文件/片段状态。
- 后续完整恢复扫描仅根据 SQLite、`segment.json`、正式文件和 `.part` 的共同事实判定。
- 重复运行恢复必须幂等，不生成新 ID、片段序号或重复文件。
- 睡眠恢复和异常退出均不得静默续录。

### 已关闭：仓储单元测试路径符合会话目录门禁

证据：

- 正向测试轨道路径已位于 `/tmp/session-1/...`。
- 越界路径继续作为事务回滚和路径拒绝负向用例。

剩余要求：Rust 文件 I/O 前仍需 canonicalize，并拒绝符号链接逃逸；SQL 只提供粗粒度二次门禁。

### P1：缺少 migration 故障、重复执行和高版本拒写的 Rust 集成测试

当前 `Database` 的版本策略与合同方向一致，但只覆盖首次 migration 和秘密列名检查。

建议增加：

- 已为版本 `1` 时再次打开数据库，跳过 `0001` 且保留数据。
- migration 中途失败后 schema 与 `user_version` 均回滚。
- `user_version > 1` 时拒绝写入。
- 初始化失败时 App 不注册可用录音状态。

### P2：WAL 尚未启用

`Database::initialize_connection` 已设置外键、超时和 `synchronous=FULL`，但没有设置 `journal_mode=WAL`。当前单连接互斥实现不因此丢数据，但在恢复扫描和界面查询并行后可能产生更长锁等待。

建议首次创建数据库时在 migration 事务外设置并验证 `PRAGMA journal_mode=WAL`；若平台或文件系统不支持，应记录脱敏诊断并使用保守回退。

### 已关闭：原始 SQLite 错误文本不进入应用错误

证据：

- `map_sqlite_error` 现丢弃原始 SQLite 错误，返回稳定脱敏消息。
- App 初始化只接收该稳定消息。

剩余要求：若未来增加诊断日志，仍不得包含 SQL 参数、完整路径、原始错误或业务正文。

## 3. 给 Sartre 的最小集成清单

按以下顺序集成，可避免出现“先录音、后发现无法恢复”的窗口：

1. **注册 migration**
   - 保持 `include_str!(docs/sql/0001_recording_metadata.sql)` 或复制到 runner 固定目录。
   - `user_version=0` 执行；`=1` 跳过；`>1` 拒绝写入。
   - migration 失败必须阻止 App 进入可录音状态。

2. **连接安全设置**
   - 每个连接启用 `foreign_keys=ON`、`busy_timeout=5000`。
   - 首次初始化在事务外尝试 `journal_mode=WAL`，并使用 `synchronous=FULL`。
   - 数据库错误返回前脱敏，不向前端暴露完整数据库或录音路径。

3. **开始录音前提交会话**
   - 冻结分段值仅允许 `5/10/15/20/30` 分钟。
   - 创建 App 数据目录下不重复的会话目录，或规范化测试人员选择目录。
   - SQLite `create_preparing` 成功后才调用后端 `start`。
   - 后端成功后使用 CAS 更新为 `recording`。

4. **原子建立片段**
   - 同一事务创建逻辑片段和 `source_mode` 要求的所有 `writing` 原始轨。
   - 正式路径与 `.part` 路径必须在会话目录内且不重复。

5. **提交文件和片段**
   - 文件刷新、关闭、原子改名、计算 SHA-256 和媒体参数后，才 `mark_complete`。
   - 所需原始轨全部可用后，事务内 `mark_ready` 并更新会话有效时长。
   - 事务提交成功后才发送 `recording://segment-finalized`。

6. **接入启动恢复**
   - 启动时先标记异常遗留活动记录为 `pending`。
   - 实现 `recording_recover` 与幂等扫描。
   - 无法证明完整的 `.part` 必须标记不可用，不能变为 `ready`。

7. **保持第一阶段安全边界**
   - 不实现真实删除，不移除三张表的禁止删除 trigger。
   - 不保存 API Key、凭据引用、请求正文或敏感诊断。
   - 前端事件只提供脱敏路径或可定位引用。

8. **集成验证**
   - 运行 `./tests/sqlite-contract/run.sh`。
   - 运行 Rust persistence 单元/集成测试。
   - 增加应用服务级测试：SQLite 创建失败时后端不得启动；片段提交失败时不得发送 finalized 事件。

## 4. Halley 验证结果

独立 SQLite 合同套件当前覆盖并通过 31 项检查：

- 正常仅麦克风与双轨提交。
- 缺轨拒绝与 `ready` 反向门禁。
- 异常退出恢复与重复恢复幂等。
- SHA-256、完成文件必需字段、跨平台路径和会话目录门禁。
- JSON 常见秘密键与 schema 秘密列拒绝。
- 第一阶段禁止删除。
- 裸重复 migration 不破坏数据、版本门禁跳过和事务失败全回滚。

最新只读复跑 Rust 测试通过 `33/33`。该结果证明当前单元测试通过，不等同于真实 App 重启、真实音频文件完整性核验或前端/日志端到端路径脱敏验收。

### GAP-P0-01 处置记录

Bohr 指出的首个正常用例路径冲突已修复，未放宽 migration 路径门禁：

- `tests/sqlite-contract/run.sh` 的通用 `insert_writing_file` 现在从所属片段查询 `session_directory`。
- 正常测试路径统一生成在 `<session_directory>/<segment_id>/...` 下。
- 双轨 `mixed_preview` 正向用例同样位于对应会话目录内。
- 会话目录外、相对路径和明显 `..` 穿越仍必须被拒绝。

修复后已纳入扩展合同；2026-06-11 最新完整运行通过全部 31 项检查。此结果可由以下命令重复：

```bash
./tests/sqlite-contract/run.sh
```

Sartre 集成时必须保持相同门禁：仓储测试和真实写盘路径都应从已验证的会话目录派生，不得通过移除 trigger 或放宽 SQL 约束迁就测试数据。

## 5. 后续安全审查重点

- 恢复扫描是否会跟随符号链接读取会话目录外文件。
- 错误 DTO、事件和日志是否泄露 `session_directory`、`file_path` 或数据库路径。
- `segment.json` 与 SQLite 冲突时是否默认保留数据并要求检查，而不是覆盖或删除。
- `mixed_preview` 来源清单是否只保存源文件 ID 与 SHA-256，不保存正文或秘密。
- 未来加入归档验证时，删除门禁是否仍独立于压缩成功状态。

## 6. 2026-06-11 最新复审状态

| P0-04 缺口 | 当前状态 | 关闭证据 |
| --- | --- | --- |
| `RecordingService` 使用仓储 | 代码存在，主程序未接入 | 服务级持久化故障测试存在；仍需真实 App 装配证明数据库状态与快照一致，SQLite 失败时后端不得启动或显示录音中 |
| 异常退出恢复扫描 | 部分关闭 | 启动 pending 标记与脱敏计数摘要已存在；正式文件核验扫描器仍未实现 |
| 片段和必需轨原子创建 | 代码存在，集成验收未完成 | 单事务 bundle 与故障回滚测试已存在；真实写盘流程仍需证明使用该接口 |
| 仓储测试路径位于会话目录内 | 已关闭 | 测试路径已改到 `/tmp/session-1/...`，且越界路径仍作为拒绝用例 |

已新增可供 Sartre 集成的独立恢复 SQL：

- `docs/sql/recovery/mark_abandoned_pending.sql`
- `docs/sql/recovery/list_pending_candidates.sql`

恢复 SQL 只负责保守 pending 标记和只读候选查询，不代替 Rust 文件完整性扫描。当前独立合同套件已扩展到 31 项并连续重复通过，新增覆盖遗留 `preparing / recording / stopping`、`writing/.part`、pending 幂等、不得误 `ready` 和不得删除。

### 最新只读安全复核

- 模拟主程序使用 `RecordingService::new()`，没有注入持久化仓储；模拟录音不会创建正式会话恢复事实。
- `Database::open` 会执行保守 pending 标记；该 SQL 不产生 `ready/recovered`，不删除记录。
- `recording_recover` 当前通过仓储执行最小只读候选扫描，只返回 pending/检查分类聚合计数、语义布尔值和稳定消息，不返回路径。
- 原始 SQLite 错误已映射为稳定脱敏消息。
- `ConservativeRecoveryFileInspector` 代码已存在，只返回 `Missing / UnsafePath / PresentUnverified`，未发现删除、改名、数据库写入或误置 `ready`。
- 该检查器已接入 `recording_recover` 的仓储报告，但未核验大小、SHA-256、音频头、时长或可解码性；不得把它或当前摘要描述为“文件已恢复”。
- 内部 `RecoveryFileCandidate` 含路径但不序列化；公开 `RecoveryReportDto` 只含聚合计数、核验布尔值和稳定消息。
- `RecoveryReportDto` 增加序列化字段白名单测试，禁止路径、SHA-256 与常见秘密字段进入前端 JSON。
- 独立纯只读文件核验参考边界已通过 8 项测试；它不连接正式数据库、不改名、不删除、不猜 `ready`，并覆盖正式文件与 `.part` 同时存在时二者均保留。

### 文件检查器接线验收门槛

- `recording_recover` 只可在 Rust 内部读取候选路径，公开 DTO、事件与日志不得出现目录、文件名、SHA-256 或原始错误；当前仓储消息泄露测试已覆盖目录与越界目标路径。
- `PresentUnverified` 只能计入“存在但未验证”，不得更新文件 `complete/recovered`、片段 `ready` 或会话有效时长。
- `Missing` 与 `UnsafePath` 只能增加脱敏计数并保留原记录，不得创建替代文件、删除或改名。
- 同一文件事实重复调用结果与聚合计数必须稳定，不生成新记录。
- 文件检查失败必须保守返回稳定错误或拒绝计数，不能跳过门禁后继续提交状态。
- 检查器底层错误只可增加 `inspectionFailedFiles`，不得进入公开消息；当前仓储故障注入测试已覆盖该边界。
