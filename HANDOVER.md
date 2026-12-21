# HANDOVER.md — Flydigi_XDS_Dummy 项目交接文档

> 本文档用于在家庭 / 办公室不同 Windows 电脑上的 **Antigravity** 会话间快速恢复完整上下文。新会话接手时请先通读本文件，再按用户新指令开展工作。

---

## 1. 项目现状与版本基线

- **仓库地址**：`https://github.com/henry-flynn/Flydigi_XDS_Dummy.git`
- **默认分支**：`main`
- **当前提交**：`942a1bb` (`Release v3.0.0: Flydigi 5.x config manager, sliders, and custom icon`)
- **已存在标签**：`v1.0.0.0`（旧 C# WinForms）、`v2.0.0`（Rust 原生，兼容旧版 xHaptics 3.2 Beta）、`v3.0.0`（Rust 原生，仅适配新版飞智空间站 5.x+ / `xHapticsEngine`）
- **兼容性边界**：
  - **`v3.0.0` 及后续版本仅适用于新版飞智空间站（5.x 及后续版本 / `xHapticsEngine`）**，不再兼容旧版 `xHaptics 3.2 Beta`；
  - 旧版 `xHaptics 3.2 Beta` 用户统一指引使用 Release **`v2.0.0`**。
- **实测状态**：
  - `v3.0.0` 已在真机上通过飞智空间站 `5.1.0.6` 热加载拉起虚拟 DualSense（`xds-broker` → `xds-pad-host`）；
  - 已通过 `https://ds.daidr.me/` 与实机游戏 ***ACE COMBAT 8*** 验证触觉反馈与自适应扳机正常；
  - `cargo test --locked`：**9/9 单元测试通过，零警告**；
  - `cargo build --release --locked`：**零警告**，产物 `target\release\XdsHost.exe`（**322,560 字节**，内嵌 6 分辨率自定义 DualSense 图标）。

---

## 2. 代码结构与模块职责

| 文件 | 职责说明 |
| --- | --- |
| `Cargo.toml` / `Cargo.lock` | 包名 `flydigi-xds-dummy`，版本 `3.0.0`，目标二进制 `XdsHost`；**唯一外部依赖**为 `windows = "0.61"`（已锁版本），`release` 启用 `opt-level = "z"`、`lto = true`、`codegen-units = 1`、`panic = "abort"`、`strip = "symbols"` |
| `.cargo/config.toml` | 为 `x86_64-pc-windows-msvc` 启用 `target-feature=+crt-static`，消除 `VCRUNTIME140.dll` 依赖 |
| `app.manifest` | 内嵌 `asInvoker`、`PerMonitorV2` 高 DPI、Common-Controls `6.0.0.0`、`version="3.0.0.0"`（**严禁添加 Win10 `<supportedOS>` GUID**，详见第 4 节） |
| `build.rs` | 嵌入 `app.manifest`，并以**纯 Rust** 将 `assets/icon.ico` 编译为 Win32 `.res` 链接进 `XdsHost.exe`（零 `rc.exe` / 零额外 crate 依赖） |
| `assets/icon.ico` | 用户提供的 DualSense 透明线条图标，共 6 帧（`16/24/32/48/64` 32 位透明 DIB + `256` 无损 PNG，44,158 字节） |
| `src/main.rs` | `#![windows_subsystem = "windows"]`；纯 Win32 主窗口（`408x238` @96 DPI）、STA COM 守卫、动态 `LoadLibraryW` 轮询 XInput、双缓冲无闪烁自绘强度滑块（10%–200%，5% 步进，支持拖动/点击/滚轮/双击重置 100%）、2 行 4 按钮（`写入配置` / `移除配置` / `重新握手` / `退出并卸载虚拟手柄`）、`SC_MINIMIZE` 拦截、系统主题实时切换、`WM_DPICHANGED` 自适应、图标资源 ID `1` 加载为 `hIcon` / `hIconSm` |
| `src/flydigi.rs` | 定位 `<xHapticsEngine>\config\games`；**启动只读**解析已有 `xdshost.json`；提供 `write_config` / `remove_config` / `snap_gain_pct` / `format_gain` / `parse_image_path_to_games_dir` / `ConfigError::PermissionDenied` |
| `src/d3d.rs` | 动态加载 `d3d11.dll`（`LoadLibraryW` + `GetProcAddress` + `OnceLock`），在 1×1 独立锚点子窗口上创建 `IDXGISwapChain`，每 500ms 走 COM vtable 调用 `Present(1, 0)` |
| `src/audio.rs` | 动态加载 `winmm.dll` 的 `PlaySoundW`，循环播放 8044 字节 8kHz 8-bit 单声道 `0x80` 静音 WAV；`Drop` 中先停止播放再释放内存缓冲 |
| `src/hid.rs` | 通过 `GetRawInputDeviceList` + `GetRawInputDeviceInfoW`（`RIM_TYPEHID`）实时检测 Sony DualSense（`VID 0x054C`，`PID 0x0CE6` / `0x0DF2`）是否挂载 |
| `src/theme.rs` | 读取 `HKCU\...\Personalize\AppsUseLightTheme` 与调用 `DwmSetWindowAttribute(DWMWA_USE_IMMERSIVE_DARK_MODE)`（含 Win10 1903/1909 属性 `19` 回退），提供浅色/深色完整配色表 |
| `.github/workflows/build.yml` | 推送 `v*` 标签或手动触发时在 `windows-latest` 执行 `cargo test --locked` 与 `cargo build --release --locked`，并将 `target/release/XdsHost.exe` 上传为 Artifact 及 Release 附件 |
| `.gitattributes` | `*.rs linguist-detectable=true` |
| `README.md` / `CHANGELOG.md` | 面向用户的说明与更新日志（已注明 `v3.0.0` 仅兼容新版空间站、强度调整须点击“写入配置”后才热重载生效） |

---

## 3. 飞智空间站 5.x 底层机制（已实测证实）

1. **配置目录定位优先级**（`src/flydigi.rs::find_games_config_dir`）：
   1. 服务注册表 `HKLM\SYSTEM\CurrentControlSet\Services\xHapticsXdsBroker` 的 `ImagePath`（如 `"C:\Program Files\Flydigi\xHapticsEngine\XDualSense\xds-broker.exe" --service`）反推 `<xHapticsEngine>\config\games`；
   2. 枚举 `HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall` 与 `WOW6432Node` 下 `DisplayName` 包含 `xHaptics Engine` 的项，取 `InstallLocation` 拼 `\config\games`；
   3. 回退到 `%ProgramFiles%\Flydigi\xHapticsEngine\config\games`。
2. **配置文件格式（`xdshost.json`）**：
   - `schemaVersion: 4`、`selectedMode: "xds"`、`gameId: "xdshost"`、`recognition.executables: ["<当前exe文件名>"]`；
   - `modeOptions.xds`: `{ "gripGain": <0.1..=2>, "schemaVersion": 1, "triggerGain": <0.1..=2>, "triggerMode": "grip" }`。
3. **匹配与热重载规则**：
   - `xHapticsEngine` **按纯进程名**匹配 `recognition.executables`，不校验完整目录、不校验 exe 大小/签名/`VS_VERSION_INFO`；
   - **支持热加载**：无需重启飞智空间站，点击**“写入配置”**保存 `xdshost.json` 后即热重载生效，启动 `XdsHost.exe` 后会由引擎自动拉起 `xds-broker.exe --service` → `xds-pad-host.exe`（日志位于 `<xHapticsEngine>\XDualSense\logs\`，通常 10–16 ms 就绪）。
4. **权限与启动策略（用户已拍板，勿擅自改回自动写入）**：
   - 启动时**严格只读**（不自动写入或删除 `xdshost.json`），必须由用户手动点击 **“写入配置”** / **“移除配置”**；
   - 保持 `asInvoker` 不强制 UAC；若写入/删除遇到 `PermissionDenied`，在界面提示右键以管理员身份运行一次。

---

## 4. 关键技术不变量与严禁踩坑清单（新电脑 Agent 必读）

1. **严禁在 `app.manifest` 中加回 Win10 `<supportedOS>` GUID**（`{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}`）：
   - 实测加上后 `xinput1_4.dll` 会转走 `XInputUap.dll` / `Windows.Gaming.Input.dll` 通道，导致飞智检测失败；移除后不再加载这两个模块，恢复经典 Win32 XInput 路径。
2. **保持主窗口样式与初始化时序**：
   - 主窗口必须保留 `WS_EX_APPWINDOW | WS_EX_CONTROLPARENT`（`style=0x16C80000`、`ex=0x00050100`）；
   - 必须拦截 `WM_SYSCOMMAND` 的 `SC_MINIMIZE`（否则 DXGI 挂起导致手柄断连）；
   - 主线程入口必须调用 `CoInitializeEx(None, COINIT_APARTMENTTHREADED)`（STA COM）；
   - `ShowWindow` + `UpdateWindow` 之后立即同步调用 `init_host_subsystems`（不要加启动延时定时器）；
   - `d3d11.dll`、`winmm.dll`、`xinput1_4.dll` 必须继续通过 `LoadLibraryW` + `GetProcAddress` 动态加载且不在退出前 `FreeLibrary`；静态 PE 导入表中不应出现这三个 DLL，也不应出现 `VCRUNTIME140.dll` 或 `.NET`。
   - 渲染锚点使用独立注册类 `XdsRenderAnchorClass`（1×1 子窗口），不要改回带 `CS_PARENTDC` 的 `STATIC`。
3. **构建与工程约束**：
   - **不要**引入 `egui`/`iced`/`slint`/`tauri` 等自带渲染管线的 GUI 框架；
   - **不要**使用 UPX 加壳（易触发杀软误报）；
   - `build.rs` 中**不要**对路径调用 `std::fs::canonicalize()`（会带 `\\?\` 前缀导致 MSVC `link.exe` 报错）；
   - 保持零额外 crate 依赖（仅 `windows = "0.61"`）与 `cargo build --release --locked` 可离线/CI 复现；
   - 保留 `README.md` 中作者原文的个人免责声明风格（不要改掉署名和幽默措辞）；
   - 不要再加回状态文字中的 `(0% 占用)`。

---

## 5. 已排除的方案（避免重复踩坑）

| 已测方案 | 结论 |
| --- | --- |
| 仅写 Windows `Uninstall\Steam App <AppID>` / `HKCU\...\Apps` 注册表 | 飞智空间站不识别（已实测） |
| 伪造 Epic Games `Manifests\*.item` + `LauncherInstalled.dat` + `AppDataPath` 注册表 | 飞智空间站未识别（已实测） |
| 修改 Steam `libraryfolders.vdf` 的 `"apps"` 列表 | 不需要，真实安装 *Animal Well* 后该文件甚至尚未写入 `813230` |
| Steam `appmanifest_<AppID>.acf` 伪装 + 假 exe | **可行**（必须为纯 Unix LF `\n`、无 BOM、小写 `lastupdated`、非空 `InstalledDepots`），但已被更简洁的 `xdshost.json` 方案完全取代 |
| 直接调用 `xds-broker` / `xds-pad-host` 私有服务接口 | 主动放弃：属于未公开内部组件，易随官方更新失效 |

---

## 6. 换机开发与验证手册

### 6.1 拉取最新代码
```powershell
git pull --ff-only origin main
```

### 6.2 本地编译与测试（Windows x64 + Rust + VS 2022 Build Tools）
如果普通 PowerShell 提示找不到 `link.exe`，先加载 `vcvars64.bat`：
```cmd
cmd /c '"C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat" && cargo test --locked && cargo build --release --locked'
```
*(若在 Developer PowerShell for VS 中则可直接执行 `cargo test --locked` 与 `cargo build --release --locked`。)*

### 6.3 关键自检项
- `cargo test --locked` 全部通过（当前 9 项），零警告；
- `dumpbin /dependents target\release\XdsHost.exe` 中不含 `d3d11.dll`、`xinput1_4.dll`、`winmm.dll`、`VCRUNTIME140.dll`、`mscoree.dll`；
- 启动 1.5 秒内进程存活，运行时模块包含 `d3d11.dll`、`dxgi.dll`、`xinput1_4.dll`、`winmm.dll`、`audioses.dll`，且**不含** `xinputuap.dll`；
- `[System.Drawing.Icon]::ExtractAssociatedIcon` 可正常提取 `32x32` 非空白图标。

### 6.4 线上发版流程
推送 `v*` 标签即可触发 `.github/workflows/build.yml` 自动测试、构建并挂到 GitHub Release：
```powershell
git tag v3.x.x
git push origin v3.x.x
```

---

## 7. 待办与可选演进方向

当前 **`v3.0.0` 已完整闭环，无阻塞性遗留 Bug**。后续若需要继续迭代，可考虑：
1. **深色任务栏图标对比度**：当前 `assets/icon.ico` 为纯黑线条 + 透明底，在浅色任务栏/资源管理器下清晰；如果在深色任务栏下显得偏暗，可按需制作带浅色底板/描边的版本。
2. **可选暴露 `triggerMode`**：目前 `xdshost.json` 中固定为 `"triggerMode": "grip"`，如后续确认新版引擎有其他有效取值且有需求，再开放切换控件。
3. **PE 文件版本信息（`VS_VERSION_INFO`）**：当前版本仅在 `Cargo.toml` 和 `app.manifest` 中声明；如需在文件右键“属性 → 详细信息”中显示 `3.0.0`，可在 `build.rs` 中用纯 Rust 补充 `RT_VERSION` 资源。
4. **注意 `git` 同步本文件**：本文件默认仅存在于本地工作区；如需随 Git 在两地电脑之间自动同步，可执行 `git add HANDOVER.md && git commit -m "Add project handover doc" && git push origin main`（或仅本地拷贝，不提交进公开仓库）。
