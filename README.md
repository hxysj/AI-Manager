<div align="center">
  <img src="src/assets/ai-manager-logo.png" width="104" height="104" alt="Monkey Thief 图标" />
  <h1>Monkey Thief</h1>
  <p>在 Windows 上统一管理 Codex、Claude Code、Claude Desktop 与 Antigravity 的服务商、官方账号、模型与开发配置。</p>
  <p>
    <a href="https://github.com/hxysj/AI-Manager/releases/latest">
      <img src="https://img.shields.io/github/v/release/hxysj/AI-Manager?display_name=tag&amp;sort=semver" alt="GitHub 发布版本" />
    </a>
    <img src="https://img.shields.io/badge/platform-Windows%20x64-0078D4" alt="支持平台：Windows x64" />
  </p>
  <p>
    <a href="https://github.com/hxysj/AI-Manager/releases/latest">下载 Windows 安装包</a>
    · <a href="#快速开始">快速开始</a>
    · <a href="#antigravity-cli-与-google-官方账号">Antigravity 认证</a>
    · <a href="#从源码运行">从源码运行</a>
  </p>
</div>

Monkey Thief 集中管理分散在各个客户端的服务商、API Key、官方账号、技能、规则、会话和用量。桌面应用还提供共享多协议网关（支持 Responses / Chat / Anthropic 双向转换与 `agy acp` 桥接）、应用助手、Vault 加密速记便签、临时画板、截图贴图、离线 OCR 与翻译、插件工具中心、多主题与 Rive 桌面宠物，以及加密备份。

## 安装

在 Windows 10 或 Windows 11（x64）上使用。运行需要 WebView2 Runtime。启用应用助手时需要 Node.js 22.13 或更高版本。

1. 打开发布页，下载 `Monkey-Thief-windows-setup.exe` 并运行安装程序。[GitHub Releases](https://github.com/hxysj/AI-Manager/releases/latest)
2. 安装需要管理的客户端。首次启动 Monkey Thief 后，在「设置 → 目录」确认数据目录、客户端配置目录以及 Antigravity CLI（`agy`）。默认数据目录为 `D:\ai-manager-data`，修改后重启生效。

已安装的用户可在「设置」中点击「检查更新」。

## 快速开始

### 给客户端配置服务商

应用固定使用**共享服务商模式**，所有 Agent 共用同一套服务商与官方账号配置中心：

1. 打开侧栏「服务商」，添加 API 服务商并填写请求地址、上游协议（Responses / Chat / Anthropic）、模型和 API Key，或在「官方账号」页签完成授权。
   - **Codex 官方账号**：支持 OAuth 登录以及导入 `auth.json`。
   - **Google 官方账号**：统一通过官方 Antigravity CLI（`agy`）登录与续期，不再自实现 OAuth 协议。
2. 为 Codex、Claude Code 或 Claude Desktop 选择要使用的服务商和默认模型。模型目录有能力信息时，可查看支持的思考强度；子 Agent 可单独配置默认模型和思考强度。
3. 在客户端发起一次请求，并在「用量统计」查看记录。需要解除某个客户端的接管时，选择「停止使用，恢复原有配置」。

同一 API 服务商可保存多个带备注的 API Key，并选择当前生效项。使用本机网关转发时，请保持 Monkey Thief 运行。

### Antigravity CLI 与 Google 官方账号

- **CLI 检测与一键安装 / 升级**：在「设置 → 目录 → Antigravity CLI」中可自动检测 `agy`（优先级：手动配置路径 → `PATH` → `%LOCALAPPDATA%\agy\bin\agy.exe`）、校验版本与能力，并点击「一键安装 / 一键升级」（拉取官方清单、HTTPS 白名单、SHA-512 摘要校验、`--version` 预检、进程锁与原子替换）。添加 Google 账号弹窗也提供内联一键安装入口。
- **隔离统一登录**：每次登录和续期均使用独立的临时 `HOME` + 文件 Token 存储（`AGY_CLI_FORCE_FILE_TOKEN_STORAGE=1`、`AGY_UNIFIED_LOGIN=1`），不污染系统默认登录态；授权失效时支持重新授权并自动恢复原操作。
- **账号引用边界**：
  - **Antigravity / Antigravity IDE**：仅可选择通过 `agy` 统一登录的 Google 账号应用并打开。
  - **Codex / Claude Code**：选择该 Google 账号时，本地网关通过 `agy acp` JSON-RPC 与本地 MCP 工具桥完成 Responses / Anthropic Messages 双向转换。
- **旧账号数据**：初始化时会自动一次性清理旧版自实现 Google OAuth 登录凭据（无外键引用的旧行直接删除，有历史引用的清空凭据与身份信息并软删除）。

### 使用助手与速记

- 在「设置 → 功能扩展 → 应用助手」选择服务商、官方账号或已安装的助手模型。通过侧栏顶部的助手图标打开会话，或按 `Ctrl+Alt+Space` 唤出桌面输入框。助手支持流式回复、会话历史、上下文压缩、公共记忆和独立的技能与工具管理。
- 在「工具 → 速记便签」直接记录，或在应用助手、桌面输入框中打开「速记」。便签支持 Vault 字段级 AES-256-GCM 加密、AI 整理、拆分事项、按项目归类、待办与提醒。
- 按 `Alt+Shift+N`（Windows）可打开临时画板，支持悬浮球交互与实时统计。
- 已提出但尚未实施的项目需求也可进入「工作留痕」，同时保留待办。公历与农历日历可查看便签、截止日期和提醒，并支持配置排班规则。[速记便签功能设计](docs/速记便签功能结构设计.md)

## 功能一览

| 模块                        | 能力                                                                                                                                                                                                   |
| --------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| 服务商与官方账号            | 固定共享服务商模式，支持 API 服务商（Responses / Chat / Anthropic 双向转换）、多 API Key 管理、Codex 官方账号与 `agy` CLI 统一登录的 Google 官方账号；官方账号支持「完整信息」标签页按需查看解密凭据。 |
| Antigravity CLI 与 ACP 桥接 | 自动检测 `agy`、一键安装/升级（SHA-512 校验与原子替换）、隔离登录与续期、`agy acp` JSON-RPC + 本地 MCP 工具桥接入 Codex / Claude Code、Antigravity 客户端切换与失效自动恢复。                          |
| 用量统计                    | 按应用、服务商和模型查看 Token、缓存、费用与请求记录。网关请求支持按 API Key 查看成功、失败和用量。                                                                                                    |
| 技能、会话与规则            | 管理 Skills 仓库、双栏详情预览、批量刷新和安装状态，检索 Codex 与 Claude Code 的本机会话，并按客户端启用全局规则。                                                                                     |
| 应用助手                    | 支持独立窗口、桌面快捷输入和桌宠回复。助手可以使用配置的远程模型，也可使用已下载的 Qwen3.5-0.8B。                                                                                                      |
| 速记便签、临时画板与日历    | Vault 字段级加密存储、读写分离详情视图、手动记录、AI 整理、待办、工作留痕、临时画板（`Alt+Shift+N`）、Markdown / JSON 导出，以及单次、重复和提前提醒。                                                 |
| 截图贴图                    | 区域截图、长截图、标注、置顶贴图、截图历史和 OCR。快捷键可在「设置 → 功能扩展 → 截图贴图」修改。                                                                                                       |
| 本地大模型                  | 下载、校验和管理本地模型。可用 MiniCPM-OCR 识别图片，用 LMT-60 或 Qwen3.5 进行离线翻译。                                                                                                               |
| 插件与工具中心              | 支持插件详情、权限与安全管控（含「备份与恢复」显式授权）、置顶小窗独立视图、生命周期卸载钩子、版本忽略与更新检测；内置多协议反代、JSON 解析与差异对比、Git 管理、端口监测、网络质量监测等工具。        |
| 桌面宠物与主题              | Rive 姿态动画架构、骨骼树状结构与二阶弹簧物理引擎（环境被动触发，无养护子系统）；多主题色板、可插拔主题插槽与角落陪伴小签。                                                                            |
| 图片工作台与设备快传        | 使用 Codex 官方账号生成与编辑图片（支持参考图、批量任务与提示词库）；局域网内发现连接客户端或通过链接/二维码邀请访客传输文字、图片和文件。                                                             |

## 数据与备份

在「设置 → 数据管理」可导出和恢复加密的 `.aimbackup` 文件，配置定时本地备份，或使用坚果云、Koofr 的 WebDAV 上传和恢复。恢复前可预览差异，并为冲突记录选择保留本机或采用备份版本。插件可在「工具 → 插件详情 → 权限与安全」授权「备份与恢复」权限，通过基座协议导出和恢复自己的业务数据，详见[插件备份协议](docs/插件备份协议.md)。

| 数据        | 备份范围                                                                                                                                                                |
| ----------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 业务数据    | 服务商配置、模型与 Key、技能、规则、模型费用表、Codex 宠物，以及速记便签、待办、修订、提醒计划和排班规则。                                                              |
| 本机记录    | 用量明细、客户端会话、请求日志和提醒投递记录保留在本机。                                                                                                                |
| WebDAV 上传 | 技能资源会过滤依赖、缓存和已知运行产物。云端备份会压缩并加密，上传完成后再替换远端备份。备份内容未变且远端文件验证通过时，跳过重复上传。WebDAV 连接设置随本地备份保存。 |

使用远程模型执行任务时，任务所需的文本或图片会发送给选定的服务。OCR 和翻译可在安装对应本地模型后离线运行。

## 界面截图

![Monkey Thief 主界面与 Agent 列表](assets/images/monkey-thief-overview.png)

<details>
<summary>Antigravity CLI 与 Google 官方账号</summary>

![Antigravity CLI 检测与一键安装卡片](assets/images/agy-cli-settings.png)

![Google 官方账号授权弹窗](assets/images/google-account-modal.png)

</details>

<details>
<summary>工具中心插件详情与权限授权</summary>

![插件详情权限与备份授权](assets/images/plugin-detail-permissions.png)

</details>

<details>
<summary>速记便签、临时画板与日历</summary>

![日历月视图和当日事项](assets/images/quick-notes-calendar.png)

![日历列表视图](assets/images/quick-notes-worklog.png)

![临时画板](assets/images/quick-note-scratchpad.png)

</details>

<details>
<summary>服务商与用量统计</summary>

![共享服务商列表](assets/images/provider-api-keys.png)

![模型用量、费用与请求明细](assets/images/usage-dashboard.png)

</details>

<details>
<summary>技能、会话与规则管理</summary>

![技能列表及各客户端的安装状态](assets/images/skills-management.png)

![Codex 与 Claude Code 会话管理](assets/images/sessions-management.png)

![客户端规则与启用状态](assets/images/prompt-rules.png)

</details>

<details>
<summary>多主题系统与官方账号</summary>

![多主题界面与统一登录官方账号](assets/images/theme-and-pet.png)

</details>

<details>
<summary>本地备份与 WebDAV</summary>

![本地备份记录与 WebDAV 云备份设置](assets/images/data-backup.png)

</details>

## 从源码运行

开发环境需要 Node.js 22.13 或更高版本、Rust stable 工具链、带 Windows SDK 的 Microsoft C++ Build Tools，以及 WebView2 Runtime。

```powershell
git clone https://github.com/hxysj/AI-Manager.git
cd AI-Manager
npm ci
npm run dev
```

开发服务优先使用 `http://127.0.0.1:13134`，端口被占用时顺延。`npm run dev:renderer` 可单独预览 Vue 界面，文件、数据库和客户端配置操作需要通过 `npm run dev` 启动 Tauri。

### 打包 Windows 安装程序

项目启用了自动更新签名。打包时需提供与更新公钥对应的 `TAURI_SIGNING_PRIVATE_KEY`，私钥有密码时同时提供 `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`。

```powershell
npm run dist:win
```

Windows NSIS 安装包输出到 `src-tauri/target/release/bundle/nsis/`。

### 代码结构

桌面端使用 Tauri 2、Rust、Vue 3、Vite 和 Element Plus。Vue 通过 Tauri IPC 调用本机业务接口，Rust 使用 SQLite 保存业务数据，并负责客户端配置、网关、Antigravity CLI 编排和 WebDAV。应用助手使用 Mastra 和 libSQL。

| 路径                  | 用途                                                                     |
| --------------------- | ------------------------------------------------------------------------ |
| `src/features/`       | 服务商、工具与插件中心、应用助手、速记便签、设置等界面模块。             |
| `src-tauri/src/api/`  | 本机业务接口和 Tauri 请求处理（含 `agy/` CLI 认证、安装器与 ACP 桥接）。 |
| `src-tauri/src/core/` | 配置、路径、SQLite 和应用状态。                                          |
| `src-tauri/node/`     | 应用助手及翻译辅助服务。                                                 |
| `scripts/`            | 启动、构建、版本同步与回归脚本。                                         |

### 版本与发布说明

在 `package.json` 中维护应用版本，运行 `npm run sync:version` 同步 npm 锁文件、Cargo 版本和发布说明标题。运行 `npm run sync:version -- --check` 可检查版本一致性，发布说明正文按当次变更更新。[发布说明](build/release-notes.md)

遇到使用问题时，提交 Issue 并注明应用版本、Windows 版本和复现步骤。分享日志前请移除 API Key、登录凭据、授权码和应用密码。[GitHub Issues](https://github.com/hxysj/AI-Manager/issues)
