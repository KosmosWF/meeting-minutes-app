# 音频静态合同统一验证结果

更新日期：2026-06-12  
负责人：Hubble（跨平台音频工程师）

执行命令：

```sh
./experiments/probes/verify-audio-static-contracts.sh
```

统一入口依次验证：

1. 权限 observation、macOS restricted 与当前 Rust 四值兼容投影。
2. 同步门槛、有效时长与分段边界。
3. 拥有帧复制、有界 sink、queue overflow、双源 start 聚合、逐来源生命周期与 stop drain 摘要。
4. Windows 平台中立 C ABI；明确不执行 Windows SDK 编译。
5. macOS ScreenCaptureKit/Core Audio 类型与链接边界；只构建不运行。
6. macOS 探针无权限请求与采集启动 API 引用。

该入口有意不执行：

- macOS 只读运行时能力/设备查询。
- 任意权限请求。
- 任意真实音频采集或文件写入。
- Windows SDK/WASAPI 编译或运行。
- 双平台 REC-01 至 REC-16 真机验收。

统一入口通过只能证明静态合同回归通过，不能证明真实录音、真实权限、双平台或 M1 验收通过。
