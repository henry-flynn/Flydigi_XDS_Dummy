# Flydigi_XDS_Dummy

用于绕过 **EasyAntiCheat (EAC)** 等内核级反作弊拦截，在原生支持 DualSense 手柄协议，并且特别是飞智引擎未做适配的游戏中激活飞智空间站 **xHapticsEngine** 虚拟 DualSense（XDS 模式）总线的小工具。

> [!IMPORTANT]
> **版本兼容性说明**：`v3.0.0` 及后续版本**仅适用于新版飞智空间站（5.x 及后续版本 / xHapticsEngine）**，不再兼容旧版 **xHaptics 3.2 Beta**。如果你仍在使用旧版 xHaptics 3.2 Beta，请前往 **[Releases](../../releases)** 直接下载 **[v2.0.0](../../releases/tag/v2.0.0)**。

## 实现原理

1. **写入空间站游戏配置**：程序自动定位本机 `xHapticsEngine\config\games` 目录（支持任意安装盘符），点击**“写入配置”**即可生成标准的 `xdshost.json`（`schemaVersion: 4`、`selectedMode: "xds"`），无需重启空间站即可热生效，也无需再伪造或替换任何游戏文件。
2. **伪造游戏环境并拉起 XDS 总线**：以纯原生 Rust + Win32 API 创建一个 1×1 像素的 DirectX 11 渲染窗口、循环播放无声音频流并定期轮询 XInput 状态，让 `xHapticsEngine` 识别到 `XdsHost.exe` 后自动拉起 `xds-broker` / `xds-pad-host` 挂载全局虚拟 DualSense 手柄；同时程序通过 Windows Raw Input HID 接口实时检测挂载状态。
3. **无冲突原生直通与退出清理**：启动反作弊游戏即可通过系统标准 HID 接口与虚拟手柄通信，享受完整自适应扳机和触觉反馈；游戏结束后关闭此程序，虚拟手柄会自动卸载。

## v3.0.0 特性

- **适配新版飞智空间站（5.x+）**：手动控制**“写入配置”**与**“移除配置”**（路径：`<xHapticsEngine>\config\games\xdshost.json`），支持自动读取已有配置并热生效。
- **握把 / 扳机强度滑块**：内置与官方引擎一致的双栏滑块调整（**10%–200%，5% 步进**），支持拖动、点击、滚轮微调及双击重置为 `100%`。**强度调整须点击“写入配置”按钮后才能进行热重载应用。**
- **纯原生零依赖**：采用 Rust + 官方 `windows` crate 编写并静态链接 CRT，无需 `.NET Framework` 或 `VCRUNTIME140.dll`。
- **自动跟随系统主题与高 DPI**：标题栏与界面配色实时跟随 Windows 浅色 / 深色模式，内嵌 `PerMonitorV2` 清单，并拦截 `SC_MINIMIZE` 防止误最小化导致 DXGI 挂起。

## 下载与使用步骤

1. **下载成品**：前往右侧 **[Releases](../../releases)** 页面，下载 `v3.0.0` 版本的 `XdsHost.exe`（旧版 xHaptics 3.2 Beta 请下载 `v2.0.0`）。
2. **写入配置与调整强度**：
   * **首先确认在新版飞智空间站内没有自行配置任何针对目标游戏的音频反馈配置，如果已配置请删除，否则 XDS 会无法正常启动。**
   * 保持新版飞智 xHaptics 引擎运行，双击打开 `XdsHost.exe`；
   * 按需拖动**“握把强度”**与**“扳机强度”**滑块（10%–200%，5% 步进）；
   * 点击**“写入配置”**保存并生效——**强度调整须点击写入配置按钮后才能进行热重载应用**（若提示无权修改空间站配置，请右键以管理员身份运行一次即可）。
4. **启动并游玩**：
   * 等待界面变为绿色提示 **`● 已检测到 DualSense 虚拟手柄`**（若未自动拉起，点击**“重新握手”**）；
   * **直接启动游戏覆盖此窗口即可（切勿最小化此窗口，否则 DXGI 挂起会导致手柄断连）**；
   * 游戏结束后，切回窗口点击**“退出并卸载虚拟手柄”**；若想彻底清理空间站配置文件，点击**“移除配置”**即可。

## 从源码构建

需要 Windows x64 环境下的 Rust 工具链与 Visual Studio / MSVC Build Tools：

```powershell
cargo test --locked
cargo build --release --locked
```

构建完成后将在 `target\release\XdsHost.exe` 生成单文件可执行程序。

## 免责声明

本工具仅在本地创建标准的 DirectX 11 窗口、无声音频会话与飞智空间站 `xdshost.json` 游戏配置文件，**不读取、不修改、不注入任何游戏进程内存**，与游戏反作弊系统完全隔离。<br>
本项目代码完全由 Gemini Antigravity 构建，本人一行代码也没写，如果给你 OS 干炸了或游戏封号了请详询 Google。<br>
本人职业不是开发，不会经常维护 github 项目，所以如果您有 PR 的需求，请自行 fork 之后发布，感谢您对本项目感兴趣。<br>
本项目不得用于任何商业用途。
