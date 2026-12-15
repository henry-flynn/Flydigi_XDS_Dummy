# Flydigi_XDS_Dummy

用于绕过 **EasyAntiCheat (EAC)** 等内核级反作弊拦截，在原生支持 DualSense 手柄协议的游戏中强制激活飞智 **xHaptics 3.2 Beta** 虚拟 DualSense（XDS 模式）总线的小工具。

## 实现原理

1. **伪造游戏环境骗过注入探测**：程序以纯原生 Rust + Win32 API 构建，在后台以极低开销（0% CPU/GPU）创建一个 1×1 像素的 DirectX 11 渲染窗口、循环播放无声音频流并定期轮询 XInput 状态，让飞智 xHaptics 误以为“真游戏已启动”并完成注入握手，从而避开对反作弊游戏主进程的直接探测与拦截。
2. **拉起全局虚拟 DualSense 总线**：握手成功后，xHaptics 会在 Windows 系统底层挂载一个全局可见的虚拟 DualSense 手柄设备；程序同时会实时查询系统 HID 设备列表，直观展示虚拟 DualSense 是否已成功挂载。
3. **无冲突原生直通与退出清理**：随后启动反作弊游戏即可直接通过系统标准 HID 接口与该虚拟手柄通信，享受完整的自适应扳机和触觉反馈；游戏结束后关闭此程序，虚拟手柄也会随之自动卸载。

## v2.0.0 特性（原生 Rust 重构）

- **纯原生零依赖**：完全采用 Rust + 官方 `windows` crate 编写并静态链接 CRT，无需 `.NET Framework` 或 `VCRUNTIME140.dll`，单文件约 215 KB，保持 0% CPU/GPU 占用。
- **实时连接检测与重新握手**：通过 Windows Raw Input HID 接口实时检测 DualSense（`VID 0x054C` / `PID 0x0CE6`, `0x0DF2`）连接状态；若先打开宿主再启动 xHaptics，可点击**“重新握手”**立即重新触发初始化。
- **自动跟随系统主题**：窗口标题栏与界面配色自动适配 Windows 浅色 / 深色模式，并支持系统切换主题时实时刷新。
- **高 DPI 清晰渲染与防误最小化**：内嵌 `PerMonitorV2` 清单保证高分屏字体锐利，并在消息循环中拦截 `SC_MINIMIZE` 防止误触最小化导致 DXGI 挂起。

## 下载与使用步骤

1. **下载成品**：前往右侧 **[Releases](../../releases)** 页面，下载最新版本的 `XdsHost.exe`。
2. **绑定启动检测**：打开飞智 **xHaptics 3.2 Beta**，将你想启用 XDS 模式的游戏启动检测路径指定为 `XdsHost.exe`。
3. **先开宿主再开游戏**：
   * 双击运行 `XdsHost.exe`，等待界面变为绿色提示 **`● 已检测到 DualSense 虚拟手柄 (0% 占用)`**（如果此前未打开 xHaptics，开启后点击界面上的**“重新握手”**即可）。
   * **直接启动游戏覆盖此窗口即可（切勿最小化此窗口，否则 DXGI 挂起会导致手柄断连）**。
   * 游戏结束后，切回窗口点击**“退出并卸载虚拟手柄”**。

## 从源码构建

需要 Windows x64 环境下的 Rust 工具链与 Visual Studio / MSVC Build Tools：

```powershell
cargo test --locked
cargo build --release --locked
```

构建完成后将在 `target\release\XdsHost.exe` 生成单文件可执行程序。

## 免责声明

本工具仅在本地创建标准的 DirectX 11 窗口与无声音频会话，**不读取、不修改、不注入任何游戏进程内存**，与游戏反作弊系统完全隔离。<br>
本项目代码完全基于 Gemini 4 Hydrogen 构建，本人一行代码也没写，如果给你 OS 干炸了或游戏封号了请详询 Google。<br>
本人职业不是开发，不会经常维护 github 项目，所以如果您有 PR 的需求，请自行 fork 之后发布，感谢您对本项目感兴趣。<br>
本项目不得用于任何商业用途。
