# macOS 第一轮录音验证工作流

更新日期：2026-06-10  
负责人：Hubble（跨平台音频工程师）  
文档性质：独立执行工作流；不修改其他 Agent 的设计文档  
适用范围：Apple Silicon Mac 上的 M1 里程碑首轮技术验证

## 1. 本轮目标与边界

本轮只为 macOS 录音适配器建立可执行的验证路径，服务于产品范围中的：

- 仅麦克风录音。
- 麦克风与电脑声音双轨录音。
- 明确状态、暂停、继续、停止与默认 10 分钟分段。
- 30 分钟稳定性与双轨同步数据。
- 权限拒绝、设备变化、睡眠和异常退出后的可解释结果。

本轮不接入 AI，不做完整界面，不安装虚拟声卡，不承诺指定应用音频捕获，也不实际删除原录音。

本次环境审计只执行了系统信息读取、SDK 头文件检查和临时的编译/链接探针。**未发起真实录音、未请求麦克风或屏幕与系统音频录制权限、未修改 TCC 权限、未安装依赖。**

## 2. 本机审计结论

### 2.1 目标机器

| 项目 | 审计结果 | 判定 |
| --- | --- | --- |
| 机器 | MacBook Air，型号标识 `Mac17,3` | 符合目标设备类型 |
| 芯片 | Apple M5，10 核，`arm64` | 符合 Apple Silicon 目标 |
| 内存 | 16 GB | 足够第一轮验证 |
| 系统 | macOS `26.5.1`，Build `25F80` | 可验证当前系统；不能替代 macOS 13 最低基线实测 |
| 工作区可用空间 | 约 382 GiB | 足够 30 分钟双轨 PCM 验证 |
| `~/Documents` | 当前用户可写 | 满足默认保存目录的静态前置条件 |

当前系统报告的音频设备：

| 设备 | 类型 | 当前格式 |
| --- | --- | --- |
| MacBook Air 麦克风 | 默认内置输入，1 声道 | 48 kHz |
| “Kosmos 的 iPhone 16 Pro”的麦克风 | 连续互通输入，1 声道 | 48 kHz |
| MacBook Air 扬声器 | 默认内置输出，2 声道 | 48 kHz |

首轮真实录音应先使用内置麦克风和内置扬声器。iPhone 连续互通麦克风应作为后续设备变化/无线输入风险样本，不作为首个成功路径。

### 2.2 Apple 开发工具与 SDK

| 项目 | 审计结果 | 判定 |
| --- | --- | --- |
| Active Developer Directory | `/Library/Developer/CommandLineTools` | 已安装 Command Line Tools |
| Command Line Tools | `26.5.0` | 可进行本地原生编译与链接 |
| macOS SDK | `26.5` | 包含所需框架 |
| Apple Clang | `21.0.0` | 可用 |
| Swift | `6.3.2` | 可用，但首轮桥接不要求 Swift |
| 完整 Xcode.app | 未发现；`xcodebuild` 不可用 | 不阻塞最小原生探针；后续完整 App 打包、签名流程需单独验证 |
| `codesign` / `security` / `lipo` | 系统工具可用 | 可支持后续签名检查和架构检查 |

已确认 SDK 中存在并可链接：

- `ScreenCaptureKit.framework`
- `AVFoundation.framework`
- `AVFAudio.framework`
- `CoreAudio.framework`
- `AudioToolbox.framework`
- `CoreMedia.framework`
- `CoreGraphics.framework`

编译与链接探针结果：

- 包含 `ScreenCaptureKit`、`AVFoundation`、`CoreAudio`、`CoreMedia` 的 Objective-C 头文件检查通过。
- 原生 arm64 Mach-O 链接通过。
- 指定最低部署版本 `macOS 13.0` 的链接通过。
- 临时探针只被链接，未运行，并已删除。

本机 SDK 头文件确认：

- `SCStreamOutputTypeAudio`、`capturesAudio`、`sampleRate`、`channelCount`、`excludesCurrentProcessAudio` 从 macOS 13.0 可用。
- `SCStreamOutputTypeMicrophone`、`captureMicrophone`、`microphoneCaptureDeviceID` 从 macOS 15.0 才可用。
- `CGPreflightScreenCaptureAccess()` 可只读检查屏幕捕获授权；`CGRequestScreenCaptureAccess()` 会发起请求，不能在静态检查或普通能力查询中调用。
- `AVCaptureDevice.authorizationStatus(for: .audio)` 可只读检查麦克风授权；请求授权必须由显式用户操作触发。

### 2.3 当前缺失的工程依赖

本机当前命令路径中未发现：

- Rust：`rustc`、`cargo`、`rustup`
- 前端/Tauri 构建：`node`、`npm`、`cargo-tauri`
- 可选构建工具：`cmake`、`ninja`、`pkg-config`
- 媒体检查工具：`ffmpeg`、`ffprobe`
- Homebrew

判定：

1. **当前可以编译原生 Objective-C 音频探针，但不能构建项目约定的 Rust/Tauri 应用。**
2. 首轮采集与 WAV 落盘不依赖 `ffmpeg`；但完整解码检查、媒体信息核对和后续 Opus/FLAC 候选验证需要增加媒体工具或等价库。
3. `cmake`、`ninja`、`pkg-config` 不是 ScreenCaptureKit/Core Audio 最小实现的硬依赖，只有选择带原生构建步骤的第三方编码库时才需要。
4. 完整 Xcode 是否作为发布构建必需条件，应留到 Tauri 打包、签名、公证工作流验证时决定；本轮不应因此阻塞采集适配器实现。

### 2.4 权限状态

本轮没有运行会触发 TCC 交互的程序，因此以下状态均为“未验证”，不能推断为已授权或已拒绝：

- 麦克风权限。
- 屏幕与系统音频录制权限。
- 权限变更后是否要求重启当前 App 构建。

能力查询与权限请求必须分开：

```text
recording_get_capabilities
  → 只读查询，不请求权限

用户点击“允许麦克风”或“允许系统音频”
  → 才调用相应 request API
```

## 3. macOS 实现路线

### 3.1 基线决定

第一轮最低部署目标使用 `macOS 13.0`：

- 系统音频：`ScreenCaptureKit`
- 麦克风：`AVAudioEngine` 采集，Core Audio 提供设备枚举和变化监听
- 状态机、统一时钟、缓冲、分段、WAV 写盘、校验和恢复：Rust

不把 macOS 15 的 ScreenCaptureKit 麦克风输出作为基线。它可以在后续作为实验分支，与独立麦克风采集路线比较同步和稳定性，但不能替代 macOS 13 兼容路径。

### 3.2 ScreenCaptureKit 系统音频路线

最小系统音频流按以下方式建立：

1. 使用 `CGPreflightScreenCaptureAccess()` 做无弹窗授权预检查。
2. 仅在用户明确授权操作后调用请求 API。
3. 通过 `SCShareableContent` 取得显示器，并建立显示器级 `SCContentFilter`。
4. 创建 `SCStreamConfiguration`：
   - `capturesAudio = true`
   - `sampleRate = 48_000`
   - `channelCount = 2`
   - `excludesCurrentProcessAudio = true`
5. 只注册 `.audio` 类型的 `SCStreamOutput`，不保存视频样本。
6. 在串行采集队列中读取 `CMSampleBuffer` 的时间戳、格式和音频缓冲区，立即复制到有界队列。
7. `SCStreamDelegate` 收到停止或错误时，将系统轨标记为中断，并由 Rust 状态机决定进入 `degraded` 或 `failed`。

首轮必须验证的假设：

- 不注册视频输出时，系统音频是否持续稳定交付。
- `excludesCurrentProcessAudio = true` 是否确实排除本 App 的预览播放。
- 无系统声音时，是收到静音样本还是暂时无回调；两者都不能误判为崩溃。
- 输出设备切换、显示变化、睡眠分别会产生什么错误与恢复行为。

### 3.3 Core Audio / AVAudioEngine 麦克风路线

最小麦克风流：

1. 使用 `AVCaptureDevice.authorizationStatus(for: .audio)` 做无弹窗权限查询。
2. 使用 Core Audio 枚举输入设备、稳定 ID、默认设备、采样率和声道数。
3. 首个实验只打开默认内置麦克风。
4. 从 `AVAudioEngine.inputNode` 获取原生格式并安装 tap。
5. tap 回调只复制 PCM 数据、`AVAudioTime`/host time 和帧数到有界队列，不写文件、不重采样、不记录 SQLite。
6. Rust 写盘线程保存麦克风原始轨；需要统一到 48 kHz 时，在采集回调外转换。
7. 监听默认输入、设备存活和格式变化；不得在设备变化时静默切换。

选择 `AVAudioEngine + Core Audio` 而不是仅使用 `AVAudioEngine` 的原因：前者负责低复杂度采样，后者补足稳定设备标识、设备列表和变化监听，满足上层 `list_devices` 与故障诊断合同。

### 3.4 Rust 与原生桥接边界

建议首轮使用薄 Objective-C 桥接层，避免第一步依赖 ScreenCaptureKit Rust crate 的 API 覆盖进度。

```text
Rust AudioCaptureBackend
  ├─ 权威状态机、命令幂等、统一单调时钟
  ├─ 有界队列、丢帧计数、双轨同步观测
  ├─ 分段、WAV 写盘、元数据、SHA-256
  └─ 调用 C ABI
       └─ Objective-C macOSAudioBridge
            ├─ ScreenCaptureKit 系统音频
            ├─ AVAudioEngine 麦克风
            └─ Core Audio 设备与变化通知
```

原生桥接层只暴露：

- 无弹窗能力/权限状态查询。
- 设备枚举。
- `start`、`pause`、`resume`、`stop`。
- 音频包回调：轨道角色、PTS/host time、帧数、ASBD/格式、PCM 字节。
- 流错误和设备变化回调。

Rust 回调必须在原生回调返回前复制数据，不持有 `CMSampleBuffer`、`AudioBufferList` 或 Objective-C 对象指针。原生采集回调不得直接写盘、重采样、计算 SHA-256 或发 Tauri 事件。

建议下一步直接创建的代码边界：

```text
src-tauri/src/platform/macos/
  mod.rs
  screencapture_backend.rs
  native/
    macos_audio_bridge.h
    macos_audio_bridge.m

src-tauri/src/audio/
  frame.rs
  segment_writer.rs
  synchronizer.rs
```

`screencapture_backend.rs` 实现架构文档中的 `AudioCaptureBackend`。`macos_audio_bridge.m` 不承载业务状态机。

## 4. 技术依赖清单

### 4.1 开始实现前必须具备

| 依赖 | 用途 | 当前状态 |
| --- | --- | --- |
| Apple Command Line Tools + macOS SDK | 编译并链接原生桥接 | 已具备 |
| Rust stable + Cargo + Apple Silicon target | Rust 核心与 Tauri 后端 | 缺失 |
| Node.js LTS + npm | React/Tauri 前端构建 | 缺失 |
| Tauri CLI | 应用运行与打包 | 缺失 |
| `NSMicrophoneUsageDescription` | 麦克风权限用途说明 | 待 App 配置 |
| macOS 最低部署目标 `13.0` | 防止误用新系统 API | 待项目配置 |

安装依赖属于环境变更，必须由用户确认后执行。安装完成后先运行版本检查和空项目构建，不直接开始录音。

### 4.2 首轮 Rust/构建依赖建议

以下是职责建议，不锁定具体版本，版本应在创建项目并解析兼容性后确定：

| 依赖类别 | 建议用途 |
| --- | --- |
| `cc` build dependency | 编译 Objective-C 桥接层 |
| `serde` / `serde_json` | 会话与片段元数据 |
| `uuid` | 会话与片段 ID |
| 有界通道实现 | 采集回调到写盘线程；必须支持容量限制和丢帧统计 |
| `sha2` | 安全关闭后的 SHA-256 |
| WAV 写入库或自有最小 writer | PCM 16-bit 分段写盘与关闭时修复文件头 |

构建脚本需要链接：

```text
ScreenCaptureKit
AVFoundation
AVFAudio
CoreAudio
AudioToolbox
CoreMedia
CoreGraphics
Foundation
```

### 4.3 第二批验证依赖

| 依赖 | 用途 | 是否阻塞最小采集 |
| --- | --- | --- |
| `ffprobe`/等价媒体探针 | 核对时长、采样率、声道和可完整解码 | 不阻塞采集，阻塞完整验收 |
| `ffmpeg` 或受控编码库 | Opus/FLAC/AAC 候选对比 | 不阻塞采集 |
| 完整 Xcode、签名身份、公证凭据 | 发布构建与最终权限体验 | 不阻塞最小采集 |
| 一台 macOS 13 测试机 | 最低版本真实验证 | 不阻塞当前机开发，阻塞兼容性结论 |

## 5. 最小实验顺序

所有“运行采集”步骤都必须先取得用户确认。每一步只在上一项通过后继续。

### E0：静态构建门禁，不运行采集

目标：

- 创建 macOS 桥接空壳。
- 编译并链接目标为 arm64、最低 macOS 13.0。
- 确认未引用 macOS 15 才有的麦克风 API。

通过标准：

- Rust/Tauri 后端和原生桥接可构建。
- 产物架构为 arm64。
- 构建日志无未解析框架或符号。

### E1：无弹窗能力与权限状态探针

只调用：

- `CGPreflightScreenCaptureAccess()`
- `AVCaptureDevice.authorizationStatus(for: .audio)`
- Core Audio 设备枚举

通过标准：

- 不弹出系统权限窗口。
- 返回麦克风与系统音频两个独立状态。
- 能列出内置麦克风，并记录稳定 ID、声道、采样率和默认状态。
- 未授权时不创建录音会话，不显示 `recording`。

### E2：用户确认后的仅麦克风短录音

顺序：1 分钟 -> 10 分钟 -> 分段验证。

通过标准：

- 输出 `microphone.wav` 和最小元数据。
- 文件可播放、时长误差可解释、无持续丢帧。
- 停止后 WAV 文件头、大小、帧数和 SHA-256 完整。

### E3：用户确认后的仅系统音频短录音

顺序：1 分钟 -> 10 分钟 -> App 自身预览排除实验。

通过标准：

- 仅产生 `system.wav`，不保存屏幕视频。
- 能录到电脑播放内容。
- 无系统声音不报崩溃。
- 记录 `excludesCurrentProcessAudio` 实测结果。

### E4：用户确认后的双轨短录音

顺序：2 分钟双轨 -> 暂停/继续 -> 停止幂等 -> 自定义短分段。

通过标准：

- 同一逻辑片段下分别生成 `microphone.wav` 和 `system.wav`。
- 两轨有共同片段序号、统一有效录音时间线和独立原始时间戳。
- 暂停期间有效时长不增长；恢复后不擅自补静音。
- 重复停止不重复提交文件。

### E5：用户确认后的 30 分钟双轨稳定性

在第 5、15、30 分钟放置可测同步标记。

通过标准：

- 默认 10 分钟分段得到预期逻辑片段，每段可独立播放。
- 内存不持续无界增长。
- 记录双轨同步偏差趋势；若持续增长，进入漂移补偿设计，不以简单拼接结案。

### E6：故障实验

依次验证，不并发注入：

1. 麦克风断开或失效。
2. 默认输出设备切换。
3. 系统睡眠与唤醒。
4. 写盘失败模拟。
5. 进程异常结束后的临时 WAV 恢复。

通过标准：

- 已提交片段保留。
- 受影响轨道、错误、已保存范围和建议动作明确。
- 不静默改设备，不静默假装恢复正常录音。

## 6. 每次实验必须收集的验收数据

### 6.1 环境与配置

- App 版本/commit、构建模式、最低部署目标。
- macOS 版本、机器型号、CPU 架构、内存。
- 麦克风与输出设备稳定 ID、显示名、传输类型、默认状态。
- 两轨原生采样率、目标采样率、声道、样本格式。
- 分段时长、队列容量、写盘目录可用空间。
- 开始时两个权限状态；是否发生权限变更或要求重启。

### 6.2 每轨数据

- 首个样本 PTS/host time。
- 累计收到帧数、累计写入帧数、丢帧数。
- 回调包数量、最大回调间隔、最大队列深度。
- 每段帧数、时长、文件大小、SHA-256、关闭状态。
- 流中断时间、错误域/错误码、受影响轨道。

### 6.3 同步、性能与用户可见状态

- 第 5、15、30 分钟的双轨同步偏差毫秒数。
- 同步偏差是否随时间单向增长。
- 进程峰值内存、平均/峰值 CPU。
- `preparing -> recording` 用时；停止到全部文件提交用时。
- 状态事件序列和有效录音时长。
- 回听开头、中间、结尾的可听结果。

首轮数据判定门槛：

| 指标 | 首轮门槛 |
| --- | --- |
| 开始状态 | 权限与目录满足后 2 秒内进入明确 `recording` |
| 文件 | 所有已完成段可独立播放，非零且可读到结尾 |
| 帧与时长 | 元数据时长与帧数计算一致；差异需记录原因 |
| 丢帧 | 正常路径目标为 0；任何非零均需定位 |
| 内存 | 30 分钟内不得持续线性增长 |
| 同步 | 必须给出 5/15/30 分钟实测值；未测不得宣称通过 |
| 状态 | 权限拒绝、静音、流中断和写盘失败不得混为同一错误 |

同步补偿是否必须实现，不在没有 30 分钟数据前设武断阈值。若偏差持续增长，即使结尾听感暂时可接受，也应记录为需要基于时间戳的重采样/补偿。

## 7. 风险与控制

| 风险 | 首轮控制 |
| --- | --- |
| 当前系统过新，掩盖 macOS 13 问题 | 编译最低目标 13.0，并安排真实 macOS 13 设备复测 |
| 误用 macOS 15 ScreenCaptureKit 麦克风 API | 基线麦克风固定走 AVAudioEngine/Core Audio；新 API 只做条件实验 |
| 权限查询意外触发弹窗 | 能力查询只用 preflight/status API；request API 仅绑定显式用户操作 |
| ScreenCaptureKit 只消费音频的行为存在系统差异 | E3 单独验证，不直接进入双轨长测 |
| App 自身播放被系统轨再次录入 | 配置并实测 `excludesCurrentProcessAudio = true` |
| 两轨来自不同时间基准并逐渐漂移 | 保存每包时间戳与帧数，在 5/15/30 分钟量化 |
| 音频回调阻塞导致丢帧 | 回调只复制到有界队列；写盘、转换、哈希全部后台执行 |
| 缓冲区无界增长 | 队列固定容量，满时计数并明确进入 degraded/failed |
| 输出或输入设备变化后静默切换 | 监听变化并停止/降级，要求用户明确选择恢复方式 |
| 异常退出导致 WAV 头未完成 | 临时文件 + journal + 恢复扫描；正式文件只在关闭成功后原子提交 |
| 当前缺 Rust/Node，无法进入 Tauri 实现 | 先经用户确认安装最小工具链，再完成 E0 |
| 后续媒体验证工具缺失 | 采集通过后补齐 ffprobe/等价能力，未完整解码前不做归档结论 |

## 8. 下一步可直接实现的代码边界

在用户确认安装最小工具链后，下一实现批次应严格限制为：

1. 创建 Rust/Tauri 最小工程与 macOS 条件编译模块。
2. 实现只读 `recording_get_capabilities` 和 `recording_list_devices`。
3. 创建 Objective-C 桥接层，并通过 E0 静态构建门禁。
4. 为权限状态映射、设备 DTO、状态机非法转换编写单元测试。
5. 在取得用户明确同意前停在 E1，不调用任何 request API，不启动 `SCStream` 或 `AVAudioEngine`。

首批代码不实现：

- 真实录音启动。
- 权限请求按钮行为。
- 混音、重采样、压缩、AI 或完整 UI。
- 自动设备切换。
- macOS 15 ScreenCaptureKit 麦克风分支。

达到 E1 后，应输出一份机器能力报告，确认权限流程设计和设备 DTO 无误，再进入需要真实录音的 E2。

## 9. 当前结论

这台 Mac 的硬件、系统 SDK、原生框架、存储空间和 Objective-C 编译/链接能力足以开始 macOS 音频适配器的静态实现。ScreenCaptureKit 系统音频的 macOS 13 API 和 Core Audio/AVAudioEngine 麦克风路线均在本机 SDK 中得到确认。

当前阻塞项是 Rust、Node/Tauri 工具链尚未安装；媒体完整解码与压缩验证工具也尚未具备。权限状态和真实采集行为有意保持未验证，因为本轮禁止发起权限请求或真实录音。
