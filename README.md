# MWToolBox

[![CI](https://github.com/sandinsnow/MWToolBox/actions/workflows/ci.yml/badge.svg)](https://github.com/sandinsnow/MWToolBox/actions/workflows/ci.yml)
[![Release](https://github.com/sandinsnow/MWToolBox/actions/workflows/release.yml/badge.svg)](https://github.com/sandinsnow/MWToolBox/releases)

Windows 软件快捷方式管理盒子。Rust + GPUI 单窗口应用，自动检测已安装软件，支持搜索、点击启动和手动管理。

![界面预览](preview.png)

## 功能

- **自动检测**：扫描注册表卸载项（HKLM/HKCU、32/64 位视图）与开始菜单快捷方式。
- **去重与缺失处理**：结合规范化名称（去除括号限定词、版本、架构后缀）与规范化目标路径（展平版本目录、展开环境变量）去重，手动项优先，并过滤 `Package Cache` 安装器残留；`.lnk` 通过 Shell COM 解析真实目标，用于去重与断链检测；目标不存在的项显示红色「缺失」标记，可隐藏。规范化时区分扩展名与版本号——`360清理优化.lnk`、`Adobe Photoshop 2025.lnk` 是不同应用，不会被误判为版本段而塌缩到同一路径。
- **手动管理**：添加名称 + 目标路径（exe / lnk / 文件夹），删除手动项；变更写入 `%APPDATA%\MWToolBox\store.json`。
- **分类分组**：按名称与可执行路径将应用归入办公文档、网络通讯、开发编程、影音创意、游戏娱乐、系统工具、其他应用；每组使用统一的圆角图标块与独立强调色标识，组内手动项优先。
- **只显示运行入口**：过滤名称含卸载/帮助/更新/反馈等关键字的快捷方式，并校验 `.lnk` 指向的 exe，排除 `unins*`、`msiexec` 等非运行项。
- **桌面网格视图**：应用以「原生图标 + 名称」居中排列，按类别分组；图标优先通过 `SHGetFileInfoW` 提取 Resources/图标资源，`.lnk` 由 COM 解析目标路径（展开 `%VAR%`）或 `IShellLinkW::GetIconLocation` + `ExtractIconExW` 补全，统一转为 PNG。本地仍无法取得时，通过 WinHTTP（支持 `HTTP_PROXY`/`HTTPS_PROXY`/`NO_PROXY`）查询 Iconify 品牌图标并将 SVG 光栅化为 PNG，缓存于 `%APPDATA%\MWToolBox\icon_cache`；完全离线或匹配失败时回退到首字/首字母。名称严格保留 1 行，超宽自动省略；鼠标划过卡片即在状态栏与悬浮提示中显示完整名称。路径不显示在前景，仅用于后台匹配、去重、缺失检测与启动。
- **拖放排序**：在同一分类内拖动应用图标到另一图标即可调整顺序；顺序写入 `store.json` 的 `order`，重启后保留。右上角删除/隐藏按钮仅在鼠标划过卡片时显示；隐藏的自动项可通过顶栏「恢复隐藏」按钮还原。
- **三套主题**：深色 / 浅色 / 护眼，工具栏下拉列表切换；主题统一控制背景、文字、图标、边框、按钮与输入框配色，偏好写入 `store.json`。搜索框文字垂直居中。
- **无边框窗口**：去掉系统标题栏与最大化/最小化/关闭按钮，三个控制按钮融入顶栏；顶栏按住可拖动，双击标题区可最大化/还原。主题下拉菜单为窗口级顶层浮层，避免被滚动内容遮挡。
- **启动**：点击应用图标或按 Enter 启动首项，通过 `ShellExecuteW("open")` 交由系统 Shell 处理。
- **单文件 exe**：MSVC 静态 CRT 链接，无附带 DLL（系统 DLL 除外）；Windows GUI 子系统，双击或从资源管理器启动时不显示控制台窗口。

## 构建

前置：Windows + MSVC 工具链 + Windows SDK（`fxc.exe` 用于 GPUI 的 HLSL 着色器编译）。

```bash
cargo check
cargo test
cargo build --release
```

产物：`target/release/MWToolBox.exe`。可用 `scripts/build-release.sh` 一键构建并复制到 `release/`（静态 CRT + PE 子系统校验）。

## 自检

```bash
cargo run -- --self-check [报告文件路径]
```

无头运行，输出检测结果的运行时不变量并以退出码表态（`0` 通过 / `1` 失败）：

- `no-duplicate-name`：不存在两个条目拥有相同的规范化名称
- `no-duplicate-target`：不存在两个条目指向相同的规范化目标路径
- `icon-source-present`：每个条目都有非空图标源
- `unique-entry-id`：条目 id 互不相同
- `native-icon-coverage`：本地图标提取成功率（信息项，不阻断）

该模式是 CI 的运行时闸门：GUI 无法在无人值守环境下驱动，因此把这组不变量固化到可执行入口。

传入报告文件路径时，同样的内容会写入该文件。CI 以文件中的 `SELF-CHECK OK` 标记作为判定依据——产物是 Windows GUI 子系统程序，PowerShell 不为 GUI 进程填充 `$LASTEXITCODE`（它不等待 GUI 进程），只依赖退出码会误判。

## CI

| 工作流 | 触发 | 内容 |
| --- | --- | --- |
| `ci.yml` | push / PR / 手动 | fmt → clippy(`-D warnings`) → 单测 → release 构建 → `--self-check` → PE 子系统校验 → 上传 exe 构件 |
| `release.yml` | 推送 `v*` 标签 / 手动 | 单测 → 静态 CRT 单文件构建 → SHA256 → 发布 GitHub Release |

两个工作流都在 `windows-latest` 上运行。GPUI 0.2.2 的 release 构建需要 `fxc.exe` 编译 HLSL 着色器，缺失时 `build.rs` 直接 panic，因此工作流会动态查找 Windows SDK 下的最新 `fxc.exe` 并通过 `GPUI_FXC_PATH` 传入（SDK 版本随 runner 镜像变化，不能写死路径）。

## 数据

存储位置：`dirs::config_dir()/MWToolBox/store.json`（通常为 `%APPDATA%\MWToolBox\store.json`）。

```json
{
  "version": 1,
  "manual": [
    { "id": "manual-…", "name": "示例", "target": "C:\\App\\app.exe", "created_at": 0 }
  ],
  "hidden_auto": [],
  "order": [],
  "theme": "dark"
}
```

解析失败时原文件备份为 `store.json.bak`，不会静默覆盖。

## 结构

```
src/
  main.rs        GPUI 应用入口、窗口与全局按键绑定
  ui.rs          主视图、网格/拖放/主题/窗口控制、弹窗
  text_input.rs  自绘输入框（支持 IME、选区、剪贴板）
  detect.rs      注册表与开始菜单扫描、快捷方式过滤、去重
  model.rs       数据模型、路径归一化与分类规则
  store.rs       JSON 持久化（原子写入）
  native_icon.rs 原生图标提取（Shell/GDI/COM）与 PNG 编码
  online_icon.rs WinHTTP 在线图标回退、SVG 光栅化与缓存
  selfcheck.rs   无头自检（去重与图标不变量，供 CI 调用）
  window_ctrl.rs 无边框窗口的拖动/最小化/最大化/关闭控制
  launch.rs      ShellExecuteW 启动
resources/       图标与 RC 资源
build.rs         嵌入图标
scripts/
  build-release.sh  静态 CRT 单文件构建 + PE 子系统校验
.github/workflows/
  ci.yml         质量闸门
  release.yml    标签发布流水线
```
