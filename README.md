# FuckCalibri v3.0 (Rust 原生版)

> **Microsoft OneNote 强制 Calibri 字体拦截工具**  
> 基于 **Rust + Win32 + Direct2D / DirectWrite** 原生重写，无外部运行时依赖，单文件即开即用。

---

## ✨ 特性说明

- **纯事件驱动拦截**：采用 Win32 `RegisterShellHookWindow` 监听 OneNote 窗口创建与激活事件，按需即时拦截，彻底取消后台定时轮询。
- **双状态内存特征扫描器**：同步扫描未修补特征（`0x302` / `0x103`）与已修补特征（`0x300` / `0x101`），精准区分「已生效」「OneNote 未运行」「正在初始化」「特征不匹配」「权限不足」。
- **轻量常驻与偏好设置**：支持开机自动启动、关闭窗口最小化到托盘、托盘右键菜单与一键启动/唤醒 OneNote。
- **原生轻量单文件**：编译输出单一 `FuckCalibri.exe`，无需安装 .NET 运行时，支持 Per-Monitor DPI V2 与彩色 Emoji 渲染。

---

## 🛠 命令行参数

- `/silent` : 静默模式，启动后直接常驻系统托盘，不弹出主窗口。
- `/show`   : 显示模式，启动时强制显示并置顶主窗口。

---

## 📦 编译构建

在 `FuckCalibri-rs` 目录执行：

```bash
cargo build --release
```

运行单元测试：

```bash
cargo test
```
