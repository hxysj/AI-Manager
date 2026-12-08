import { attachZhishuWeb, workspaceProtocol } from "./zhishu-web.js"

const host = "com.monkeythief.zhishu"
const pending = new Map()
let connection

function request(port, method, params) {
  return new Promise((resolve, reject) => {
    const id = crypto.randomUUID()
    pending.set(id, { resolve, reject })
    try {
      port.postMessage({ type: "request", id, method, params })
    } catch (error) {
      pending.delete(id)
      reject(error)
    }
  })
}

function connect() {
  if (connection) return connection
  const port = chrome.runtime.connectNative(host)
  connection = port
  const web = attachZhishuWeb(port)
  port.onMessage.addListener((message) => {
    if (message.type === "web-command") {
      web.handle(message)
      return
    }
    if (message.type !== "response") return
    const waiter = pending.get(message.id)
    if (!waiter) return
    pending.delete(message.id)
    if (message.error) waiter.reject(new Error(message.error))
    else waiter.resolve(message.data)
  })
  port.onDisconnect.addListener(() => {
    void chrome.runtime.lastError
    web.close()
    connection = null
    for (const waiter of pending.values())
      waiter.reject(new Error("智枢与桌面应用的连接已断开"))
    pending.clear()
    void chrome.action.setBadgeText({ text: "" })
  })
  return port
}

async function reconnect() {
  const { profileKey } = await chrome.storage.local.get("profileKey")
  if (!profileKey || connection) return
  await request(connect(), "web-ready", { profileKey, workspaceProtocol })
  await chrome.action.setBadgeText({ text: "ON" })
}

function start() {
  // 已配对浏览器重启后恢复连接，也允许桌面应用比浏览器稍晚启动。
  void chrome.alarms.create("zhishu-reconnect", { periodInMinutes: 1 })
  void reconnect().catch(() => {})
}

chrome.runtime.onInstalled.addListener(start)
chrome.runtime.onStartup.addListener(start)
chrome.alarms.onAlarm.addListener((alarm) => {
  if (alarm.name === "zhishu-reconnect") void reconnect().catch(() => {})
})
chrome.action.onClicked.addListener(() => void reconnect().catch(() => {}))
chrome.runtime.onMessageExternal.addListener((message, sender, respond) => {
  const page = sender.url?.split("#", 1)[0] || ""
  if (
    message?.type !== "pair-profile" ||
    !/^http:\/\/127\.0\.0\.1:\d+\/zhishu\/?$/.test(page)
  )
    return
  void (async () => {
    try {
      // 只处理桌面端打开的本机一次性配对页面。
      const port = connect()
      const { profileKey } = await request(port, "pair-profile", {
        ticket: message.ticket
      })
      await chrome.storage.local.set({ profileKey })
      await request(port, "web-ready", { profileKey, workspaceProtocol })
      await chrome.action.setBadgeText({ text: "ON" })
      start()
      respond({ connected: true })
    } catch (error) {
      respond({ error: error.message })
    }
  })()
  return true
})
