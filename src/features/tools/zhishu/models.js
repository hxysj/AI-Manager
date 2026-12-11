export const models = [
  { id: "chatgpt", name: "ChatGPT", site: "chatgpt.com", scholar: "翰林学士" },
  { id: "claude", name: "Claude", site: "claude.ai", scholar: "经史学士" },
  {
    id: "gemini",
    name: "Gemini",
    site: "gemini.google.com",
    scholar: "博物学士"
  },
  { id: "grok", name: "Grok", site: "grok.com", scholar: "典籍学士" },
  {
    id: "deepseek",
    name: "DeepSeek",
    site: "chat.deepseek.com",
    scholar: "算学博士"
  },
  { id: "doubao", name: "豆包", site: "www.doubao.com", scholar: "词章学士" },
  { id: "kimi", name: "Kimi", site: "www.kimi.com", scholar: "校书学士" },
  { id: "qianwen", name: "千问", site: "www.qianwen.com", scholar: "策问学士" }
]

export function modelName(id) {
  return models.find((model) => model.id === id)?.name || id
}

export function scholarName(provider) {
  return models.find((model) => model.id === provider)?.scholar || "学士"
}

export function statusLabel(status, loggedIn) {
  if (status === "ready" && loggedIn === true) return "已登录"
  if (status === "ready" && loggedIn === false) return "访客可用 · 未登录"
  return (
    {
      ready: "就绪",
      disconnected: "扩展未连接",
      closed: "网页未打开",
      checking: "检查中",
      "login-required": "请在网页登录",
      unavailable: "网页不可用"
    }[status] || "待探测"
  )
}

export function answerLabel(status) {
  return (
    {
      running: "生成中",
      done: "已完成",
      unconfirmed: "完成未确认",
      error: "失败",
      interrupted: "已中断"
    }[status] || ""
  )
}
