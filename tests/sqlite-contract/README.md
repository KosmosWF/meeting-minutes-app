# SQLite 合同验证套件

此目录独立验证第一阶段 `0001_recording_metadata.sql`，不访问真实录音、API、凭据或项目运行数据库。

## 运行

需要系统提供 `sqlite3`：

```bash
./tests/sqlite-contract/run.sh
./tests/sqlite-contract/run_file_verification.sh
```

也可指定其他 SQLite CLI：

```bash
SQLITE3_BIN=/path/to/sqlite3 ./tests/sqlite-contract/run.sh
```

脚本每次在临时目录创建全新数据库，执行完成后自动清理，可重复运行。

所有正常文件用例都从所属片段的 `session_directory` 派生路径。测试不得通过放宽路径门禁解决失败；会话目录外路径属于必须拒绝的安全用例。

## 覆盖范围

| 用例 | 验证门槛 |
| --- | --- |
| 正常仅麦克风提交 | 完整麦克风文件可使逻辑片段进入 `ready` |
| 正常双轨提交 | 麦克风与系统轨完整后进入 `ready`，并可追加 `mixed_preview` |
| 缺轨拒绝 | 双源片段缺系统轨时不能进入 `ready` |
| `ready` 反向门禁 | 必需文件失效前必须先使父片段失效 |
| 异常恢复 | 遗留 `writing` 先标待恢复；文件可证明完整后才能提交 |
| SHA-256 与路径 | 拒绝空路径、重复路径、非 `.part` 临时路径、无效 SHA-256 和缺少时长 |
| 路径门禁 | 拒绝相对目录、明显路径穿越和会话目录外文件路径 |
| 跨平台路径 | 接受位于会话目录内的 Windows 绝对路径 |
| 冻结默认值 | 只接受 `microphone_only` / `microphone_and_system` 与冻结分段选项 |
| 第一阶段禁止删除 | 三张表的 `DELETE` 均被拒绝 |
| Schema 安全 | 版本、完整性、三表边界与无密钥字段 |
| JSON 秘密门禁 | 拒绝诊断与派生元数据中的常见秘密键 |
| Migration 重复执行 | 裸重复执行失败但不改变已有数据；版本门禁策略会跳过已执行版本 |
| Migration 事务失败 | 注入语法错误后全部 schema 和 `user_version` 回滚 |
| 恢复幂等 | 重复标记异常退出不产生重复记录或状态漂移 |
| 启动恢复状态 | 遗留 `preparing / recording / stopping` 会话统一进入 `failed + pending` |
| `.part` 恢复候选 | `writing` 片段和文件保持原状态，候选查询返回 `.part`，不得误判 `ready` |
| 恢复禁止删除 | 启动标记和候选查询前后记录数量不减少 |

失败用例只有在 SQLite 明确拒绝操作时才计为通过。

`run_file_verification.sh` 是纯测试参考边界，仅操作自动清理的临时受控文件。被测核验器只读，不接触正式数据库，不删除、不重命名、不修复文件，且所有输出均不得包含路径。套件还要求正式文件与 `.part` 同时存在时二者均保持原位，不能因优先检查正式文件而删除、覆盖或改名 `.part`。
