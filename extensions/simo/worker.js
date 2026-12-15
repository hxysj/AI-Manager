import { pageCommand } from "./page.js"
import { pageTool } from "./page-tools.js"
import { startDirectControl } from "./direct-control.js"
import { direct, fault } from "./direct-protocol.js"
import { directMarker } from "./direct-marker.js"
import {
  browserDebugger,
  closeAllDebuggers,
  closeDebugger,
  closeDebuggerAfterNavigation,
  executePageScript,
  inspectNetwork
} from "./debugger.js"
import { pageInput } from "./input.js"
import {
  beginAction,
  findAction,
  listActions,
  reconcileAction,
  settleAction
} from "./action-journal.js"

const host = "com.monkeythief.browser_guide"
const panels = new Set()
const requests = new Map()
const approvals = new Map()
const picks = new Map()
const bindingTasks = new Map()
const encoder = new TextEncoder()
const maxToolReplyBytes = 256 * 1024
const inputMethods = [
  "click_element",
  "fill_element",
  "hover_element",
  "press_key",
  "drag_element"
]
const planMethods = new Set(["click_element", "fill_element", "select_option"])
let native
let ready = false
let retryTimer
const panelOpens = new Set()
const nativeExecutions = new Set()
const directControl = startDirectControl({
  bind: scopeFor,
  execute: executeDirect,
  marker: updateDirectMarker,
  panelWrites: () => Promise.allSettled([...panelOpens]),
  onReady: connect,
  handoff: {
    stopNative,
    cleanup: (run) =>
      Promise.allSettled([...(run.debugTabs || [])].map(closeDebugger))
  }
})

const storeKey = (tabId) => `page-${tabId}`
const pauseKey = (tabId) => `paused-${tabId}`
const sharedKey = (tabId) => `shared-origin-${tabId}`
const send = (panel, value) => {
  if (panels.has(panel)) panel.postMessage(value)
}
const broadcast = (value) => panels.forEach((panel) => send(panel, value))

async function binding(tabId) {
  const key = storeKey(tabId)
  return (await chrome.storage.session.get(key))[key]
}

async function invokePage(page, method, args) {
  const command = [
    "bind",
    "pick",
    "cancel_pick",
    "control",
    "capture_visibility"
  ].includes(method)
  const [frame] = await chrome.scripting.executeScript({
    target: { tabId: page.tabId, documentIds: [page.documentId] },
    func: command ? pageCommand : pageTool,
    args: [method, args ?? {}]
  })
  if (!frame || frame.documentId !== page.documentId || frame.error)
    throw new Error("网页已变化，请重新点击扩展图标")
  if (command) return frame.result
  if (frame.result?.ok === false) throw new Error(frame.result.error)
  if (frame.result?.ok !== true || !Object.hasOwn(frame.result, "value"))
    throw new Error("网页工具未返回执行结果，请检查目标元素或刷新页面")
  return frame.result.value
}

async function revoke(tabId, paused = false) {
  const current = await binding(tabId)
  if (paused) await closeDebugger(tabId)
  if (!current) return
  await chrome.storage.session.remove(storeKey(tabId))
  for (const pending of approvals.values()) {
    if (pending.bindingId === current.id) pending.resolve(false)
  }
  for (const run of requests.values()) {
    if (
      paused &&
      run.method === "send" &&
      (run.page.tabId === tabId ||
        run.targetPage?.tabId === tabId ||
        run.controlPage?.tabId === tabId ||
        run.openedTabs.has(tabId))
    ) {
      run.cancel.abort()
      void setControl(run, null)
    }
  }
  broadcast({ type: "scope", tabId })
}

async function setControl(run, page) {
  if (run.external) return
  const previous = run.controlPage
  if (previous?.id === page?.id) return
  run.controlPage = page
  if (previous)
    await invokePage(previous, "control", {
      runId: run.id,
      active: false
    }).catch(() => {})
  if (!page || run.cancel.signal.aborted || run.controlPage !== page) return
  await invokePage(page, "control", { runId: run.id, active: true }).catch(
    () => {}
  )
  if (run.cancel.signal.aborted || run.controlPage !== page)
    await invokePage(page, "control", { runId: run.id, active: false }).catch(
      () => {}
    )
}

async function scopeFor(tab) {
  if (!tab) return { issue: "当前窗口没有可读取的网页" }
  if (!tab.url) return { issue: "请检查 Chrome 中 SIMO 的站点访问设置" }
  if (!/^https?:/.test(tab.url))
    return { issue: "Chrome 系统页面不支持网页读取，请切换到普通网站" }
  if (tab.status === "loading")
    return { loading: true, issue: "正在等待网页加载" }
  const pending = bindingTasks.get(tab.id)
  if (pending?.url === tab.url) return pending.result
  // 侧栏初次打开和切换网页可能同时请求绑定，同一文档只生成一个引用。
  const result = (
    pending ? pending.result.then(() => bindPage(tab)) : bindPage(tab)
  ).finally(() => {
    if (bindingTasks.get(tab.id)?.result === result) bindingTasks.delete(tab.id)
  })
  bindingTasks.set(tab.id, { url: tab.url, result })
  return result
}

async function bindPage(tab) {
  const access = pauseKey(tab.id)
  if ((await chrome.storage.session.get(access))[access])
    return { issue: "已暂停读取，点击工具栏的 SIMO 图标恢复" }
  const saved = await binding(tab.id)
  if (saved?.location === tab.url) return { page: saved }
  try {
    const [frame] = await chrome.scripting.executeScript({
      target: { tabId: tab.id },
      func: pageCommand,
      args: ["bind"]
    })
    const current = await chrome.tabs.get(tab.id)
    if (
      current.url !== tab.url ||
      current.status === "loading" ||
      !frame?.documentId ||
      !frame.result?.origin
    )
      return { issue: "正在等待网页加载" }
    const page = {
      ...frame.result,
      id: crypto.randomUUID(),
      tabId: tab.id,
      windowId: tab.windowId,
      incognito: tab.incognito,
      location: current.url,
      documentId: frame.documentId
    }
    if ((await chrome.storage.session.get(access))[access])
      return { issue: "已暂停读取，点击工具栏的 SIMO 图标恢复" }
    await chrome.storage.session.set({ [storeKey(tab.id)]: page })
    return { page }
  } catch {
    return { issue: "Chrome 未允许读取此网页。请检查扩展的站点访问设置" }
  }
}

chrome.action.onClicked.addListener(async (tab) => {
  if (directControl.blocked()) return
  // 先发出标签级配置，再同步发起打开请求，保留工具栏点击的用户手势。
  const opening = Promise.allSettled([
    chrome.sidePanel.setOptions({
      tabId: tab.id,
      path: `panel.html?tabId=${tab.id}`,
      enabled: true
    }),
    chrome.sidePanel.open({ tabId: tab.id })
  ])
  panelOpens.add(opening)
  try {
    for (const result of await opening) {
      if (result.status === "rejected") {
        console.warn(result.reason)
        return
      }
    }
  } finally {
    panelOpens.delete(opening)
  }
  if (directControl.blocked()) return
  const origin = /^https?:/.test(tab.url || "") ? new URL(tab.url).origin : ""
  void Promise.all([
    chrome.storage.session.remove(pauseKey(tab.id)),
    chrome.storage.session.set({ [sharedKey(tab.id)]: origin })
  ])
    .then(() => scopeFor(tab))
    .catch(console.warn)
    .finally(() => broadcast({ type: "scope", tabId: tab.id }))
})
chrome.tabs.onRemoved.addListener((tabId) => {
  directControl.invalidate(tabId)
  void chrome.storage.session.remove([
    pauseKey(tabId),
    sharedKey(tabId),
    `threads-${tabId}`
  ])
  void closeDebugger(tabId)
  void revoke(tabId)
})
chrome.debugger.onEvent.addListener(({ tabId }, method) => {
  if (
    !Number.isInteger(tabId) ||
    !["Page.javascriptDialogOpening", "Page.javascriptDialogClosed"].includes(
      method
    )
  )
    return
  for (const run of requests.values()) {
    if (
      run.method !== "send" ||
      run.controlPage?.tabId !== tabId ||
      run.cancel.signal.aborted
    )
      continue
    send(run.panel, {
      type: "native-dialog",
      runId: run.id,
      open: method === "Page.javascriptDialogOpening"
    })
  }
})
chrome.tabs.onUpdated.addListener((tabId, change, tab) => {
  if (change.url || change.status === "loading") directControl.invalidate(tabId)
  if (change.url) void closeDebuggerAfterNavigation(tabId, change.url)
  if (change.status === "loading") {
    // 同地址刷新也会换文档，串行撤销旧绑定后才允许绑定新页面。
    const pending = bindingTasks.get(tabId)
    const result = Promise.resolve(pending?.result)
      .catch(() => {})
      .then(() => revoke(tabId))
      .finally(() => {
        if (bindingTasks.get(tabId)?.result === result)
          bindingTasks.delete(tabId)
      })
    bindingTasks.set(tabId, { result })
    void result.catch(console.warn)
    broadcast({ type: "scope", tabId })
  } else if (change.status === "complete" || change.url) {
    broadcast({ type: "scope", tabId })
    if (change.status === "complete" && /^https?:/.test(tab.url || "")) {
      const key = sharedKey(tabId)
      void chrome.storage.session
        .get(key)
        .then(async (stored) => {
          if (stored[key] !== new URL(tab.url).origin) return
          await scopeFor(tab)
          broadcast({ type: "scope", tabId })
        })
        .catch(console.warn)
    }
  }
})

function connect() {
  if (native || directControl.blocked()) return
  let port
  try {
    port = chrome.runtime.connectNative(host)
  } catch {
    scheduleReconnect()
    return
  }
  native = port
  port.onMessage.addListener((message) => {
    if (native !== port) return
    if (directControl.blocked() && message.type === "tool") return
    if (message.type === "response-part") {
      const request = requests.get(message.id)
      if (!request) return
      request.parts ??= []
      request.parts.push(message.text)
      if (!message.last) return
      try {
        message = JSON.parse(request.parts.join(""))
      } catch {
        message = {
          type: "response",
          id: message.id,
          error: "无法读取完整的会话历史"
        }
      }
    }
    if (message.type === "response") {
      const request = requests.get(message.id)
      requests.delete(message.id)
      if (request?.method === "send") {
        request.cancel.abort()
        void setControl(request, null)
      }
      if (request?.method === "catalog" && !message.error) {
        ready = true
        broadcast({
          type: "connection",
          connected: true,
          catalog: message.data
        })
      }
      if (request?.panel) send(request.panel, message)
      if (request?.complete) request.complete(message)
    } else if (message.type === "event") {
      const request = requests.get(message.runId)
      if (request?.panel) send(request.panel, message)
    } else if (message.type === "tool") {
      void performTool(message, port)
    }
  })
  port.onDisconnect.addListener(() => {
    void chrome.runtime.lastError
    if (!clearNative(port, "与 AI-Manager 的连接已断开")) return
    void closeAllDebuggers()
    broadcast({ type: "connection", connected: false })
    scheduleReconnect()
  })
  void chrome.storage.local.get("profileKey").then(({ profileKey }) => {
    if (native === port && !directControl.blocked())
      requestNative("catalog", { profileKey })
  })
}

function clearNative(port, error) {
  if (native !== port) return false
  native = null
  ready = false
  for (const [id, request] of requests) {
    request.cancel?.abort()
    if (request.method === "send") void setControl(request, null)
    request.complete?.({ error })
    if (request.panel) send(request.panel, { type: "response", id, error })
  }
  requests.clear()
  return true
}

async function stopNative() {
  const port = native
  const runs = [...requests.values()].filter(({ method }) => method === "send")
  for (const run of runs) {
    run.cancel.abort()
    try {
      port?.postMessage({
        type: "request",
        id: crypto.randomUUID(),
        method: "cancel",
        params: { runId: run.id }
      })
    } catch {}
  }
  const operations = [
    ...nativeExecutions,
    ...runs.flatMap((run) => [run.execution, setControl(run, null)]),
    ...[...picks.values()].map((page) => invokePage(page, "cancel_pick"))
  ]
  if (port) {
    clearNative(port, "已被外部 Agent 接管")
    port.disconnect()
  }
  let timer
  try {
    const detach = closeAllDebuggers()
    await Promise.race([
      Promise.allSettled([...operations, detach]),
      new Promise((_, reject) => {
        timer = setTimeout(
          () => reject(fault("HANDOFF_INCOMPLETE", "旧任务尚未完成清理")),
          5000
        )
      })
    ])
  } finally {
    clearTimeout(timer)
  }
}

function scheduleReconnect() {
  if (retryTimer || !panels.size) return
  retryTimer = setTimeout(() => {
    retryTimer = null
    connect()
  }, 2200)
}

function requestNative(
  method,
  params = {},
  panel,
  id = crypto.randomUUID(),
  page
) {
  if (directControl.blocked()) throw new Error("已被外部 Agent 接管")
  if (!native) throw new Error("请先在 AI-Manager 的工具页连接 Chrome")
  const cancel = method === "send" ? new AbortController() : undefined
  requests.set(id, {
    id,
    method,
    panel,
    page,
    bindingId: page?.id,
    cancel,
    ...(cancel ? { openedTabs: new Map() } : {})
  })
  native.postMessage({ type: "request", id, method, params })
}

async function performTool(message, port) {
  const { id, runId, method, bindingId, args, toolCallId, files } = message
  const run = requests.get(runId)
  try {
    if (!run?.page || run.bindingId !== bindingId || run.cancel.signal.aborted)
      throw new Error("网页授权已失效，请重新授权")
    // 同一轮串行执行浏览器指令，防止并行模型调用交错操作焦点或网络基线。
    const call = { id, runId, method, args, toolCallId, files }
    const result = (run.execution || Promise.resolve()).then(() =>
      method === "browser_plan"
        ? executePlan(run, call)
        : executeRecordedTool(run, call)
    )
    run.execution = result.catch(() => {})
    nativeExecutions.add(run.execution)
    const tracked = run.execution
    void tracked.then(() => nativeExecutions.delete(tracked))
    const data = await result
    const reply = { type: "tool-result", id, data }
    if (encoder.encode(JSON.stringify(reply)).length > maxToolReplyBytes)
      throw new Error(
        "网页工具结果过大，请缩小 HTML 分页、网络记录或脚本返回范围"
      )
    if (native === port && !run.cancel.signal.aborted) port.postMessage(reply)
  } catch (error) {
    if (native === port)
      port.postMessage({ type: "tool-result", id, error: error.message })
  }
}

async function updateDirectMarker(run, active) {
  const next = (run.markerUpdate ?? Promise.resolve()).then(async () => {
    if (active && run.cancel.signal.aborted) return false
    const [frame] = await chrome.scripting.executeScript({
      target: { tabId: run.page.tabId, documentIds: [run.page.documentId] },
      func: directMarker,
      args: [run.id, active, direct.leaseMs, run.approval?.view ?? null]
    })
    return frame?.documentId === run.page.documentId && frame.result === true
  })
  run.markerUpdate = next.catch(() => {})
  return next
}

async function executeDirect(run, method, args, id, write) {
  await currentDirectPage(run)
  if (write) {
    const receipt = await findAction(run.page, id)
    if (receipt)
      return {
        actionReceipt: receipt,
        code:
          receipt.state === "unknown" ? "OUTCOME_UNKNOWN" : "ALREADY_DISPATCHED"
      }
    if (!run.refs.has(args.target.ref))
      throw fault("STALE_DOCUMENT", "请先在本次接管中重新观察目标元素")
  }
  const call = {
    id,
    runId: run.id,
    method,
    args: { ...args, tabId: run.bindingId }
  }
  return write ? executeRecordedTool(run, call) : executeTool(run, call)
}

async function currentDirectPage(run) {
  run.cancel.signal.throwIfAborted()
  const page = run.page
  const tab = await chrome.tabs.get(page.tabId).catch(() => null)
  if (
    !tab ||
    tab.status === "loading" ||
    tab.url !== page.location ||
    (await binding(page.tabId))?.id !== page.id
  )
    throw fault("STALE_DOCUMENT", "目标文档已变化，请重新接管")
  await invokePage(page, "document_check").catch(() => {
    throw fault("STALE_DOCUMENT", "目标权限已撤销或文档已变化")
  })
  run.cancel.signal.throwIfAborted()
  return page
}

async function askDirectApproval(run, { id, method, info, args, page }) {
  let abort
  let timer
  const answer = new Promise((resolve) => {
    abort = () => resolve(false)
    run.cancel.signal.addEventListener("abort", abort, { once: true })
    timer = setTimeout(abort, 60_000)
    run.approval = {
      id,
      resolve,
      view: { id, method, label: info.label, text: args.text, url: page.url }
    }
    if (run.cancel.signal.aborted) abort()
  })
  try {
    if (!(await updateDirectMarker(run, true))) return false
    run.notify("approval.required", { requestId: id, tool: method })
    return await answer
  } finally {
    clearTimeout(timer)
    run.cancel.signal.removeEventListener("abort", abort)
    run.approval = null
    if (!run.cancel.signal.aborted)
      await updateDirectMarker(run, true).catch(() => {})
  }
}

async function executePlan(run, call) {
  const { steps, tabId } = call.args
  if (
    !Array.isArray(steps) ||
    !steps.length ||
    steps.length > 20 ||
    steps.some((step) => !planMethods.has(step.method))
  )
    throw new Error("网页步骤必须是 1 至 20 个已确定的点击、填写或选择动作")
  const target = tabId || (run.targetPage || run.page).id
  const results = []
  for (const [index, step] of steps.entries()) {
    const number = index + 1
    const item = { step: number, method: step.method }
    results.push(item)
    try {
      const action = await executeRecordedTool(run, {
        ...call,
        id: `${call.id}:${number}`,
        method: step.method,
        args: { ...step.args, tabId: target }
      })
      item.actionReceipt = action.actionReceipt
      item.verification = action.verification?.status
      if (action.actionError || action.actionReceipt?.state === "unknown")
        throw new Error(action.actionError || "本步有待核对的操作")
      // 等待失败只停止后面的步骤，前一步不会再执行。
      if (step.waitAfter) {
        const wait = await executeTool(run, {
          ...call,
          method: "wait_for_page",
          args: { ...step.waitAfter, tabId: target }
        })
        item.ready = wait.ready
        if (!wait.ready) throw new Error("未观察到本步指定的页面状态")
      }
    } catch (error) {
      item.error = error.message
      return { status: "stopped", stoppedAt: number, steps: results }
    }
  }
  return { status: "completed", steps: results }
}

async function executeRecordedTool(run, call) {
  let page
  let receipt
  let data
  let error
  try {
    data = await executeTool(run, call, async (target) => {
      run.cancel.signal.throwIfAborted()
      receipt = await beginAction(target, call.id, call.method)
      page = target
    })
  } catch (cause) {
    if (!receipt) throw cause
    error = cause.message
  }
  if (!receipt) return data
  const unknown = Boolean(
    error ||
    data?.actionError ||
    ["unverified", "stopped"].includes(data?.verification?.status)
  )
  try {
    receipt = await settleAction(
      page,
      receipt.id,
      unknown ? "unknown" : "settled"
    )
  } catch {
    // 派发后结算失败时仍报告可能产生的副作用。
    receipt = { ...receipt, state: "unknown" }
    error ||= "网页操作已派发，结算记录暂时不可用"
  }
  return {
    ...data,
    ...(error ? { actionError: error } : {}),
    actionReceipt: receipt
  }
}

async function runPage(run, tabId, origin) {
  if (run.external) {
    if (tabId !== run.page.tabId || origin !== run.page.origin)
      throw fault("TAB_NOT_AUTHORIZED", "当前接管仅授权一个目标文档")
    return { page: await currentDirectPage(run) }
  }
  if (run.cancel.signal.aborted) throw new Error("任务已停止")
  const tab = await chrome.tabs.get(tabId)
  if (!tab.url || new URL(tab.url).origin !== origin)
    throw new Error("网页已跳转到其他站点，请在新页面发起操作")
  return scopeFor(tab)
}

async function executeTool(
  run,
  { id, runId, method, args, toolCallId, files },
  recordDispatch
) {
  run.cancel.signal.throwIfAborted()
  if (method === "download_status") {
    if (!run.downloads?.has(args.downloadId))
      throw new Error("这个下载不属于当前任务")
    const [item] = await chrome.downloads.search({ id: args.downloadId })
    if (!item) throw new Error("找不到这条下载记录")
    return {
      downloadId: item.id,
      name: item.filename.split(/[\\/]/).at(-1),
      state: item.state,
      bytesReceived: item.bytesReceived,
      totalBytes: item.totalBytes,
      error: item.error
    }
  }
  const autoExecute =
    !run.external && (await chrome.storage.local.get("autoExecute")).autoExecute
  if (method === "list_tabs") {
    if (run.external) {
      const page = await currentDirectPage(run)
      return {
        targetTabId: page.id,
        tabs: [
          { tabId: page.id, title: page.title, url: page.url, scope: "task" }
        ]
      }
    }
    // 重新发现已加载的任务页。自动执行时也检查当前配置中的其他标签。
    const tabs = await chrome.tabs.query({})
    await Promise.allSettled(
      tabs
        .filter(
          (tab) =>
            Boolean(tab.incognito) === Boolean(run.page.incognito) &&
            /^https?:/.test(tab.url || "") &&
            (autoExecute === true ||
              run.openedTabs.get(tab.id) === new URL(tab.url).origin)
        )
        .map((tab) => scopeFor(tab))
    )
  }
  // 手动授权与本轮打开的网页各自按来源检查。
  const stored = await chrome.storage.session.get(null)
  const canAccess = (page) =>
    page?.id &&
    Boolean(page.incognito) === Boolean(run.page.incognito) &&
    (run.external
      ? page.id === run.bindingId
      : autoExecute === true ||
        page.origin === run.page.origin ||
        stored[sharedKey(page.tabId)] === page.origin ||
        run.openedTabs.get(page.tabId) === page.origin)
  const pages = Object.values(stored).filter(canAccess)
  let target = run.targetPage || run.page
  if (method === "list_tabs" && !canAccess(target)) target = run.page
  if (args.tabId === run.bindingId) target = run.page
  else if (args.tabId && args.tabId !== target.id)
    target = pages.find((item) => item.id === args.tabId)
  if (!canAccess(target)) throw new Error("当前任务没有这个已授权的标签页")
  if (method === "list_tabs")
    return {
      targetTabId: target.id,
      contextTabId: run.page.id,
      activeTabId: run.page.id,
      tabs: pages.map((item) => ({
        tabId: item.id,
        title: item.title,
        url: item.url,
        scope: run.openedTabs.has(item.tabId)
          ? "task"
          : item.origin === run.page.origin
            ? "site"
            : stored[sharedKey(item.tabId)] === item.origin
              ? "shared"
              : "auto",
        windowId: item.windowId
      }))
    }
  const next = await runPage(run, target.tabId, target.origin)
  if (!next.page) throw new Error(next.issue)
  const page = next.page
  if (target.tabId === run.page.tabId) run.page = page
  if (target.tabId === run.targetPage?.tabId) run.targetPage = page
  const verify = (...params) => {
    send(run.panel, {
      type: "event",
      runId,
      event: { type: "tool-verification", id: toolCallId, name: method }
    })
    return verifyPage(run, snapshot, autoExecute === true, ...params)
  }
  const requireGrant = async () => {
    if (run.external) {
      await currentDirectPage(run)
      return
    }
    if (
      (await binding(page.tabId))?.id !== page.id ||
      run.cancel.signal.aborted
    )
      throw new Error("网页授权已撤销或任务已停止")
  }
  const requireDocument = async () => {
    await requireGrant()
    await invokePage(page, "document_check")
  }
  const checkExpectations = async () => {
    if (args.expect?.length)
      await invokePage(page, "check_expectations", { expect: args.expect })
  }
  const debuggerForPage = async () => {
    await requireDocument()
    run.debugTabs ??= new Set()
    run.debugTabs.add(page.tabId)
    return browserDebugger(page)
  }
  const snapshot = async (target) => {
    const { elements, ...data } = await invokePage(target, "inspect_page")
    const selected = []
    let size = encoder.encode(JSON.stringify(data)).length
    for (const element of elements) {
      size += encoder.encode(JSON.stringify(element)).length + 1
      if (size > 170 * 1024) break
      selected.push(element)
    }
    return {
      ...data,
      tabId: target.id,
      elements: selected,
      elementsTruncated:
        data.elementsTruncated || selected.length < elements.length
    }
  }
  await setControl(run, page)
  run.cancel.signal.throwIfAborted()
  if (method === "switch_tab") {
    run.targetPage = page
    return { ...(await snapshot(page)), targetTabId: page.id }
  }
  if (method === "wait_for_page") {
    const end = Date.now() + (args.timeoutMs || 15000)
    while (Date.now() < end) {
      await requireGrant()
      if (await invokePage(page, method, args))
        return { ...(await snapshot(page)), ready: true }
      await new Promise((resolve) => setTimeout(resolve, 250))
    }
    return { ready: false, url: page.url }
  }
  if (method === "inspect_page") {
    await requireGrant()
    return snapshot(page)
  }
  if (method === "prepare_upload") {
    await requireDocument()
    await checkExpectations()
    const { ref } = await invokePage(page, "file_input", args)
    return {
      tabId: page.id,
      documentId: page.documentId,
      hostname: page.hostname,
      ref
    }
  }
  if (
    method === "upload_files" &&
    args.uploadTarget?.documentId !== page.documentId
  )
    throw new Error("选择文件期间目标网页已变化，请重新定位上传控件")
  if (method === "read_action_receipts") {
    await requireGrant()
    return { tabId: page.id, receipts: await listActions(page) }
  }
  if (method === "reconcile_action") {
    await requireGrant()
    const current = await snapshot(page)
    await requireDocument()
    const receipt = await reconcileAction(page, args.receiptId)
    return { actionReceipt: receipt, page: current }
  }
  if (method === "inspect_network") {
    const session = await debuggerForPage()
    await requireGrant()
    return inspectNetwork(page, session, args)
  }
  const tabMethods = ["open_tab", "close_tab", "navigate_page", "capture_page"]
  const requiresApproval =
    tabMethods.includes(method) ||
    [
      "click_element",
      "fill_element",
      "select_option",
      "press_key",
      "drag_element",
      "execute_page_script",
      "upload_files",
      "download_file"
    ].includes(method)
  let url
  let info
  if (
    method === "open_tab" ||
    (method === "navigate_page" && args.mode === "url")
  ) {
    const destination = new URL(args.url)
    if (
      !["http:", "https:"].includes(destination.protocol) ||
      destination.username ||
      destination.password
    )
      throw new Error("只允许打开普通 HTTP 或 HTTPS 页面")
    url = destination.href
  }
  let download
  if (requiresApproval) {
    await checkExpectations()
    if (method === "download_file")
      download = await invokePage(page, "download_link", args)
    info =
      method === "execute_page_script"
        ? { label: "执行页面 JavaScript" }
        : method === "upload_files"
          ? await invokePage(page, "file_input", {
              ...args,
              ref: args.uploadTarget.ref
            })
          : download
            ? { label: `${download.label} · ${download.safeUrl}` }
            : tabMethods.includes(method)
              ? { label: url || page.title || page.hostname }
              : await invokePage(page, method, { ...args, confirmed: false })
    // 以扩展保存的权限为准，侧栏缓存和工具参数不能决定是否确认。
    if (autoExecute !== true) {
      const approval = {
        id,
        runId,
        toolCallId,
        method,
        page,
        info,
        args
      }
      const approved = await (run.external
        ? askDirectApproval(run, approval)
        : askApproval(run, approval))
      if (!approved) {
        if (run.external)
          throw fault("USER_CANCELLED", "用户取消或未在时限内批准网页操作")
        throw new Error("用户取消了本次网页操作")
      }
    }
  }
  await requireGrant()
  if (method === "download_file") {
    const next = await invokePage(page, "download_link", {
      target: { ref: download.ref }
    })
    if (next.url !== download.url || next.label !== download.label)
      throw new Error("确认后下载链接已变化，请重新观察")
    await checkExpectations()
    await recordDispatch(page)
    await requireDocument()
    let downloadId
    try {
      downloadId = await chrome.downloads.download({
        url: download.url,
        saveAs: args.saveAs === true,
        conflictAction: "uniquify"
      })
    } catch {
      throw new Error("浏览器未能确认是否已发起下载")
    }
    run.downloads ??= new Set()
    run.downloads.add(downloadId)
    return { tabId: page.id, downloadId, state: "requested" }
  }
  if (method === "upload_files") {
    if (
      !Array.isArray(files) ||
      !files.length ||
      files.length > 20 ||
      files.some((file) => typeof file !== "string")
    )
      throw new Error("没有从系统选择器收到有效文件")
    if (!info.multiple && files.length > 1)
      throw new Error("目标文件输入框只接受一个文件")
    const session = await debuggerForPage()
    const { root } = await session.send("DOM.getDocument", { depth: 0 })
    const { nodeId } = await session.send("DOM.querySelector", {
      nodeId: root.nodeId,
      selector: args.selector
    })
    if (!nodeId) throw new Error("未找到文件输入框")
    const input = { ...args, ref: info.ref }
    await invokePage(page, "file_input", input)
    await checkExpectations()
    await recordDispatch(page)
    await requireDocument()
    try {
      await session.send("DOM.setFileInputFiles", { nodeId, files })
    } catch {
      throw new Error("浏览器未能确认文件是否已放入目标输入框")
    }
    const { fileCount } = await invokePage(page, "file_input", input)
    return {
      tabId: page.id,
      fileCount,
      verification: {
        status: files.length === fileCount ? "matched" : "unverified"
      }
    }
  }
  if (method === "execute_page_script") {
    const session = await debuggerForPage()
    const result = await executePageScript(session, args.script, async () => {
      await requireDocument()
      await checkExpectations()
      await recordDispatch(page)
    })
    try {
      const next = await runPage(run, page.tabId, page.origin)
      if (!next.page) throw new Error(next.issue)
      if (next.page.tabId === run.page.tabId) run.page = next.page
      run.targetPage = next.page
      await setControl(run, next.page)
      return { action: method, result, page: await snapshot(next.page) }
    } catch (error) {
      return {
        action: method,
        result,
        verification: { status: "unverified", issue: error.message }
      }
    }
  }
  if (method === "open_tab") {
    const origin = new URL(url).origin
    await recordDispatch(page)
    await requireGrant()
    const tab =
      args.disposition === "window"
        ? (
            await chrome.windows.create({
              url,
              focused: false,
              incognito: (await chrome.tabs.get(page.tabId)).incognito
            })
          )?.tabs?.[0]
        : await chrome.tabs.create({
            url,
            active: false,
            windowId: page.windowId
          })
    if (!Number.isInteger(tab?.id)) throw new Error("未能打开任务页面")
    run.openedTabs.set(tab.id, origin)
    const verification = await verify(
      { tabId: tab.id, windowId: tab.windowId, origin },
      null
    )
    return { opened: true, url, tabId: verification.page?.tabId, verification }
  }
  if (method === "close_tab") {
    await recordDispatch(page)
    await requireGrant()
    await chrome.tabs.remove(page.tabId)
    run.openedTabs.delete(page.tabId)
    if (run.targetPage?.tabId === page.tabId) run.targetPage = null
    await setControl(run, null)
    return {
      closed: true,
      tabId: page.id,
      verification: { status: "closed" }
    }
  }
  if (method === "navigate_page") {
    await recordDispatch(page)
    await requireGrant()
    if (args.mode === "url") await chrome.tabs.update(page.tabId, { url })
    else if (args.mode === "back") await chrome.tabs.goBack(page.tabId)
    else if (args.mode === "forward") await chrome.tabs.goForward(page.tabId)
    else if (args.mode === "reload") await chrome.tabs.reload(page.tabId)
    else throw new Error("不支持此导航方式")
    return {
      navigationStarted: true,
      verification: await verify(page, null, {}, true)
    }
  }
  if (method === "capture_page") {
    const session = await debuggerForPage()
    await invokePage(page, "capture_visibility", { hidden: true })
    let data
    try {
      await requireDocument()
      const captured = await session.send("Page.captureScreenshot", {
        format: "jpeg",
        quality: 58,
        captureBeyondViewport: false
      })
      data = captured.data
      await requireDocument()
    } finally {
      await invokePage(page, "capture_visibility", { hidden: false }).catch(
        () => {}
      )
    }
    const dataUrl = `data:image/jpeg;base64,${data}`
    const bitmap = await createImageBitmap(await (await fetch(dataUrl)).blob())
    const scale = Math.min(1, 850 / Math.max(bitmap.width, bitmap.height))
    const canvas = new OffscreenCanvas(
      Math.max(1, Math.round(bitmap.width * scale)),
      Math.max(1, Math.round(bitmap.height * scale))
    )
    canvas.getContext("2d").drawImage(bitmap, 0, 0, canvas.width, canvas.height)
    bitmap.close()
    const blob = await canvas.convertToBlob({
      type: "image/jpeg",
      quality: 0.55
    })
    const bytes = new Uint8Array(await blob.arrayBuffer())
    if (bytes.length > 110_000)
      throw new Error("网页截图过大，请缩小浏览器窗口")
    let binary = ""
    for (const byte of bytes) binary += String.fromCharCode(byte)
    return {
      tabId: page.id,
      url: page.url,
      width: canvas.width,
      height: canvas.height,
      mediaType: "image/jpeg",
      data: btoa(binary)
    }
  }
  const finalArgs = { ...args, confirmed: requiresApproval }
  if (info?.ref)
    finalArgs[method === "drag_element" ? "from" : "target"] = {
      ref: info.ref
    }
  if (info?.toRef) finalArgs.to = { ref: info.toRef }
  const useBrowserInput = inputMethods.includes(method)
  if (!requiresApproval && !useBrowserInput) {
    await checkExpectations()
    const data = await invokePage(page, method, finalArgs)
    return { ...data, tabId: page.id }
  }
  const observation = {
    target: finalArgs.target,
    action: method,
    text: args.text,
    clear: args.clear,
    values: args.values
  }
  const before = await invokePage(page, "observe_page", observation)
  const opened = new Set((await chrome.tabs.query({})).map((tab) => tab.id))
  await requireGrant()
  const checkTarget = async () => {
    // 固定引用后复查用户看到的目标及键盘焦点，防止动态页面复用同一节点。
    if (info) {
      const current = await invokePage(page, method, {
        ...finalArgs,
        confirmed: false
      })
      if (JSON.stringify(current) !== JSON.stringify(info))
        throw new Error("确认后目标元素或焦点已变化，请重新观察页面")
    }
    await checkExpectations()
  }
  await checkTarget()
  let data
  let actionError
  try {
    if (useBrowserInput) {
      const session = await debuggerForPage()
      const invoke = (name, params) => invokePage(page, name, params)
      data = await pageInput(
        session,
        invoke,
        method,
        finalArgs,
        run.cancel.signal,
        requireGrant,
        async () => {
          await checkTarget()
          if (method !== "hover_element") {
            await recordDispatch(page)
            await requireDocument()
          }
        }
      )
    } else {
      await recordDispatch(page)
      await requireDocument()
      data = await invokePage(page, method, finalArgs)
    }
  } catch (error) {
    // 页面切换可能先于脚本返回，检查实际结果后报告。
    actionError = error.message
  }
  const verification = await verify(
    page,
    before,
    observation,
    false,
    opened,
    info?.destinationOrigin
  )
  if (actionError && ["unchanged", "unverified"].includes(verification.status))
    throw new Error(actionError)
  return {
    ...data,
    tabId: run.targetPage?.id || page.id,
    actionError,
    verification
  }
}

async function verifyPage(
  run,
  snapshot,
  autoExecute,
  original,
  before,
  observation = {},
  navigation = false,
  opened,
  destinationOrigin
) {
  let verified
  let issue
  const start = Date.now()
  const limit = start + 7500
  for (let now = start; now < limit; now = Date.now()) {
    if (run.cancel.signal.aborted) return { status: "stopped" }
    try {
      const child =
        !run.external &&
        opened &&
        (await chrome.tabs.query({})).find(
          (tab) => tab.openerTabId === original.tabId && !opened.has(tab.id)
        )
      const childOrigin =
        child?.url && /^https?:/.test(child.url)
          ? new URL(child.url).origin
          : null
      const followChild =
        childOrigin && (autoExecute || childOrigin === destinationOrigin)
      const next = await runPage(
        run,
        child?.id ?? original.tabId,
        followChild ? childOrigin : original.origin
      )
      if (next.page) {
        const newest = next.page
        const after = await invokePage(newest, "observe_page", observation)
        const changes = []
        if (newest.tabId !== original.tabId) changes.push("打开新标签页")
        if (newest.location !== original.location) changes.push("网址已变化")
        if (newest.documentId !== original.documentId)
          changes.push("文档已更新")
        if (before && after.title !== before.title) changes.push("标题已变化")
        if (
          before &&
          JSON.stringify(after.elements) !== JSON.stringify(before.elements)
        )
          changes.push("可见元素已变化")
        if (before && after.text !== before.text) changes.push("可见文本已变化")
        if (child && (followChild || run.openedTabs.has(original.tabId)))
          run.openedTabs.set(newest.tabId, newest.origin)
        if (newest.tabId === run.page.tabId) run.page = newest
        run.targetPage = newest
        // 给跳转和异步渲染留出时间，再提交实际读取到的页面证据。
        const status =
          after.matches === true
            ? "matched"
            : changes.length
              ? "changed"
              : "unchanged"
        verified = { status, changes, page: after }
        if (
          status === "matched" ||
          (changes.length && now - start >= 700) ||
          (!before && !navigation) ||
          (before && now - start >= 3000)
        ) {
          await setControl(run, newest)
          // 页面在验证后继续跳转时，仍保留本次已经取得的证据。
          verified.page = await snapshot(newest).catch(() => after)
          return verified
        }
      } else {
        verified = null
        issue = next.issue
      }
    } catch (error) {
      verified = null
      issue = error.message
    }
    await new Promise((resolve) => setTimeout(resolve, 220))
  }
  return verified || { status: "unverified", issue }
}

async function askApproval(
  run,
  { id, runId, toolCallId, page, method, info, args }
) {
  let abort
  try {
    return await new Promise((resolve) => {
      abort = () => resolve(false)
      run.cancel.signal.addEventListener("abort", abort, { once: true })
      approvals.set(id, {
        panel: run.panel,
        bindingId: page.id,
        resolve: resolve
      })
      if (run.cancel.signal.aborted) return abort()
      send(run.panel, {
        type: "approval",
        id,
        runId,
        toolCallId,
        method,
        info,
        url: page.url,
        text:
          args.script ??
          args.text ??
          args.key ??
          args.values?.join("、") ??
          info.to
      })
    })
  } finally {
    run.cancel.signal.removeEventListener("abort", abort)
    approvals.delete(id)
    send(run.panel, { type: "approval-end", id, runId })
  }
}

chrome.runtime.onInstalled.addListener(
  () => void directControl.initialized.then(connect)
)
chrome.runtime.onStartup.addListener(
  () => void directControl.initialized.then(connect)
)
chrome.runtime.onMessageExternal.addListener((message, sender, respond) => {
  // replaceState 更新后，Chrome 提供的发送者地址可能仍含配对片段。
  const senderPage = sender.url?.split("#", 1)[0] || ""
  if (
    message?.type !== "pair-profile" ||
    !/^http:\/\/127\.0\.0\.1:\d+\/browser-guide\/?$/.test(senderPage)
  )
    return
  if (directControl.taken()) {
    respond({ error: "已被外部 Agent 接管", code: "EXTERNAL_TAKEOVER_ACTIVE" })
    return
  }
  connect()
  if (!native) {
    respond({ error: "无法连接 AI-Manager" })
    return
  }
  const id = crypto.randomUUID()
  requests.set(id, {
    complete: async ({ data, error }) => {
      if (error) return respond({ error })
      await chrome.storage.local.set({ profileKey: data.profileKey })
      requestNative("catalog", { profileKey: data.profileKey })
      respond({ connected: true })
    }
  })
  native.postMessage({
    type: "request",
    id,
    method: "pair-profile",
    params: { ticket: message.ticket }
  })
  return true
})
chrome.runtime.onConnect.addListener((panel) => {
  const panelUrl = chrome.runtime.getURL("panel.html")
  if (
    panel.name !== "browser-guide" ||
    !panel.sender?.url?.startsWith(panelUrl)
  )
    return
  // 来源中的标签 ID 固定到本次连接，切换标签不会让后台侧栏读到其他页面。
  const match = /^\?tabId=(\d+)$/.exec(panel.sender.url.slice(panelUrl.length))
  if (!match) return
  const tabId = Number(match[1])
  if (directControl.taken()) return panel.disconnect()
  panels.add(panel)
  panel.onDisconnect.addListener(() => {
    panels.delete(panel)
    for (const [id, run] of requests) {
      if (run.panel !== panel || run.method !== "send") continue
      run.cancel.abort()
      void setControl(run, null)
      for (const tabId of run.debugTabs || []) void closeDebugger(tabId)
      if (native) requestNative("cancel", { runId: id })
    }
    if (!panels.size && !directControl.blocked()) void closeAllDebuggers()
    const pick = picks.get(panel)
    if (pick) void invokePage(pick, "cancel_pick").catch(() => {})
    picks.delete(panel)
  })
  panel.onMessage.addListener((message) => {
    void handlePanel(panel, tabId, message).catch((error) => {
      send(panel, { type: "response", id: message.id, error: error.message })
    })
  })
  if (ready) requestNative("catalog")
  else connect()
})

async function handlePanel(panel, tabId, { id, method, params = {} }) {
  await directControl.initialized
  if (directControl.blocked()) throw new Error("已被外部 Agent 接管")
  const respond = (data) => send(panel, { type: "response", id, data })
  if (method === "approve") {
    const approval = approvals.get(params.id)
    if (approval?.panel === panel) approval.resolve(params.approved === true)
    return respond({})
  }
  if (method === "cancel") {
    const run = requests.get(params.runId)
    if (run?.panel === panel && run.method === "send") {
      run.cancel.abort()
      void setControl(run, null)
      for (const tabId of run.debugTabs || []) void closeDebugger(tabId)
      if (native) requestNative("cancel", { runId: params.runId })
    }
    return respond({})
  }
  if (method === "cancel-pick") {
    const pick = picks.get(panel)
    if (pick) await invokePage(pick, "cancel_pick")
    return respond({})
  }
  if (method === "catalog") {
    const { profileKey } = await chrome.storage.local.get("profileKey")
    requestNative(method, { profileKey }, panel, id)
    return
  }
  if (method === "reasoning-options") {
    requestNative(
      method,
      { targetId: params.targetId, model: params.model },
      panel,
      id
    )
    return
  }
  const tab = await chrome.tabs.get(tabId)
  if (directControl.blocked()) throw new Error("已被外部 Agent 接管")
  if (method === "scope") return respond(await scopeFor(tab))
  const page = await binding(tabId)
  if (directControl.blocked()) throw new Error("已被外部 Agent 接管")
  if (!page || page.id !== params.bindingId || page.location !== tab.url)
    throw new Error("请先在当前网页点击扩展图标授权")
  if (method === "revoke") {
    await Promise.all([
      chrome.storage.session.remove(sharedKey(page.tabId)),
      chrome.storage.session.set({ [pauseKey(page.tabId)]: true })
    ])
    await revoke(page.tabId, true)
    return respond({})
  }
  if (method === "pick") {
    picks.set(panel, page)
    try {
      return respond(await invokePage(page, "pick"))
    } finally {
      picks.delete(panel)
    }
  }
  if (!["threads", "messages", "send", "delete-thread"].includes(method))
    throw new Error("未知侧栏操作")
  // 标签页、域名和文档绑定只从扩展授权记录取值。
  requestNative(
    method,
    { ...params, tabId: page.tabId, origin: page.origin, bindingId: page.id },
    panel,
    id,
    page
  )
}
