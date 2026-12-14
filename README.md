# Omarchy Waybar 插件

## 目录结构

代码按插件模块组织，各插件统一编译进 `omarchy-waybar` 宿主。

```text
plugins/
├── clock/       # 日历：src/、qml/、tests/、clock.pri；src/third_party/sxtwl 为农历依赖
├── audio/       # 音频：src/、qml/、audio.pri
├── network/     # 网络：src/、qml/、network.pri
├── weather/     # 天气：src/、qml/、tests/、weather.pri
├── codex/       # Codex 套餐额度：src/、tests/、codex.pri（状态栏与点击详情）
└── antigravity/ # agy 套餐额度：src/、tests/、antigravity.pri
src/             # 公共宿主、ShellBridge、守护进程、IPC 与共用额度圆环绘制
qml/
├── Main.qml     # 组合各插件面板的主窗口
└── qs/          # 共享 Commons、Ui 组件
waybar/          # Waybar 配置与样式
systemd/         # 用户服务
omarchy-source/  # 上游参考源码，保留原始布局
```

每个插件的 `.pri` 管理自身 C++ 源码、头文件与依赖，由根目录的
`omarchy-waybar.pro` 引入。插件 QML 通过 `qs.Commons`、`qs.Ui` 使用共享组件。
新增插件时，在 `plugins/<名称>/` 下建立 `src/`、`qml/` 和 `<名称>.pri`，
并在根构建文件、宿主后端注册及 Waybar 配置中接入；含弹窗的插件还需接入
`qml/Main.qml` 及安装脚本。

构建：`qmake6 omarchy-waybar.pro && make -j4`。安装：`./install.sh`。
安装后的资源保留 `qml/` 与 `plugins/<名称>/qml/` 的相对布局。

离线测试可在各自独立的构建目录运行：

```bash
mkdir -p build/tests/clock build/tests/weather
(cd build/tests/clock && qmake6 ../../../plugins/clock/tests/chinese_calendar_test.pro && make -j4 && ./chinese-calendar-test)
(cd build/tests/weather && qmake6 ../../../plugins/weather/tests/weather_test.pro && make -j4 && ./weather-test)
```

## Codex 套餐剩余额度

`plugins/codex/` 通过官方 Codex App Server 的 `account/rateLimits/read` 接口读取
ChatGPT 登录账户的套餐额度。使用 JSON-RPC over stdio，依次发送 `initialize`、
`initialized`、`account/rateLimits/read`，查询完成后关闭子进程。
插件不发起模型对话，也不自行读取或保存登录令牌。

- 时间左侧显示 Nerd Font OpenAI 图标（`nf-cod-openai`，`U+EC81`），居中嵌入 24px 圆环。
- 整圈蓝紫色显示 5 小时剩余额度，从顶部开始顺时针绘制，0–100% 对应空圈至满圈；周额度只在详情中显示。
- 使用 1.9px 细圆环和圆头端点，中央图标为 10.5px。
- 左键打开或关闭详情，各窗口的剩余额度显示为胶囊进度条；上方显示重置倒计时，5 小时为 `HHh MMm`，周额度为 `DDd HHh`。
- 倒计时每秒更新，按显示单位向上取整，过期归零；接口缺少有效重置时间时显示 `--h --m` 或 `--d --h`。套餐、积分、错误和更新时间保留在详情中。
- 每 5 分钟刷新；中键立即刷新，详情面板内也有刷新按钮。
- 缺失 5 小时窗口显示灰色虚线整圈；失败时保留上次结果并降低圆环透明度，点击可查看失败提示和更新时间。
- 优先展示 `codex` 额度桶，其他服务端返回的桶列在点击详情中。

前提：本机安装支持该 RPC 的 Codex CLI，并通过 `codex login` 使用 ChatGPT 账户登录。
API Key 登录或第三方提供商未必能返回 ChatGPT 套餐额度；这些情况会显示不可用。
可通过环境变量 `OMARCHY_CODEX_BIN` 指定 CLI 可执行文件的完整路径；默认从 PATH
或 `~/.local/bin/codex` 查找。systemd 服务使用的登录账户及 `CODEX_HOME` 应与 CLI 一致。

入口：`omarchy-waybar watch codex`；手动刷新：`omarchy-waybar cmd codex-refresh`。
Waybar 配置使用 `image#codex`，OpenAI 字体图标绘制在仪表盘中央。
`omarchy-waybar codex-image` 从守护进程读取已有快照，在用户缓存目录原子更新 SVG，
返回图片路径和详情文本。Waybar 每 2 秒重载图片，不会额外查询远端接口。
额度详情与日历、天气、网络、音频面板复用同一个 Qt Quick layer-shell 窗口和
`KeyboardPanel`，统一使用 170ms 淡入缩放、120ms 淡出动画、`BorderSurface`、18px 连续曲率圆角、主题背景和边框。左键点击立即显示，再次点击同一圆环或
面板关闭按钮关闭。与其他面板一致，打开后保持显示，点击外部或按 Esc 关闭，鼠标移出不关闭。
打开时接收键盘焦点，Tab 可切换面板，R 刷新额度。
点击另一额度圆环会切换详情，打开日历等其他面板会关闭额度详情。
原生 GTK Tooltip 在这两个额度模块上关闭。
所有 Qt Quick 弹窗还共用桌面聚焦窗口的阴影参数：黑色 `#000000c2`（RGBA）、
柔化 28px、向下偏移 12px、无扩展。阴影使用缓存的九宫格纹理，沿连续曲率轮廓绘制，内部挖空以保持
面板原有透明度，避免尺寸变化时重复执行 Canvas 模糊。额度窗口与其他面板使用相同的外部点击关闭区域。
额度模块切换直接更新已有卡片，倒计时每秒只更新文本，不重建进度条和列表；所有面板共用打开、切换和延迟隐藏流程。
阴影资源可用 `python3 scripts/generate_popup_shadow.py` 重新生成（仅生成时需要 Pillow）。
仅部署弹窗与阴影更新可运行 `python3 scripts/deploy_popup_shadows.py`；它会备份更新文件，
只重启弹窗守护进程，并输出回退命令。
额度窗口按服务端 `windowDurationMins` 匹配 300 和 10080，不把其他窗口误标为 5 小时或 7 天。
执行根目录 `./install.sh` 部署更新。

```bash
mkdir -p build/tests/codex
(cd build/tests/codex && qmake6 ../../../plugins/codex/tests/codex_test.pro && make -j4 && ./codex-test)
```

官方接口文档：[Codex App Server](https://learn.chatgpt.com/docs/app-server#6-rate-limits-chatgpt)。
额度按窗口返回使用比例，剩余量为 `100 - usedPercent`；不能据此换算剩余消息数或 token 数。
源码中存在 `/wham/usage` HTTP 路由，但本模块使用文档化的本地 RPC，认证由 Codex CLI 管理。
App Server 在本机 CLI 帮助中仍标记 experimental，升级 CLI 后应检查兼容性。

## Antigravity CLI 套餐额度

`plugins/antigravity/` 调用本机 `agy usage --json`，读取 `command.data.groups[].buckets[]`
中的 `remaining_fraction` 和 `reset_time`。已在本机 `agy 1.5.24` 实测。

- 状态栏从左到右显示 Antigravity Gemini、Codex、时间。
- Antigravity Gemini 圆环中央使用 Google Nerd Font 图标（`nf-fa-google`，`U+F1A0`）。
- 圆环与 Codex 共用 `src/quota_gauge.*`：24px、1.9px 线宽，整圈蓝紫色显示 5 小时剩余额度。
- 左键打开或关闭详情，用胶囊进度条显示 5 小时和周剩余额度；上方分别显示 `HHh MMm` 和 `DDd HHh` 重置倒计时。中键刷新额度。
- 守护进程每 5 分钟只查询一次，图片模块每 2 秒读取已有快照，不重复调用 agy。
- 缺失、禁用或无效额度显示虚线；失败保留上次结果并降低透明度。1970 年的重置占位时间不显示。

前提是 CLI 已登录；可用 `OMARCHY_AGY_BIN` 指定完整路径，默认从 PATH 或
`~/.local/bin/agy` 查找。查询在独立临时目录运行，禁用 CLI 自动更新和浏览器登录弹出，
不读取或保存 OAuth 令牌，也不发送模型提示词。登录失效时请自行在终端运行 agy 登录。

命令：`omarchy-waybar antigravity-image gemini`、`antigravity-image claude`、
`cmd antigravity-refresh`、`watch antigravity-gemini`、`watch antigravity-claude`。
安装依旧使用 `./install.sh`。

额度详情使用 Waybar 图片模块的点击事件，无需悬停扩展。可使用
`python3 scripts/deploy_quota_popup.py` 编译宿主、备份并更新安装文件及额度模块配置，
移除旧的悬停命令，然后重启弹窗与 Waybar 服务。
部署脚本输出备份目录和回退命令；其他模块配置与 CSS 保持原样。

悬浮窗行为和离屏渲染检查：

```bash
mkdir -p build/tests/quota-popup
(cd build/tests/quota-popup && qmake6 ../../../tests/quota_popup_test.pro && make -j4 && QT_QPA_PLATFORM=offscreen QT_QUICK_BACKEND=software ./quota-popup-test)
```

```bash
mkdir -p build/tests/antigravity
(cd build/tests/antigravity && qmake6 ../../../plugins/antigravity/tests/antigravity_test.pro && make -j4 && ./antigravity-test)
```

## 本机 Waybar 天气移植

天气入口位于状态栏中央、时间右侧。左键打开详情，中键刷新，右键显示天气通知。
弹窗支持当前温度、体感、风速、湿度、未来三天预报、城市搜索、自动定位和摄氏/华氏切换。

`plugins/weather/src/weather_backend.*` 使用 Qt Network 异步请求；`plugins/weather/src/weather_model.*` 负责 Open-Meteo / wttr.in
数据解析、天气图标和单位转换；`plugins/weather/qml/Panel.qml` 负责展示和输入绑定。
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

构建及运行离线测试：在独立构建目录执行 `qmake6 <项目>/plugins/weather/tests/weather_test.pro`、`make`，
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
