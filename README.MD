# ele-red 红点准星

Windows 原生准星工具，在主屏幕显示直径 4 个物理像素的红点。窗口置顶、鼠标穿透，显示时不主动获取焦点。支持 Windows 10 1703 及以上的 x64 系统。

`master` 维护 Rust 版。[backup/electron](https://github.com/xiaoye6688/ele-red/tree/backup/electron) 保留 Electron 1.0.8 的源码和历史。

## 使用

先从托盘退出旧版，以免全局快捷键冲突。运行 `ele-red.exe` 即可使用。再次运行同一新版程序可以退出，也可以右击托盘图标选择退出。隐藏时仅保留显示快捷键。

| 快捷键 | 操作 |
| --- | --- |
| Ctrl + Shift + O | 显示或隐藏 |
| Ctrl + Shift + P | 恢复默认位置（主屏中心向右、向下各 0.5 个物理像素） |
| Ctrl + Shift + 方向键 | 移动一个物理像素，按住可连续移动 |
| Ctrl + Shift + Alt + 方向键 | 微调半个物理像素，按住可连续移动 |
| Ctrl + Shift + I | 立即保存当前位置 |

## 自动记忆

停手约 250 毫秒后自动保存。隐藏或正常退出时，尚未写入的调整也会保存。再次启动、切换分辨率或收到显示模式变化通知时，程序会在当前主屏中心加上原来的偏移。按 Ctrl + Shift + P 会将记忆的位置重置为默认值。

右键托盘图标可查看偏移。X 正数向右，Y 正数向下。默认值是 (+0.5, +0.5)，向右微调两次后会记住 (+1.5, +0.5)。若要对齐几何中心，先恢复默认值，再向左、向上各微调一次。

偏移保存在 `%LOCALAPPDATA%\ele-red\offset.json`。兼容 Rust 2.0 已保存的偏移，不再叠加默认补偿。Electron 的 `red-package.json` 记录旧窗口左上角，不自动导入。半像素移动通过相邻像素分配亮度实现，边缘可能稍柔和。

## 游戏里无法微调时

1. 右键托盘图标，查看是否有组合键注册失败。退出占用该键的程序后，准星会每 3 秒重试，直到注册成功。
2. 勾选「Ctrl+Shift+方向键改为半像素」，本次运行就能用 Ctrl + Shift + 方向键微调，无需按 Alt。也可以在托盘的「微调 0.5 像素」菜单直接选方向。
3. 如果只有游戏内无响应，可切回桌面微调，再回到游戏。准星固定在主屏，不自动跟随游戏窗口。独占全屏下可能无法显示，可尝试无边框窗口模式。

## 安装与升级

便携版可直接运行。安装版默认位于 `%LOCALAPPDATA%\Programs\ele-red-rust`，提供开始菜单快捷方式。请与 Electron 版分目录安装。升级或卸载前先退出准星，升级沿用上次的安装路径，若要换目录请先卸载。

## 源码结构

项目使用单个 Cargo 包。主线程接收窗口消息，托盘菜单与快捷键共用同一套动作处理逻辑。

| 模块 | 职责 |
| --- | --- |
| [main.rs](src/main.rs) | 程序启动、单实例、消息分发和自动保存时机 |
| [hotkeys.rs](src/hotkeys.rs) | 注册、释放和重试全局快捷键 |
| [tray.rs](src/tray.rs) | 显示托盘图标、偏移和菜单，返回所选命令 |
| [overlay.rs](src/overlay.rs) | 创建透明窗口并绘制红点，管理 Win32 图形资源 |
| [position.rs](src/position.rs) | 计算坐标、边界与像素透明度，不依赖窗口系统 |
| [settings.rs](src/settings.rs) | 读写配置，在内部半像素单位和文件物理像素单位之间转换 |

## 构建

使用 Windows x64、Rust stable MSVC 工具链、Visual Studio C++ 构建工具和 Windows SDK。生成安装包另需 NSIS 3。

```powershell
# 运行测试与静态检查
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings

# 编译便携版
cargo build --locked --release
New-Item -ItemType Directory -Force dist | Out-Null
Copy-Item target/release/ele-red.exe dist/ele-red.exe

# 可选桌面测试，使用 Windows x64 PowerShell 7，先退出准星和游戏，测试中勿操作键盘
pwsh -NoProfile -File tests/hotkeys.ps1

# 生成当前用户安装包
makensis /INPUTCHARSET UTF8 installer.nsi
```

[发布版本](https://github.com/xiaoye6688/ele-red/releases)
