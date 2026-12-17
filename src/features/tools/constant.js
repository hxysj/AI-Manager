import {
  Blocks,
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

// 优先使用插件包自带图标，未携带图标时按插件 ID 生成通用默认标识，基座不内置具体插件信息。
export function getPluginLogoUrl(plugin) {
  if (!plugin) return ""
  const explicit = String(plugin.iconUrl || plugin.iconDataUrl || "").trim()
  if (explicit) return explicit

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
