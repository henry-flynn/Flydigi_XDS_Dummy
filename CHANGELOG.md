# Changelog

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
