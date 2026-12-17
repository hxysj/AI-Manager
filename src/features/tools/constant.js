import {
  Activity,
  Blocks,
  Cable,
  Compass,
  GitBranchIcon,
  Images,
  Keyboard,
  MessagesSquare,
  Plug,
  ServerCog,
  Share2,
  StickyNote
} from "lucide-vue-next"
import simoAvatarUrl from "../../../extensions/simo/simo-avatar.png?url"

const pluginThemes = ["blue", "orange", "green", "sky", "purple", "violet", "rose"]

const fallbackPluginLogos = {
  "coordinate-overlay":
    "data:image/svg+xml;utf8," +
    encodeURIComponent(
      '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 48" fill="none"><defs><linearGradient id="co-bg" x1="6" y1="6" x2="42" y2="42" gradientUnits="userSpaceOnUse"><stop offset="0%" stop-color="#38bdf8"/><stop offset="100%" stop-color="#2563eb"/></linearGradient></defs><rect x="4" y="4" width="40" height="40" rx="11" fill="url(#co-bg)"/><path d="M13 18V14.5C13 13.67 13.67 13 14.5 13H18M30 13H33.5C34.33 13 35 13.67 35 14.5V18M35 30V33.5C35 34.33 34.33 35 33.5 35H30M18 35H14.5C13.67 35 13 34.33 13 33.5V30" stroke="#ffffff" stroke-width="2.4" stroke-linecap="round"/><rect x="17" y="17" width="11" height="9" rx="2" fill="#ffffff" fill-opacity="0.28" stroke="#ffffff" stroke-width="2"/><rect x="22" y="23" width="9" height="8" rx="2" fill="#fde047" fill-opacity="0.92"/></svg>'
    ),
  "image-link-extractor":
    "data:image/svg+xml;utf8," +
    encodeURIComponent(
      '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 48" fill="none"><defs><linearGradient id="ile-bg" x1="6" y1="6" x2="42" y2="42" gradientUnits="userSpaceOnUse"><stop offset="0%" stop-color="#fb923c"/><stop offset="100%" stop-color="#ea580c"/></linearGradient></defs><rect x="4" y="4" width="40" height="40" rx="11" fill="url(#ile-bg)"/><rect x="11" y="13" width="22" height="18" rx="3.5" fill="#ffffff" fill-opacity="0.2" stroke="#ffffff" stroke-width="2.2"/><circle cx="17.5" cy="19.5" r="2.2" fill="#fef08a"/><path d="M12.5 29L18.5 23.5L23 27.5L26.5 24.5L31.5 29.5" stroke="#ffffff" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round"/><circle cx="33" cy="31" r="6.5" fill="#ffffff"/><path d="M30.5 31H35.5M33.3 28.8L35.5 31L33.3 33.2" stroke="#ea580c" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></svg>'
    ),
  "string-diff":
    "data:image/svg+xml;utf8," +
    encodeURIComponent(
      '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 48" fill="none"><defs><linearGradient id="sd-bg" x1="6" y1="6" x2="42" y2="42" gradientUnits="userSpaceOnUse"><stop offset="0%" stop-color="#34d399"/><stop offset="100%" stop-color="#059669"/></linearGradient></defs><rect x="4" y="4" width="40" height="40" rx="11" fill="url(#sd-bg)"/><rect x="11" y="12" width="11.5" height="24" rx="2.5" fill="#ffffff" fill-opacity="0.22" stroke="#ffffff" stroke-width="2"/><rect x="25.5" y="12" width="11.5" height="24" rx="2.5" fill="#ffffff" fill-opacity="0.22" stroke="#ffffff" stroke-width="2"/><path d="M14.5 19H19M14.5 24H19M14.5 29H17.5" stroke="#ffffff" stroke-width="2" stroke-linecap="round"/><path d="M29 19H33.5M31.25 16.75V21.25" stroke="#fef08a" stroke-width="2" stroke-linecap="round"/><path d="M29 27H33.5" stroke="#fecaca" stroke-width="2.2" stroke-linecap="round"/></svg>'
    ),
  "json-agent":
    "data:image/svg+xml;utf8," +
    encodeURIComponent(
      '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 48" fill="none"><defs><linearGradient id="ja-bg" x1="6" y1="6" x2="42" y2="42" gradientUnits="userSpaceOnUse"><stop offset="0%" stop-color="#818cf8"/><stop offset="100%" stop-color="#4f46e5"/></linearGradient></defs><rect x="4" y="4" width="40" height="40" rx="11" fill="url(#ja-bg)"/><path d="M19 14C16.8 14 15.8 15.1 15.8 17.1V20.3C15.8 22 14.9 23.2 13 24C14.9 24.8 15.8 26 15.8 27.7V30.9C15.8 32.9 16.8 34 19 34" stroke="#ffffff" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round"/><path d="M29 14C31.2 14 32.2 15.1 32.2 17.1V20.3C32.2 22 33.1 23.2 35 24C33.1 24.8 32.2 26 32.2 27.7V30.9C32.2 32.9 31.2 34 29 34" stroke="#ffffff" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round"/><path d="M24 18.2L25.4 21.8L29 23.2L25.4 24.6L24 28.2L22.6 24.6L19 23.2L22.6 21.8L24 18.2Z" fill="#fde047"/></svg>'
    ),
  "codex-pets":
    "data:image/svg+xml;utf8," +
    encodeURIComponent(
      '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 48" fill="none"><defs><linearGradient id="cp-bg" x1="6" y1="6" x2="42" y2="42" gradientUnits="userSpaceOnUse"><stop offset="0%" stop-color="#38bdf8"/><stop offset="100%" stop-color="#0284c7"/></linearGradient></defs><rect x="4" y="4" width="40" height="40" rx="11" fill="url(#cp-bg)"/><circle cx="15.5" cy="21" r="3" fill="#ffffff"/><circle cx="21" cy="15.5" r="3" fill="#ffffff"/><circle cx="27" cy="15.5" r="3" fill="#ffffff"/><circle cx="32.5" cy="21" r="3" fill="#ffffff"/><path d="M24 22.5C19.6 22.5 16.5 25.8 16.5 29.4C16.5 32.1 18.6 33.8 21.3 33.8C22.4 33.8 23.2 33.4 24 33.4C24.8 33.4 25.6 33.8 26.7 33.8C29.4 33.8 31.5 32.1 31.5 29.4C31.5 25.8 28.4 22.5 24 22.5Z" fill="#fde047"/></svg>'
    ),
  "port-monitor":
    "data:image/svg+xml;utf8," +
    encodeURIComponent(
      '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 48" fill="none"><defs><linearGradient id="pm-bg" x1="6" y1="6" x2="42" y2="42" gradientUnits="userSpaceOnUse"><stop offset="0%" stop-color="#60a5fa"/><stop offset="100%" stop-color="#1d4ed8"/></linearGradient></defs><rect x="4" y="4" width="40" height="40" rx="11" fill="url(#pm-bg)"/><rect x="11" y="13" width="26" height="17" rx="3" fill="#ffffff" fill-opacity="0.18" stroke="#ffffff" stroke-width="2.2"/><path d="M18 35H30M24 30V35" stroke="#ffffff" stroke-width="2.2" stroke-linecap="round"/><path d="M15 22H18.5L21 17.5L24.5 25.5L27.5 20.5L29.5 22H33" stroke="#fde047" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"/></svg>'
    )
}

const fallbackPluginThemes = {
  "coordinate-overlay": "blue",
  "image-link-extractor": "orange",
  "string-diff": "green",
  "json-agent": "purple",
  "codex-pets": "sky",
  "port-monitor": "blue"
}

const generatedGradients = [
  ["#38bdf8", "#2563eb"],
  ["#fb923c", "#ea580c"],
  ["#34d399", "#059669"],
  ["#818cf8", "#4f46e5"],
  ["#a78bfa", "#7c3aed"],
  ["#fb7185", "#e11d48"]
]

function hashPluginId(id) {
  let hash = 0
  for (const ch of String(id || "")) {
    hash = (hash * 31 + ch.charCodeAt(0)) >>> 0
  }
  return hash
}

// 优先使用插件包自带图标，未携带图标时按插件 ID 生成唯一标识，避免多插件图标雷同。
export function getPluginLogoUrl(plugin) {
  if (!plugin) return ""
  const explicit = String(plugin.iconUrl || plugin.iconDataUrl || "").trim()
  if (explicit) return explicit
  if (fallbackPluginLogos[plugin.id]) return fallbackPluginLogos[plugin.id]

  const hash = hashPluginId(plugin.id)
  const [from, to] = generatedGradients[hash % generatedGradients.length]
  const label = String(plugin.name || plugin.id || "P").trim()
  const glyph = Array.from(label)[0]?.toUpperCase() || "P"
  const safeGlyph = glyph.replace(/[<>&"']/g, "")
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 48" fill="none"><defs><linearGradient id="g" x1="6" y1="6" x2="42" y2="42" gradientUnits="userSpaceOnUse"><stop offset="0%" stop-color="${from}"/><stop offset="100%" stop-color="${to}"/></linearGradient></defs><rect x="4" y="4" width="40" height="40" rx="11" fill="url(#g)"/><text x="24" y="30" text-anchor="middle" fill="#ffffff" font-family="Segoe UI, Microsoft YaHei UI, sans-serif" font-size="20">${safeGlyph}</text></svg>`
  return `data:image/svg+xml;utf8,${encodeURIComponent(svg)}`
}

function resolvePluginTheme(plugin) {
  if (plugin?.theme && pluginThemes.includes(plugin.theme)) return plugin.theme
  if (fallbackPluginThemes[plugin?.id]) return fallbackPluginThemes[plugin.id]
  return pluginThemes[hashPluginId(plugin?.id) % pluginThemes.length]
}

// 工具中心、悬浮窗和设置共用入口，保持名称、图标及可用条件一致。
export function getToolItems({
  cliTargets = [],
  repos = [],
  plugins = []
} = {}) {
  const items = [
    {
      id: "zhishu",
      label: "智枢",
      summary: "通过浏览器扩展向多个 AI 网页并行提问、对比回答和追问。",
      meta: "多 AI / 网页问答",
      icon: MessagesSquare,
      theme: "blue"
    },
    {
      id: "quick-notes",
      label: "速记便签",
      summary: "记录便签与工作进展，AI 整理分类、提取待办，按时提醒。",
      meta: "便签 / 待办 / 工作留痕",
      icon: StickyNote,
      theme: "orange"
    },
    {
      id: "image-workbench",
      label: "图片工作台",
      summary: "使用官方账号通过 Web 或 Codex 生成、编辑图片，管理与导出任务。",
      meta: "文生图 / 图片编辑",
      icon: Images,
      theme: "sky"
    },
    {
      id: "network-quality",
      label: "网络质量监测",
      summary: "检测公网出口、地理位置、系统连通性、服务可用性与目标连接质量。",
      meta: "延迟 / 丢包 / 路径",
      icon: Activity,
      theme: "green"
    },
    {
      id: "traffic-monitor",
      label: "流量观测",
      summary: "查看本机连接和网卡流量，编辑代理服务器与应用分流规则。",
      meta: "连接 / 流量 / 分流规则",
      icon: Cable,
      theme: "blue"
    },
    {
      id: "multi-protocol-gateway",
      label: "多协议反代",
      summary:
        "统一转发 Provider、Codex 与 Gemini 官方账号，管理调用 Token 和真实模型记录。",
      meta: "OpenAI / Claude / Gemini",
      icon: ServerCog,
      theme: "violet"
    },
    {
      id: "browser-guide",
      label: "SIMO",
      summary: "在 Chrome 侧栏点选网页元素，调用已配置的模型问答和操作页面。",
      meta: "Chrome 扩展",
      icon: Compass,
      iconUrl: simoAvatarUrl,
      theme: "green"
    },
    {
      // 网页端 MCP 与模型反代分别管理，避免混用两种连接地址和凭据。
      id: "web-mcp",
      label: "网页端 MCP",
      summary:
        "连接 ChatGPT 和 Gemini 网页端，授权调用 AI Manager 的只读工具。",
      meta: "ChatGPT / Gemini",
      icon: Plug,
      theme: "sky"
    },
    {
      id: "git",
      label: "Git 管理",
      summary: "管理项目的本地分支归档、提交检查和 stash 归档。",
      meta: `${repos.length} 个项目`,
      icon: GitBranchIcon,
      theme: "rose"
    },
    {
      id: "lan-share",
      label: "设备快传",
      summary: "客户端直接连接，聊天中发送文件与图片；网页仅作为访客入口。",
      meta: "手动扫描",
      icon: Share2,
      theme: "violet"
    },
    {
      id: "input-share",
      label: "键鼠共享",
      summary:
        "在已配对的 Windows 电脑之间共享键盘和鼠标，从屏幕边缘切换控制。",
      meta: "局域网 / Windows",
      icon: Keyboard,
      theme: "blue"
    }
  ]

  // 合并已安装且启用的插件，工具中心、悬浮窗和系统设置共用同一列表。
  const existingIds = new Set(items.map((item) => item.id))
  for (const plugin of plugins || []) {
    if (!plugin || !plugin.enabled || !plugin.id) continue
    if (existingIds.has(plugin.id)) continue
    existingIds.add(plugin.id)
    items.push({
      id: plugin.id,
      label: plugin.name || plugin.id,
      summary: plugin.description || "已安装工具插件",
      meta:
        import.meta.env.DEV && plugin.devUrl
          ? "插件 · 开发中"
          : `插件 v${plugin.version}`,
      icon: Blocks,
      iconUrl: getPluginLogoUrl(plugin),
      theme: resolvePluginTheme(plugin),
      isPlugin: true
    })
  }

  return items
}
