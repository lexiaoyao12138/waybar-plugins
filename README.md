# Omarchy 日历 / 音量 / 网络：Waybar 移植参考源码

## 本机 Waybar 天气移植

天气入口位于状态栏中央、时间右侧。左键打开详情，中键刷新，右键显示天气通知。
弹窗支持当前温度、体感、风速、湿度、未来三天预报、城市搜索、自动定位和摄氏/华氏切换。

`src/weather_backend.*` 使用 Qt Network 异步请求；`src/weather_model.*` 负责 Open-Meteo / wttr.in
数据解析、天气图标和单位转换；`qml/panels/weather/Panel.qml` 负责展示和输入绑定。
界面参考 SER8 VM116 的 `/usr/share/omarchy/shell/plugins/panels/weather/`（2026-12-08 读取）。
网络、解析和刷新逻辑均为 C++，没有新增 JavaScript 模型或天气脚本。

默认每 15 分钟刷新，失败后间隔 2.5 秒重试，最多三次，并保留上次成功结果。
Open-Meteo 不可用时回退到 wttr.in；未配置城市时通过 geo.omarchy.org 自动定位。

城市保存在 `${XDG_STATE_HOME:-~/.local/state}/omarchy/settings/weather.json`，兼容 Omarchy 的
`{"name":"城市","latitude":纬度,"longitude":经度}` 格式；空对象表示自动定位。
单位和刷新间隔保存在 `${XDG_CONFIG_HOME:-~/.config}/omarchy-waybar/weather.json`，例如
`{"unit":"metric","refreshMinutes":15}`。单位可在弹窗中切换，刷新间隔修改后重启服务生效。

Waybar 入口：`omarchy-waybar watch weather`；命令：`cmd toggle weather`、`cmd weather-refresh`、
`cmd weather-status`。项目 `waybar/config.jsonc` 和 `waybar/style.css` 对应本机正在使用的
`~/.config/waybar/` 配置。

构建及运行离线测试：在独立构建目录执行 `qmake6 <项目>/tests/weather_test.pro`、`make`，
然后运行生成的 `weather-test`。测试使用 C++ 模拟网络响应，不请求外部接口。

来源：SER8 VM116（Omarchy），/usr/share/omarchy。按原文件逐字节复制，无运行时安装、无 Waybar 配置更改。

## 入口
- 日历：omarchy-source/shell/plugins/panels/clock/BarWidget.qml、Panel.qml、Model.js、WallClock.qml。
- 音量：omarchy-source/shell/plugins/panels/audio/Panel.qml、Model.js。
- 网络：omarchy-source/shell/plugins/panels/network/Panel.qml、Model.js。
- 各目录 manifest.json 说明插件 ID 与入口。

## 补充参考
- shell/Commons、shell/Ui：共享布局、面板、主题、翻译、音频节点与 IPC 组件。
- shell/services：Shell 插件宿主的公共服务代码；shell/shell.qml 为原宿主参考入口，不是可独立运行的精简入口。
- shell/plugins/bar/Bar.qml、BarModel.js、README.md、manifest.json：状态栏宿主及弹窗协调。
- shell/plugins/bar/widgets/Microphone.*：麦克风状态栏控件。
- shell/plugins/services/media：音量面板引用的可选媒体播放服务。
- shell/plugins/panels/wifiqr：Wi-Fi 二维码相关参考组件。
- bin/：三个目标组件直接提及的现有 omarchy-* 脚本，原样保存；未执行。
- default/i18n/：英语、简体中文、繁体中文 Shell 文案及语言注册表。

以上相对路径除开头三项外均位于 omarchy-source/ 下。

## 移植注意
这些是 Quickshell + Qt Quick/QML 原始代码，不是已可加载的 Waybar 插件。Waybar 的 custom 模块通常接收文本/JSON，不能直接加载 QML；需要另做弹窗程序和 Waybar 点击/状态接口。
日历 Model.js 可复用日期算法；音量依赖 Quickshell.Services.Pipewire / Mpris，需转换为目标程序的 PipeWire/WirePlumber 或兼容 PulseAudio 接口；网络依赖 Quickshell.Networking、NetworkManager/nmcli，并使用 Omarchy 的状态、频段、DNS 等脚本。
共享 Style.qml 及部分宿主组件依赖 Hyprland；移植到 VM112 Niri 时需适配，不能原封不动启动整套 Shell。
辅助脚本仍可能依赖其他 omarchy-* 命令、系统工具、字体、主题和配置路径；本导出包是移植参考而非独立可运行发行包。不要直接执行 DNS、连接切换或音频默认设备修改脚本来测试。
未复制 VM116 用户的 Wi-Fi 密钥、NetworkManager 连接配置或私人 shell.json。未安装/恢复 VM112 的 Quickshell、Noctalia；未启动服务。

SOURCE-MANIFEST.json 记录源路径、每个源文件的 SHA-256、大小与权限，用于核对复制完整性。上游版权声明保留在原文件；未在源目录发现根 LICENSE 文件，分发前请另核实上游许可。
