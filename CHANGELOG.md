# Changelog

## v3.0.0

> **兼容性变更**：本版本仅适用于新版飞智空间站（5.x 及后续版本 / `xHapticsEngine`），不再兼容旧版 `xHaptics 3.2 Beta`；旧版用户请继续使用 `v2.0.0`。

- **飞智空间站配置管理**：新增 `src/flydigi.rs`，自动通过服务注册表 `xHapticsXdsBroker`、卸载项及默认路径定位 `<xHapticsEngine>\config\games`，启动时仅做只读检测，不自动改写外部目录。
- **写入 / 移除配置按钮**：支持手动向空间站写入标准 `schemaVersion: 4` 的 `xdshost.json`（支持热生效，无需重启空间站）以及随时一键移除；若遇到 `Program Files` 权限不足，会在界面给出以管理员身份运行一次的明确提示。
- **握把与扳机强度滑块**：新增双缓冲自绘滑块，支持 `10%–200%`（`5%` 步进）调整 `gripGain` / `triggerGain`，支持鼠标拖动、点击跳转、滚轮微调与双击重置 `100%`，并完整跟随系统浅色/深色主题与高 DPI 缩放；**强度调整须点击“写入配置”按钮后才能进行热重载应用**。
- **自定义应用图标**：内嵌多分辨率 DualSense 图标（`assets/icon.ico`，16/24/32/48/64/256），同时作为程序文件图标与窗口标题栏/任务栏图标。
- **界面精简**：移除状态提示中的 `(0% 占用)` 字样，布局升级为两行操作按钮与清晰的配置文件状态提示。

## v2.0.0

- **原生 Rust 重构**：从 C# WinForms 完全重写为纯原生 Rust + Win32 API 程序（基于 `windows` 0.61 crate），启用静态 CRT（`+crt-static`）、`opt-level = "z"` 与 LTO，零 `.NET` / `VCRUNTIME140.dll` 运行时依赖。
- **兼容与初始化机制**：实现 STA COM 初始化、显示窗口后同步触发初始化，以及对 `d3d11.dll`、`winmm.dll`、`xinput1_4.dll` 的动态延迟加载（`LoadLibraryW` + `GetProcAddress`），确保飞智 xHaptics 稳定握手。
- **DualSense HID 实时检测**：新增 Raw Input HID 设备查询模块，实时显示“等待 xHaptics 连接”或“已检测到 DualSense 虚拟手柄”状态。
- **重新握手按钮**：支持在不重启程序的情况下按需重新初始化 DX11、无声音频会话与 XInput 轮询。
- **系统主题自适应**：通过注册表 `AppsUseLightTheme` 与 `DwmSetWindowAttribute` 让标题栏与界面自动跟随 Windows 浅色/深色主题，并支持实时响应 `WM_SETTINGCHANGE` / `WM_THEMECHANGED`。
- **高 DPI 与防误最小化**：嵌入 `PerMonitorV2` 与 Common-Controls v6 清单，支持 `WM_DPICHANGED` 动态缩放，并拦截 `SC_MINIMIZE` 防止 DXGI 挂起。
- **CI 构建更新**：将 `.github/workflows/build.yml` 切换为 Rust 工具链执行 `cargo test --locked` 与 `cargo build --release --locked`。

## v1.0.0.0

- 初始 C# WinForms 实现（`xds_simple_gui.cs`），通过 1×1 DirectX 11 窗口、无声 WAV 循环与 XInput 轮询拉起 xHaptics 虚拟 DualSense 总线。
