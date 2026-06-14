# Windows WASAPI 静态音频合同探针

本目录定义 Windows 麦克风与系统 loopback 的平台合同和最小真机编译策略。

## 当前 Mac 可验证内容

```sh
./experiments/probes/windows-audio-contract/verify-interface.sh
```

该命令只验证：

- 平台中立 C ABI 可由 C11 消费者编译和使用。
- 多缓冲区、device position、QPC position、帧数和事件 DTO 的布局可消费。
- 冻结同步门槛与 Windows 11 build 22000 基线常量。
- Windows 类型探针源码不包含 COM 初始化、设备激活、流启动或取样调用。

**该命令不使用 Windows SDK，不能证明 WASAPI 类型或链接在 Windows 上通过。**

## WASAPI 路线

- 麦克风：`eCapture` 端点，WASAPI shared mode，事件驱动采集。
- 系统音频：`eRender` 端点，WASAPI shared mode + `AUDCLNT_STREAMFLAGS_LOOPBACK`。
- 双源使用两个独立 client/capture client；分别保存原始时间和帧计数。
- `IAudioCaptureClient::GetBuffer` 返回的 device position 与 QPC position必须保留。
- loopback 静音包、暂时无包和流失败必须区分。
- `IMMNotificationClient` 设备事件只转成结构化后端事件；第一阶段不自动切换设备。
- 生命周期操作返回逐来源结果；双源只有两个请求来源都成功才能提交成功状态。
- `packet_gap` 表示 WASAPI/设备时间线缺包；`queue_overflow` 表示应用侧有界 sink 无法接收帧，两者不得混用。

WASAPI 常见 shared-mode 数据通常是单个交错缓冲区，但统一 C ABI 仍支持多平面，方便 Rust 使用同一帧所有权模型处理 macOS 与 Windows。

`MMWAudioPacketDto`、其 `buffers`/`data`、事件字符串和生命周期报告中的指针均为调用期借用；Rust FFI 必须在回调或原生函数返回前复制所需数据。C ABI 不赋予调用方释放这些指针的权利。

## 权限与来源

- 麦克风受 Windows 隐私设置影响，必须在开始前观察并提供明确提示。
- loopback 不应错误依赖麦克风权限；合同中使用 `not_applicable` 表达这一点。
- 权限变化作为后端事件报告，不由平台回调直接改变应用状态。
- 用户侧不提供 system-only 模式；system-only 仅用于诊断。
- 双源开始时麦克风或 render/loopback 任一不可用都必须拒绝开始。

## Windows 真机最小编译

在已安装 Visual Studio Build Tools 或 Visual Studio、Windows 11 SDK 的 `x64 Native Tools Command Prompt` 中：

```bat
cd /d <repo>\experiments\probes\windows-audio-contract
if not exist build mkdir build
cl /nologo /std:c++17 /W4 /WX /D_WIN32_WINNT=0x0A00 windows_type_probe.cpp contract_constants.c /Fe:build\windows-type-probe.exe
build\windows-type-probe.exe
```

预期：

- 编译器目标为 x64。
- Windows SDK 能解析 `IMMDeviceEnumerator`、`IAudioClient`、`IAudioCaptureClient`、`IMMNotificationClient` 和 loopback 常量。
- 程序只验证类型与 ABI 版本，不初始化 COM、不打开设备、不录音、不请求权限。
- `MM_WINDOWS_MIN_BUILD=22000` 是产品验证基线常量；此无设备类型探针不会自行检查运行系统 build。

`contract_constants.c` 避免使用 designated initializer，以降低 MSVC C 模式兼容风险。若后续实现引用 `CoCreateInstance`、MMCSS 或属性系统，再按实际符号添加 `Ole32.lib`、`Avrt.lib`、`Uuid.lib`、`Propsys.lib`；不要在静态类型探针中提前掩盖缺失依赖。

## 后续真实验证命令边界

真实 WASAPI 实验必须另行取得用户同意。届时命令应拆分为：

```text
windows-type-probe.exe        # 无设备访问
windows-readonly-probe.exe    # 只枚举端点/格式/权限观察
windows-microphone-probe.exe  # 真实麦克风采集，需确认
windows-loopback-probe.exe    # 真实系统音频采集，需确认
windows-dual-source-probe.exe # 真实双源与同步，需确认
```

不得用静态类型探针结果宣称 Windows 录音或 loopback 已通过。

## 仍需推进的合同边界

- 当前生命周期报告能表达逐来源状态和最后时间戳，但停止报告尚未表达逐来源 drain 完成、保留帧数和丢弃帧数；应在统一 Rust `StopCaptureReport` 定型后再升级 ABI。
- 当前 C ABI 没有注册/注销回调或启动函数；它只冻结 DTO 与回调签名，不代表真实后端接入边界已经实现。
- Windows 真机必须验证 `queue_overflow` 来自应用有界队列，`packet_gap` 来自 WASAPI 时间线，两类计数可独立验收。
