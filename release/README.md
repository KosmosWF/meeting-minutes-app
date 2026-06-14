# 正式安装入口

当前 macOS 正式交付只认一个入口：

`release/official/会议纪要-App-macOS-arm64.dmg`

构建过程会短暂生成 `src-tauri/target/release/bundle/macos/会议纪要 App.app`，正式交付脚本在生成 DMG 后会自动删除它，避免 macOS 将其显示为第二个同名应用。

## 生成正式安装包

1. 在项目根目录运行 `npm run package:mac`。
2. 等待静态合同、前端构建、Rust 测试和 Tauri 打包全部通过。
3. 成功标志：终端最后显示 `Official installation entry`，`release/official` 中只有正式 DMG 和对应 SHA-256 文件，并且项目构建目录中不残留同名 `.app`。

该命令不会自动安装应用、弹出已挂载的 DMG，也不会请求真实录音权限。

## 避免看到两个“会议纪要 App”

1. 通过正式 DMG 把应用拖入 `/Applications`。
2. 安装完成后弹出已挂载的“会议纪要 App”磁盘映像。
3. 只从 `/Applications/会议纪要 App.app` 启动。
4. 不要从已挂载的 DMG 或 `src-tauri/target` 构建目录直接启动应用。

成功标志：启动中的应用路径为 `/Applications/会议纪要 App.app`，Finder 侧边栏不再显示已挂载的会议纪要磁盘映像。

## 验收口径

- 生成 macOS DMG 只证明当前 Mac 可构建和安装分发，不代表真实录音已验收。
- 当前未触发麦克风、屏幕录制或系统音频权限。
- Windows 安装包、双平台真实录音、双轨同步和破坏性故障测试仍需单独授权与证据。
