# M1-P0-09 归档验证与禁删边界

更新日期：2026-06-12  
负责人：Hubble（跨平台音频工程师）  
边界：受控合成测试桩；不安装编码依赖、不接触真实录音、不执行删除

## 已完成

`experiments/probes/archive-validation-contract` 已冻结归档候选验证与第一阶段禁删合同：

- 验证失败始终保留全部原始录音。
- verified 必须同时满足正式输出、完整解码、播放探测、校验值、音频参数和持久化来源清单。
- verified 不等于允许删除；删除任务还需正式归档再次核验、用户明确允许和唯一持久化 source file ID 清单。
- 第一阶段只允许 dry-run 逐文件计划，禁止递归删除，真实删除调用数固定为 0。

## 与现有边界的关系

- SQLite 第一阶段三张录音表已有禁删触发器。
- Rust `archive` 模块仍只有 validation-only 声明，尚未实现本测试桩对应 DTO/状态机。
- 清理任务不得接收前端文件路径，也不得递归删除会话目录。
- 压缩、验证和未来清理必须是独立任务；验证失败不能覆盖已有成功归档。

## 仍需实现

1. Sartre 在 Rust 中实现 `ArchiveValidationFacts`、`ArchiveValidationDecision` 与 dry-run `ArchiveDeletePlan`。
2. Halley 后续显式建模 `audio_archives` 与 `archive_source_files`，由持久化来源清单驱动逐文件计划。
3. 归档事件只报告阶段、数量、原始录音仍保留和稳定原因码，不泄漏绝对路径。
4. 获得依赖许可和双平台条件后，再执行 Opus/AAC-LC/FLAC 编码、完整解码、播放、听感和体积对比。

## 验收边界

当前可以宣称：归档验证与第一阶段禁删门禁的纯合成测试桩通过。

当前不能宣称：任何压缩候选、真实归档、播放器兼容性、双平台候选对比或真实删除已经通过。
