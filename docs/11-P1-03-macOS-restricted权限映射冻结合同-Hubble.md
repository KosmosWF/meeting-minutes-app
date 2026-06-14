# P1-03 macOS restricted 权限映射冻结合同

更新日期：2026-06-11  
负责人：Hubble（跨平台音频工程师）  
边界：只冻结权限映射与无权限静态测试；不修改前端、状态机或真实后端

## 1. 冻结决定

macOS 麦克风原生 `AVAuthorizationStatusRestricted` 的权威统一事实固定为：

```text
PermissionObservation
  state = restricted
  can_request_from_app = false
  may_require_app_restart = false
  stable_reason_code = macos_microphone_restricted
```

`restricted` 不得映射为 `denied` 或 `not_determined`，不得建议应用再次请求权限，也不得允许需要麦克风的开始操作。

## 2. 当前 Rust 四值兼容投影

当前 Rust `PermissionState` 只有：

```text
Granted | Denied | NotDetermined | Unavailable
```

在不修改该状态机/DTO 的阶段，`restricted` 的兼容投影固定为：

```text
legacy_state = Unavailable
information_loss = true
legacy_gate_allows_start = false
must_use_source_preflight = false
stable_reason_code = macos_microphone_restricted
```

`Unavailable` 不是权威原因，只是旧 DTO 的安全退化值。调用方必须保留统一 observation 或稳定原因码，不能从 `Unavailable` 反推 restricted、API 缺失或未知状态。

## 3. 完整兼容投影规则

| 统一 observation | 当前 Rust 投影 | 信息损失 | 旧门禁允许开始 | 额外规则 |
| --- | --- | --- | --- | --- |
| granted | Granted | 否 | 是 | 仍需检查 API 与设备 |
| denied | Denied | 否 | 否 | 不自动重复请求 |
| not_determined | NotDetermined | 否 | 否 | 仅显式用户动作可请求 |
| restricted | Unavailable | 是 | 否 | 保留 restricted 原因码 |
| not_granted_or_not_determined | Unavailable | 是 | 否 | 保留模糊状态 |
| unavailable | Unavailable | 否 | 否 | 表示能力/API 不可用 |
| not_applicable | Unavailable | 是 | 否 | 必须改走来源级 preflight |
| unknown | Unavailable | 是 | 否 | 默认拒绝 |

旧枚举只允许 `Granted` 通过旧门禁。Windows loopback 的 `not_applicable` 是特例：旧门禁会安全拒绝，但真实统一门禁必须根据 loopback API 与 render 端点可用性判断。

## 4. 无权限测试合同

静态测试位于 `experiments/probes/audio-permission-contract`，只传入合成整数和布尔值：

- 验证 restricted 权威 observation 的全部字段。
- 验证 restricted 兼容投影为 `Unavailable`、信息损失、拒绝开始和原因码保留。
- 验证 ScreenCaptureKit 模糊 preflight 不压成 denied。
- 验证 not_applicable 要求来源级 preflight。
- 验证未知未来值安全退化并拒绝开始。

`safety-audit.sh` 禁止探针引用权限查询、权限请求、设备枚举和采集 API。测试成功只证明映射逻辑与安全边界，不证明真实系统权限行为。

## 5. 交给 Sartre 的最小实现边界

1. 领域层新增 `PermissionObservation`，保持 `restricted` 为独立值。
2. 在适配边界提供显式旧 DTO 投影函数，不在 UI、RecordingService 或平台后端散落转换判断。
3. 旧 `PermissionState::Unavailable` 只作为兼容输出；开始门禁使用 observation/source preflight。
4. 添加纯 Rust 合成单元测试，与本探针矩阵一致。
5. 在完成上述工作前，不接真实权限请求或录音。

## 6. 验收边界

已完成验收：

- 合成 restricted 映射与旧 Rust 投影合同。
- 原因码、信息损失和旧门禁行为。
- 探针源码无权限/设备/采集 API 引用。

未完成验收：

- 真实受管 macOS 设备返回 restricted。
- 权限策略变化后的运行时事件。
- 前端提示、RecordingService 门禁或真实后端接入。
