import {
  Activity,
  Braces,
  Cable,
  Compass,
  FileDiff,
  GitBranchIcon,
  Image as ImageIcon,
  Images,
  Keyboard,
  MessagesSquare,
  Network,
  PawPrint,
  Plug,
  ScanLine,
  ServerCog,
  Share2,
  StickyNote
} from "lucide-vue-next"
import simoAvatarUrl from "../../../extensions/simo/simo-avatar.png?url"

// 工具中心、悬浮窗和设置共用入口，保持名称、图标及可用条件一致。
export function getToolItems({ cliTargets = [], repos = [] } = {}) {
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
      id: "json-agent",
      label: "JSON 智能解析",
      summary: "格式化 JSON，并通过 Codex Agent 按指令修复异常内容。",
      meta: "JSON / Agent",
      icon: Braces,
      theme: "purple"
    },
    {
      id: "string-diff",
      label: "差异对比",
      summary: "对比两个字符串或 JSON 内容，定位路径、行和字符差异。",
      meta: "文本 / JSON",
      icon: FileDiff,
      theme: "green"
    },
    {
      id: "image-link-extractor",
      label: "图片链接提取",
      summary: "从文本、Markdown、HTML 或 JSON 中提取图片并批量导出。",
      meta: "图片 / 导出",
      icon: ImageIcon,
      theme: "orange"
    },
    {
      id: "coordinate-overlay",
      label: "坐标框预览",
      summary: "载入题目接口 JSON，在原图上查看题框与作答框并控制单框显隐。",
      meta: "题框 / 作答框",
      icon: ScanLine,
      theme: "blue"
    },
    {
      // 端口监测直接使用桌面端系统权限，不依赖浏览器工具服务。
      id: "port-monitor",
      label: "端口监测",
      summary: "查看本机监听端口、所属程序和系统服务，并按需关闭进程。",
      meta: "本机进程",
      icon: Network,
      theme: "blue"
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

  // 仅在应用状态确认本机已安装 Codex 后提供宠物管理入口。
  if (
    cliTargets.some(
      (target) => target.id === "codex" && target.installed === true
    )
  ) {
    items.push({
      id: "codex-pets",
      label: "Codex 宠物",
      summary: "管理 Codex 宠物的名称、启用状态和本地文件。",
      meta: "本机 Codex",
      icon: PawPrint,
      theme: "sky"
    })
  }

  return items
}
