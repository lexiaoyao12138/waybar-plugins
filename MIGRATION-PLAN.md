# Omarchy 状态栏插件（日历 / 音量 / 网络）Waybar 移植方案

## 1. 移植背景与目标

源项目 [omarchy-source/](file:///home/dong/Projects/waybar-plugins/omarchy-source) 提取自 Omarchy（Hyprland + Quickshell），其状态栏组件（日历 `omarchy.clock`、音频 `omarchy.audio`、网络 `omarchy.network`）基于 **Quickshell + Qt Quick/QML** 实现，无法被 Waybar 直接加载。

本方案将其完整移植至本机 **Niri + Waybar（`omarchy-waybar-niri.service`）** 桌面环境，核心目标：
- **保持 QML 视觉与交互栈**：使用本机已安装的 **Qt 6.12 + LayerShellQt + QML**，直接复用 Omarchy 的纯 QtQuick 控件与 `Model.js` 算法，不引入 Quickshell 或其他额外包。
- **界面语言**：固定默认使用 **简体中文 (`zh-CN`)**，分层加载 `en/shell.json`（兜底）与 `zh-CN/shell.json`（覆盖）。
- **与本机 Waybar 深度统一风格**：对接 `~/.config/omarchy-niri/waybar/config.jsonc`（栏高 `36px`）与 `style-large.css`，保留现有全部其他模块（`custom/omarchy`、`niri/workspaces`、`niri/window`、`group/tray-expander`、`bluetooth`、`custom/hw-*`、`custom/power`），统一使用本机 **Tokyo Night** 配色（`#1a1b26` 背景、`#a9b1d6` 前景、`#7aa2f7` 强调、`#f7768e` 告警、`#565f89` 次要）与 `JetBrainsMono Nerd Font`。
- **按需求精简网络面板**：仅保留核心连接状态、Captive Portal 登录、实时速率/延迟/IP/网关网格与 Wi-Fi 列表及内联密码输入；**移除** DNS 切换、Wi-Fi 频段切换、Wi-Fi QR 码分享与测速浮层。
- **保持 `omarchy-source/` 只读**：所有移植代码均放在独立目录，原参考源码保持不动。

---

## 2. 环境对照与技术选型

| 维度 | Omarchy 原版环境 | 本机目标环境 | 移植策略 |
|---|---|---|---|
| 合成器 | Hyprland | **Niri 26.04（4K 2x 缩放，逻辑 `1920x1080`）** | 使用 `LayerShellQt::Window` 原生 `wlr-layer-shell` 协议，移除 `Quickshell.Hyprland` 与 `hyprctl` |
| 状态栏 | Quickshell Bar | **Waybar v0.16.0 (`omarchy-waybar-niri.service`, `height=36`)** | 替换 `clock`、`network`、`pulseaudio` 为 `custom/clock`、`custom/network`、`custom/audio` |
| QML 宿主 | Quickshell | **Qt 6.12.1 + C++ 宿主 (`omarchy-waybar`)** | 单二进制整合 `daemon` / `watch` / `cmd` 三模式 |
| 窗口弹出 | `Quickshell.Wayland` (`KeyboardPanel`) | **`LayerShellQt` (`LayerOverlay`, `topMargin=36`)** | 透明全屏覆盖层让出顶部 36px Waybar 区域，实现点击外部关闭 + 顶部点击直接切换 + 键盘焦点控制 |
| 音频后端 | `Quickshell.Services.Pipewire` + `Mpris` | **异步 `pactl subscribe` + `pactl -f json` + `pw-link` + `QtDBus` MPRIS** | 事件驱动零轮询，支持任意声道名音量解析、DSP sink 穿透、设备切换、单应用混音 |
| 网络后端 | `Quickshell.Networking` | **异步 `nmcli monitor` + `QtDBus` NetworkManager + `/sys` + `iw` + `ping`** | 使用 `LC_ALL=C.UTF-8` 保留中文 SSID/连接名；面板打开时才触发扫描与测速采样 |
| 剪贴板/辅助 | `wl-copy`、`omarchy-*` | **`QGuiApplication::clipboard()` + `fuzzel` + `pkexec` + `xdg-open`** | 去除对 `wl-copy` 与外部 `omarchy-*` 命令的硬依赖 |

---

## 3. 整体架构设计

### 3.1 单二进制三模式 + Unix Socket IPC

```text
Waybar (top, 36px, omarchy-waybar-niri.service)
 ├── custom/clock   ── exec: omarchy-waybar watch clock   ──┐
 ├── custom/network ── exec: omarchy-waybar watch network ──┼──> 订阅 $XDG_RUNTIME_DIR/omarchy-waybar.sock
 └── custom/audio   ── exec: omarchy-waybar watch audio   ──┘    (换行分隔 JSON 流，断线自动拉起 daemon)
        │
        └─ click / scroll ──> omarchy-waybar cmd <action> [arg]
                                     │
                                     ▼
                     omarchy-waybar daemon (systemd --user 常驻)
                      ├── DaemonServer (QLocalServer 管理订阅广播与控制指令)
                      ├── LayerShellQt 透明浮层窗口 (topMargin=36, LayerOverlay)
                      ├── ShellBridge (配置持久化、主题同步、i18n、剪贴板、时区、面板切换)
                      ├── AudioBackend (pactl + pw-link + MPRIS)
                      ├── NetworkBackend (nmcli + QtDBus NM + /sys + iw + ping)
                      └── QML 视图层 (Main.qml + qs.Commons + qs.Ui + 三大面板)
```

### 3.2 `LayerShellQt` 弹窗与焦点策略（Niri 适配）

1. **不启用全局 `QT_WAYLAND_SHELL_INTEGRATION=layer-shell`**，仅对 `Main.qml` 根 `Window` 调用 `LayerShellQt::Window::get(win)`：
   - `Layer`: `LayerOverlay`
   - `Anchors`: 上下左右全锚定
   - `ExclusiveZone`: `-1`
   - `Margins`: `QMargins(0, 36, 0, 0)`（避让顶部 36px Waybar，确保点击 Waybar 其他图标无需先关闭即可直接切换面板）
   - `WantsToBeOnActiveScreen`: `true`
2. **焦点生命周期**：
   - 打开面板时先设置 `KeyboardInteractivityExclusive` 并 `show()` + `requestActivate()`，确保快捷键（`Esc`、`j/k/h/l`、`Tab`）及密码框立即可用；
   - 75ms 后切换为 `KeyboardInteractivityOnDemand`，既保留键盘输入能力，又允许点击顶部 Waybar 切换面板；
   - 关闭面板时立即设为 `KeyboardInteractivityNone` 释放输入拦截，待 130ms 淡出动画完成后再 `hide()` 窗口。

### 3.3 IPC 协议

Socket 路径：`$XDG_RUNTIME_DIR/omarchy-waybar.sock`，采用单行 JSON 消息（`\n` 结尾）：

- **订阅状态流 (`watch`)**：
  - 请求：`{"op":"watch","module":"clock|audio|network"}\n`
  - 推送：`{"text":"...","tooltip":"...","class":"..."}\n`（首次连接立即推送当前快照，后续仅在状态变化时推送）
- **触发命令 (`cmd`)**：
  - 请求：`{"op":"cmd","action":"...","arg":"..."}\n`
  - 支持动作：
    - `toggle` (`clock` | `audio` | `network`)
    - `close`
    - `clock-cycle-format`
    - `clock-timezone`
    - `audio-mute-all`
    - `audio-volume-step` (`0.05` / `-0.05`)
    - `network-toggle-wifi`

---

## 4. 三大插件详细设计

### 4.1 日历 / 时钟 (`custom/clock`)
- **状态栏**：
  - 1:1 复用 `clock/Model.js` 的预设格式环（默认 `dddd HH:mm` / `yyyy年M月d日 'W'ww`）与 ISO 周号计算，以 `zh-CN` 格式化输出（如 `星期四 14:45`）。
  - 根据格式是否含秒自动对齐整秒（1s）或整分（60s）刷新。
  - **左键**：打开/关闭日历弹窗；**右键**：切换时间格式并持久化至 `~/.config/omarchy-waybar/config.json`；**中键**：通过 `fuzzel` 选择系统时区并调用 `pkexec timedatectl set-timezone`。
- **弹窗面板 (`plugins/clock/qml/Panel.qml`，宽 560px，顶部居中停靠)**：
  - Hero 今日大号日期（浏览其他月份时点击可回到今天）。
  - 年度进度条 + 双击进入 **Memento Mori**（出生年份 & 预期寿命）内联编辑与人生进度条。
  - 6×7 固定高度月历网格，左侧显示 ISO 周数与分隔细线；点击“周”表头切换周一/周日起始；支持滚轮切月及全套键盘快捷键（`←/→`、`[`/`]`、`↑/↓`、`{`/`}`、`t`、`w`、`Tab`、`Esc`）。

### 4.2 音量 / 音频 (`custom/audio`)
- **状态栏**：
  - 由 `pactl subscribe` 事件驱动，**仅输出简洁图标**（耳机 `󰋋` / 音量三档 `` `` `` / 静音 ``，保持与原状态栏一致宽度），设备名与音量心情文案放在 `tooltip`。
  - **左键**：打开/关闭音频弹窗；**右键**：全局静音/取消静音；**滚轮**：±5% 调节有效输出音量（自动穿透 DSP/EasyEffects 虚拟 Sink 到物理输出设备）。
- **弹窗面板 (`plugins/audio/qml/Panel.qml`，宽 380px，最大高 560px，靠右停靠)**：
  - Hero 区域：状态图标、标题、8 档中文音量心情文案（静音/寂静/耳语/低语/轻松聆听/平稳律动/开到最大/派对模式/音乐厅）与总静音开关。
  - 输出控制：百分比、0~100% 滑块（右键静音）及可用输出设备列表（遍历所有声道求均值的音量解析，兼容 `aux0..aux7` 等 Pro Audio 设备；过滤不可用端口；点击切换默认输出并迁移应用流）。
  - 输入控制：百分比、0~100% 滑块（右键静音）及可用输入设备列表（过滤 `.monitor` 与不可用端口，点击切换并迁移录音流）。
  - 单应用混音：读取 `pactl -f json list sink-inputs` 并结合 D-Bus MPRIS 识别播放器名称，每路流支持独立静音与 0~150% 音量滑块。
  - 完整键盘导航：`j/k`、`↑/↓`、`h/l`、`←/→`、`m`、`Enter/Space`、`Tab`、`Esc`。

### 4.3 网络 (`custom/network`)
- **功能裁剪确认**：按需求 **移除** DNS 提供商切换、Wi-Fi 频段切换、Wi-Fi QR 码分享与网络测速浮层。
- **状态栏**：
  - 由 `nmcli monitor` 事件驱动 + `QtDBus` 读取 NetworkManager 连通性，**仅输出简洁图标**（有线 `󰈀` / 受限有线 `󰈂` / Wi-Fi 五档 `󰤯󰤟󰤢󰤥󰤨` / 门户或受限 Wi-Fi `󰤩` / 断网 `󰤮`），详细信息放在 `tooltip`。
  - **左键**：打开/关闭网络弹窗；**右键**：切换 Wi-Fi 开关。
- **弹窗面板 (`plugins/network/qml/Panel.qml`，宽 380px，靠右停靠)**：
  - Hero 区域：连接图标、SSID 或 `以太网 (速率)`、中文连接短语轮播；当存在无线网卡时在右侧显示 Wi-Fi 硬件开关。
  - Captive Portal 提示条：受限或需门户认证时显示高亮“登录网络”按钮，点击通过 `xdg-open` 打开认证探测页并后台轮询恢复状态。
  - 2×4 实时连接详情网格：Ping（5 次均值）、丢包率（24 次滑动窗）、接收速率、发送速率、已下载、已上传、IP 地址（点击复制）、网关（点击复制）。
  - Wi-Fi 列表（存在无线设备时显示）：按“已知网络 / 其他网络”分组排序，支持点击连接/断开、悬停或按 `→` 忘记网络、未知加密网络行内展开密码框（支持 WPA-PSK 与 802.1X Enterprise，密码经 stdin 传给 `nmcli`，不出现在进程参数中）。
  - 完整键盘导航：`j/k`、`↑/↓`、`h/l`、`←/→`、`Enter/Space`、`r` 刷新扫描、`w` 开关 Wi-Fi、`Tab`、`Esc`。

---

## 5. 目录与文件布局

```text
/home/dong/Projects/waybar-plugins/
├── MIGRATION-PLAN.md                # 本方案文档
├── omarchy-waybar.pro               # qmake6 构建配置
├── install.sh                       # 编译、资源安装、Waybar 与 systemd 部署脚本
├── plugins/                         # clock、audio、network、weather：各自的 src、qml、构建清单及测试
├── src/                             # 公共 C++ Qt6 宿主与 IPC
├── qml/                             # 主窗口与共享 Commons、Ui
├── waybar/                          # 适配 omarchy-niri 的 config.jsonc 与 style-large.css 副本
└── systemd/                         # omarchy-waybar.service 用户级服务单元
```

---

## 6. 构建、部署与日常运维

```bash
# 编译
qmake6 omarchy-waybar.pro && make -j4

# 一键安装（安装到 ~/.local/bin 与 ~/.local/share/omarchy-waybar，备份并更新 omarchy-niri Waybar 配置，启用服务）
./install.sh

# 查看守护进程与 Waybar 状态及日志
systemctl --user status omarchy-waybar.service omarchy-waybar-niri.service
journalctl --user -u omarchy-waybar.service -f

# 手动测试命令与状态流
omarchy-waybar watch clock
omarchy-waybar watch audio
omarchy-waybar watch network
omarchy-waybar cmd toggle clock
```
