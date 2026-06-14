# 归档验证与第一阶段禁删测试桩

此目录使用纯内存合成事实验证 M1-P0-09 归档门禁，不编码音频、不访问真实录音文件、不修改文件系统，也不删除任何内容。

候选归档只有同时满足以下条件才进入 `verified`：

- 压缩完成且正式归档存在。
- 可从头完整解码，播放探测通过。
- 校验值、时长、采样率和声道匹配。
- 来源清单已持久化，全部来源为 complete 或 recovered。

即使候选已 verified，原始录音仍默认保留。第一阶段清理测试桩还要求：

- 持久化归档状态为 verified。
- 正式归档再次核验通过。
- 用户明确允许。
- 来源范围只来自唯一、非空的持久化 source file ID 清单。
- 必须处于 validation-only 模式。

输出只能是 dry-run 逐文件计划；递归删除永远禁止，真实删除调用计数永远为 0。

执行：

```sh
./experiments/probes/archive-validation-contract/verify.sh
```
