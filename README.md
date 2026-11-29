# Flydigi_XDS_Dummy
Dummy activator for XDS mode of Flydigi controller xhaptics engine.

用于绕过 **EasyAntiCheat (EAC)** 等内核级反作弊拦截，在《ACE COMBAT 8》等原生支持 DualSense 协议的游戏中强制激活飞智 **xHaptics 3.2 Beta** 虚拟 DualSense（XDS）总线的小工具。

## 实现原理

1. **伪造游戏环境骗过注入探测**：程序在后台以极低开销（0% CPU/GPU）创建一个 1×1 像素的 DirectX 11 渲染窗口并循环播放无声音频流，让飞智 xHaptics 误以为“真游戏已启动”并完成注入握手，从而避开对反作弊游戏主进程的直接探测与拦截。
2. **拉起全局虚拟 DualSense 总线**：握手成功后，xHaptics 会在 Windows 系统底层挂载一个全局可见的虚拟 DualSense 手柄设备。
3. **无冲突原生直通与退出清理**：随后启动反作弊游戏即可直接通过系统标准 HID 接口与该虚拟手柄通信，享受完整的自适应扳机和触觉反馈；游戏结束后关闭此程序，虚拟手柄也会随之自动卸载。

## 下载与使用步骤

1. **下载成品**：前往右侧 **[Releases](../../releases)** 页面，下载最新版本的 `XdsHost.exe`。
2. **绑定启动检测**：打开飞智 **xHaptics 3.2 Beta**，将《ACE COMBAT 8》（或其他 EAC 游戏）的启动检测路径指定为 `XdsHost.exe`。
3. **先开宿主再开游戏**：
   * 双击运行 `XdsHost.exe`，确认 xHaptics 已成功识别并拉起虚拟 DualSense 手柄。
   * **直接启动游戏覆盖此窗口即可（切勿最小化此窗口，否则 DXGI 挂起会导致手柄断连）**。
   * 游戏结束后，切回窗口点击**“退出并卸载虚拟手柄”**。

## 免责声明

本工具仅在本地创建标准的 DirectX 11 窗口与无声音频会话，**不读取、不修改、不注入任何游戏进程内存**，与游戏反作弊系统完全隔离。
本工具完全基于 Gemini 4 Hydrogen 构建，本人一行代码也没写，如果给你 OS 干炸了请详询 Google。
