import {
  direct,
  directAddress,
  directSubprotocol,
  fault,
  object,
  uuid
} from "./direct-protocol.js"
import { toolDirectory, validateTool } from "./direct-tools.js"

const alarmName = "simo-direct-reconnect"
const recoveryKey = "simoDirectPanelRecovery"
const externalBusy = "已被外部 Agent 接管"
const encode = new TextEncoder()

export function startDirectControl({
  bind,
  execute,
  handoff,
  marker,
  panelWrites,
  onReady
}) {
  let recovering = true
  let socket
  let connected = false
  let heartbeat
  let lastMessage
  let instanceId
  let takeover
  const supported = typeof chrome.sidePanel.close === "function"
  const blocked = () => recovering || Boolean(takeover)
  const send = (message) => {
    if (socket?.readyState !== WebSocket.OPEN) return
    const wire = JSON.stringify(message)
    if (encode.encode(wire).length > direct.maxBytes)
      throw fault("RESULT_TOO_LARGE", "工具结果过大，请缩小读取范围")
    socket.send(wire)
  }
  const event = (method, params) => send({ jsonrpc: "2.0", method, params })
  const assertOwner = (current) => {
    if (takeover !== current || current.cancel.signal.aborted)
      throw fault("TAKEOVER_EXPIRED", "接管已结束，请发起新的任务")
  }
  const own = (params) => {
    const current = takeover
    if (
      !current ||
      current.phase !== "active" ||
      current.clientId !== params.clientId ||
      current.id !== params.takeoverId
    )
      throw fault("TAKEOVER_EXPIRED", "没有与此客户端和引用相符的接管")
    return current
  }

  async function restorePanels(saved) {
    if (!saved) return
    const live = new Set((await chrome.tabs.query({})).map((tab) => tab.id))
    await Promise.all([
      chrome.sidePanel.setOptions(saved.global),
      ...saved.tabs
        .filter(({ tabId }) => live.has(tabId))
        .map(async (options) => {
          try {
            await chrome.sidePanel.setOptions(options)
          } catch (error) {
            if (
              await chrome.tabs.get(options.tabId).then(
                () => true,
                () => false
              )
            )
              throw error
          }
        })
    ])
    await chrome.storage.session.remove(recoveryKey)
  }

  async function suspendPanels(current) {
    await panelWrites()
    assertOwner(current)
    const tabs = await chrome.tabs.query({ windowType: "normal" })
    const global = await chrome.sidePanel.getOptions({})
    const options = await Promise.all(
      tabs.map(async ({ id }) => {
        const panel = await chrome.sidePanel
          .getOptions({ tabId: id })
          .catch(() => null)
        return panel?.path === `panel.html?tabId=${id}`
          ? { ...panel, tabId: id }
          : null
      })
    )
    const saved = { global, tabs: options.filter(Boolean) }
    current.panelState = saved
    await chrome.storage.session.set({ [recoveryKey]: saved })
    assertOwner(current)
    // 按面板类型关闭。无对应展开面板时 Chrome 可能拒绝，之后再检查实际上下文。
    const windows = new Set(tabs.map(({ windowId }) => windowId))
    await Promise.allSettled([
      ...saved.tabs.map(({ tabId }) => chrome.sidePanel.close({ tabId })),
      ...[...windows].map((windowId) => chrome.sidePanel.close({ windowId }))
    ])
    await Promise.all([
      chrome.sidePanel.setOptions({ enabled: false }),
      ...saved.tabs.map(async ({ tabId }) => {
        try {
          await chrome.sidePanel.setOptions({ tabId, enabled: false })
        } catch (error) {
          if (
            await chrome.tabs.get(tabId).then(
              () => true,
              () => false
            )
          )
            throw error
        }
      })
    ])
    const open = await chrome.runtime.getContexts({
      contextTypes: ["SIDE_PANEL"]
    })
    if (open.length) throw fault("HANDOFF_INCOMPLETE", "SIMO 侧栏仍然打开")
  }

  async function release(current, reason) {
    if (takeover !== current) return { released: false }
    if (current.releasing) return current.releasing
    current.phase = "releasing"
    current.cancel.abort()
    current.releasing = (async () => {
      await current.preparing?.catch(() => {})
      await current.execution?.catch(() => {})
      if (current.page) await marker(current, false).catch(() => {})
      await handoff.cleanup(current)
      try {
        await restorePanels(current.panelState)
      } catch {
        recovering = true
        throw fault("HANDOFF_INCOMPLETE", "恢复 SIMO 侧栏失败，扩展将重试")
      } finally {
        if (takeover === current) takeover = undefined
        if (!recovering) onReady()
        if (connected) event("task.ended", { takeoverId: current.id, reason })
      }
      return { released: true }
    })()
    return current.releasing
  }

  function end(current, reason) {
    if (current) void release(current, reason).catch(console.warn)
  }

  async function begin(clientId) {
    if (!supported)
      throw fault(
        "BROWSER_UNSUPPORTED",
        "外部接管需要支持关闭侧栏的 Chrome 141 或以上版本"
      )
    if (blocked()) throw fault("TAKEOVER_BUSY", externalBusy)
    const current = {
      id: crypto.randomUUID(),
      clientId,
      phase: "handoff",
      external: true,
      cancel: new AbortController(),
      openedTabs: new Map(),
      refs: new Set(),
      captures: new Set(),
      calls: new Map(),
      lastUse: Date.now(),
      notify: (method, params) =>
        event(method, { takeoverId: current.id, ...params })
    }
    takeover = current
    current.preparing = (async () => {
      const [tab] = await chrome.tabs.query({
        active: true,
        lastFocusedWindow: true,
        windowType: "normal"
      })
      if (!tab?.id || tab.incognito || !/^https?:/.test(tab.url || ""))
        throw fault(
          "TAB_NOT_AUTHORIZED",
          "请选择普通窗口中的 HTTP 或 HTTPS 网页"
        )
      current.tabId = tab.id
      const { page, issue } = await bind(tab)
      assertOwner(current)
      if (!page) throw fault("TAB_NOT_AUTHORIZED", issue)
      current.page = page
      current.bindingId = page.id
      await handoff.stopNative()
      assertOwner(current)
      await suspendPanels(current)
      assertOwner(current)
      if (!(await marker(current, true)))
        throw fault("HANDOFF_INCOMPLETE", "目标文档无法显示接管提示")
      assertOwner(current)
      current.phase = "active"
    })()
    try {
      await current.preparing
      assertOwner(current)
      return {
        takeoverId: current.id,
        target: { tabId: current.page.id, url: current.page.url },
        scope: ["read", "confirm"]
      }
    } catch (error) {
      await release(current, error.code || "HANDOFF_INCOMPLETE")
      throw error
    }
  }

  async function call(current, { tool, args, requestId }) {
    const spec = validateTool(tool, args)
    if (typeof requestId !== "string" || !uuid.test(requestId))
      throw fault("INVALID_ARGS", "requestId 必须是 UUID")
    if (args.tabId && args.tabId !== current.bindingId)
      throw fault("TAB_NOT_AUTHORIZED", "此标签不属于本次任务")
    const fingerprint = JSON.stringify([tool, args])
    const previous = current.calls.get(requestId)
    if (previous) {
      if (previous.fingerprint !== fingerprint)
        throw fault("REQUEST_ID_CONFLICT", "此请求 ID 已用于不同参数")
      return previous.result
    }
    if (current.pending >= 8 || current.calls.size >= 128)
      throw fault("QUEUE_FULL", "接管请求已达上限")
    current.pending = (current.pending ?? 0) + 1
    const result = (current.execution ?? Promise.resolve())
      .then(async () => {
        assertOwner(current)
        if (args.elementId && !current.refs.has(args.elementId))
          throw fault("STALE_DOCUMENT", "请先在本次接管中重新观察目标元素")
        if (args.captureId && !current.captures.has(args.captureId))
          throw fault("STALE_DOCUMENT", "请在本次接管中从第一页重新读取")
        const data = await execute(
          current,
          tool,
          args,
          requestId,
          spec.permission === "confirm"
        )
        if (data?.actionReceipt?.state === "unknown")
          return { ...data, code: "OUTCOME_UNKNOWN" }
        if (data?.actionReceipt && current.cancel.signal.aborted) return data
        assertOwner(current)
        for (const item of data?.elements ??
          data?.verification?.page?.elements ??
          []) {
          if (item.ref) current.refs.add(item.ref)
        }
        while (current.refs.size > 600)
          current.refs.delete(current.refs.values().next().value)
        if (data?.captureId) {
          current.captures.add(data.captureId)
          if (current.captures.size > 8)
            current.captures.delete(current.captures.values().next().value)
        }
        return data
      })
      .finally(() => {
        current.pending--
        current.lastUse = Date.now()
      })
    current.execution = result.catch(() => {})
    current.calls.set(requestId, { fingerprint, result })
    return result
  }

  async function dispatch(method, params) {
    if (typeof params.clientId !== "string" || !uuid.test(params.clientId))
      throw fault("INVALID_ARGS", "clientId 必须是 UUID")
    const mine = takeover?.clientId === params.clientId ? takeover : null
    if (method === "session.status")
      return {
        instanceId,
        connected,
        supported,
        state: takeover?.phase ?? "standby",
        ...(mine ? { takeoverId: mine.id } : {})
      }
    if (method === "tools.list")
      return { tools: toolDirectory(mine?.phase === "active", supported) }
    if (method === "takeover.start") return begin(params.clientId)
    if (method === "tools.call") return call(own(params), params)
    if (method === "task.cancel" || method === "takeover.release")
      return release(own(params), method)
    throw fault("METHOD_NOT_FOUND", "未知直连方法")
  }

  function connect() {
    if (socket || !instanceId || recovering) return
    const ws = new WebSocket(
      `ws://${directAddress}${direct.path}`,
      directSubprotocol
    )
    socket = ws
    lastMessage = Date.now()
    heartbeat = setInterval(() => {
      if (Date.now() - lastMessage >= direct.leaseMs) return ws.close()
      const current = takeover
      if (current?.phase === "active") {
        if (Date.now() - current.lastUse >= direct.idleMs) end(current, "idle")
        else
          void marker(current, true).then(
            (shown) => {
              if (!shown) end(current, "indicator_unavailable")
            },
            () => end(current, "indicator_unavailable")
          )
      }
      if (connected) event("session.ping", {})
    }, direct.heartbeatMs)
    ws.onopen = () =>
      event("session.hello", {
        version: direct.version,
        instanceId,
        extensionVersion: chrome.runtime.getManifest().version,
        maxBytes: direct.maxBytes
      })
    ws.onmessage = async ({ data }) => {
      if (socket !== ws) return
      let message
      try {
        if (
          typeof data !== "string" ||
          encode.encode(data).length > direct.maxBytes
        )
          return ws.close()
        message = JSON.parse(data)
        if (message?.jsonrpc !== "2.0" || !object(message.params))
          return ws.close()
        if (!connected) {
          if (
            message.method !== "session.hello" ||
            message.params.version !== direct.version
          )
            return ws.close()
          lastMessage = Date.now()
          connected = true
          event("session.ready", {})
          return
        }
        if (message.method === "session.pong") {
          lastMessage = Date.now()
          return
        }
        if (
          typeof message.id !== "string" ||
          !uuid.test(message.id) ||
          typeof message.method !== "string"
        )
          return ws.close()
        const result = await dispatch(message.method, message.params)
        if (socket === ws) {
          send({ jsonrpc: "2.0", id: message.id, result })
          if (message.method === "takeover.start")
            event("takeover.changed", {
              takeoverId: result.takeoverId,
              state: "active"
            })
        }
      } catch (error) {
        if (
          socket === ws &&
          typeof message?.id === "string" &&
          uuid.test(message.id)
        )
          send({
            jsonrpc: "2.0",
            id: message.id,
            error: {
              code: -32000,
              message: String(error.message).slice(0, 1000),
              data: {
                code:
                  typeof error.code === "string"
                    ? error.code
                    : error.name === "AbortError"
                      ? "TAKEOVER_EXPIRED"
                      : "TOOL_FAILED"
              }
            }
          })
        else ws.close()
      }
    }
    ws.onclose = () => {
      if (socket !== ws) return
      socket = undefined
      connected = false
      clearInterval(heartbeat)
      end(takeover, "disconnected")
    }
  }

  async function recoverPanels() {
    if (!recovering || takeover) return
    const saved = (await chrome.storage.session.get(recoveryKey))[recoveryKey]
    await restorePanels(saved)
    recovering = false
  }
  const initialized = (async () => {
    await chrome.alarms.create(alarmName, { periodInMinutes: 0.5 })
    const config = await chrome.storage.local.get("directInstanceId")
    instanceId = config.directInstanceId || crypto.randomUUID()
    if (!config.directInstanceId)
      await chrome.storage.local.set({ directInstanceId: instanceId })
    await recoverPanels()
    connect()
  })()
    .catch(console.warn)
    .finally(() => onReady())
  chrome.alarms.onAlarm.addListener(({ name }) => {
    if (name === alarmName)
      void initialized
        .then(recoverPanels)
        .then(() => {
          onReady()
          connect()
        })
        .catch(console.warn)
  })
  chrome.runtime.onMessage.addListener((message, sender, respond) => {
    if (
      message?.type === "simo-direct-status" &&
      sender.url === chrome.runtime.getURL("options.html")
    ) {
      respond({ connected, supported, state: takeover?.phase ?? "standby" })
      return
    }
    const current = takeover
    if (
      message?.type !== "simo-direct-control" ||
      !current ||
      current.phase !== "active" ||
      sender.id !== chrome.runtime.id ||
      sender.frameId !== 0 ||
      sender.tab?.id !== current.page?.tabId ||
      sender.documentId !== current.page?.documentId ||
      message.takeoverId !== current.id
    )
      return
    if (message.action === "stop") end(current, "user_stopped")
    if (
      message.action === "approve" &&
      current.approval &&
      message.approvalId === current.approval?.id
    )
      current.approval.resolve(message.approved === true)
  })
  return {
    blocked,
    initialized,
    taken: () => Boolean(takeover),
    invalidate(tabId) {
      if (takeover?.tabId === tabId) end(takeover, "document_changed")
    }
  }
}
