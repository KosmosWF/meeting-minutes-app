# 统一音频权限静态映射探针

此探针只验证平台权限观察值到统一 DTO 的静态映射，不调用任何操作系统权限 API。

```sh
./experiments/probes/audio-permission-contract/verify.sh
```

关键规则：

- macOS 麦克风 `restricted` 保持为 `restricted`，不得压成 `denied`。
- 向当前四值 Rust `PermissionState` 兼容投影时，`restricted` 固定投影为 `Unavailable`，同时标记 `information_loss=true`、保留 `macos_microphone_restricted`，旧门禁不得允许开始。
- macOS 系统音频 preflight=false 保持为 `not_granted_or_not_determined`。
- Windows loopback 权限为 `not_applicable`，不得错误复用麦克风权限。
- 未识别的未来平台值映射为 `unknown` 并阻止开始，不得默认授予。
- `can_request_from_app` 与 `may_require_app_restart` 不从状态字符串临时猜测。

建议 Rust 使用 `PermissionObservation` 结构承载这些字段。若暂时保留旧 `PermissionState`，应使用已冻结的 `MMLegacyRustPermissionProjectionDto` 语义：旧枚举只是兼容输出，统一 observation 才是权威事实。

`not_applicable` 投影到旧枚举时也会安全退化为 `Unavailable`，但同时固定 `must_use_source_preflight=true`。这表示 Windows loopback 不能使用旧权限门禁决定可用性。

`verify.sh` 会先执行源码安全审计，再编译并运行纯合成值测试。安全审计禁止权限查询、权限请求、设备枚举和采集 API 引用。
