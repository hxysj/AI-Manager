const ui = Object.fromEntries(
  [...document.querySelectorAll("[id]")].map((element) => [element.id, element])
)
const windowId = (await chrome.windows.getCurrent()).id
const pending = new Map()
const approvals = new Map()
const toolLabels = {
  list_tabs: "读取标签页",
  open_tab: "打开网页",
  switch_tab: "切换标签页",
  close_tab: "关闭标签页",
  navigate_page: "导航网页",
  wait_for_page: "等待网页",
  hover_element: "悬停元素",
  select_option: "选择下拉选项",
  press_key: "发送按键",
  drag_element: "拖拽元素",
  capture_page: "截取网页",
  inspect_network: "查看资源加载记录",
  read_page: "读取网页内容",
  inspect_page: "检查页面元素",
  scroll_page: "滚动页面",
  click_element: "点击元素",
  fill_element: "填写元素"
}
let channel
let current
let activeTab
let catalog
let connected = false
let threadId = ""
let run
let picking = false
let selected = []
let messagePage = 0
let scopeRevision = 0
let historyRevision = 0
const previousThreads = new Map()
const stored = await chrome.storage.local.get("modelChoice")

function notify(text = "") {
  ui.notice.textContent = text
  ui.notice.hidden = !text
}

function request(method, params = {}, id = crypto.randomUUID()) {
  return new Promise((resolve, reject) => {
    if (!channel) return reject(new Error("浏览器扩展连接中，请稍候"))
    pending.set(id, { resolve, reject })
    try {
      channel.postMessage({
        id,
        method,
        params: { windowId, bindingId: current?.id, ...params }
      })
    } catch (error) {
      pending.delete(id)
      reject(error)
    }
  })
}

function connect() {
  channel = chrome.runtime.connect({ name: "browser-guide" })
  channel.onMessage.addListener((message) => {
    if (message.type === "response") {
      const entry = pending.get(message.id)
      pending.delete(message.id)
      if (message.error) entry?.reject(new Error(message.error))
      else entry?.resolve(message.data)
    } else if (message.type === "connection") {
      connected = message.connected
      ui.connection.dataset.connected = String(connected)
      ui.connection.textContent = connected
        ? "已连接 AI-Manager"
        : "等待 AI-Manager 连接"
      if (message.catalog) {
        catalog = message.catalog
        updateProviders()
        void refreshScope(true).catch((error) => notify(error.message))
      }
      updateControls()
    } else if (
      message.type === "scope" &&
      (!activeTab || message.tabId === activeTab)
    ) {
      void refreshScope().catch((error) => notify(error.message))
    } else if (message.type === "event" && run?.id === message.runId) {
      const event = message.event
      if (event.type === "thread") {
        run.threadId = event.threadId
        previousThreads.set(run.hostname, run.threadId)
        if (
          current?.hostname === run.hostname &&
          run.revision === historyRevision
        )
          threadId = run.threadId
      }
      if (event.type === "text-delta") {
        run.text += event.text
        if (run.output.isConnected) {
          run.output.textContent = run.text
          scrollToBottom()
        }
      }
      if (event.name) ui.progress.textContent = toolLabels[event.name] || ""
    } else if (message.type === "approval") {
      showApproval(message)
    } else if (message.type === "approval-end") {
      approvals.get(message.id)?.remove()
      approvals.delete(message.id)
      ui.approval.hidden = !approvals.size
    }
  })
  channel.onDisconnect.addListener(() => {
    void chrome.runtime.lastError
    channel = null
    connected = false
    ui.connection.dataset.connected = "false"
    ui.connection.textContent = "正在重新连接"
    for (const entry of pending.values())
      entry.reject(new Error("与扩展后台的连接已断开"))
    pending.clear()
    approvals.clear()
    ui.approval.replaceChildren()
    ui.approval.hidden = true
    updateControls()
    setTimeout(connect, 1200)
  })
  void refreshScope().catch((error) => notify(error.message))
}

function updateProviders() {
  const existing = ui.provider.value || stored.modelChoice?.provider
  const providers = (catalog.providers ?? []).filter(
    (item) => item.enabled !== false && item.enabled !== 0
  )
  const fallback = (catalog.runtimeModels ?? []).filter((model) =>
    providers.some(
      (provider) => provider.id === model.providerId && provider.cli === "codex"
    )
  )
  const groups = providers.map((provider) => ({
    id: provider.id,
    label: provider.name,
    models: [
      provider.runtimeConfig?.mainModel,
      ...(catalog.runtimeModels ?? [])
        .filter((model) => model.providerId === provider.id)
        .map((model) => model.name || model.id)
    ]
  }))
  ;(catalog.codexAccounts ?? [])
    .filter((account) => !account.disabled)
    .forEach((account, index) =>
      groups.push({
        id: `account:${account.id}`,
        label: `Codex 官方账号 ${index + 1}`,
        models:
          account.modelNames ?? fallback.map((model) => model.name || model.id)
      })
    )
  const options = groups.map((group) => {
    const option = new Option(group.label || group.id, group.id)
    option.models = [...new Set(group.models.filter(Boolean))]
    return option
  })
  ui.provider.replaceChildren(...options)
  if (options.some((option) => option.value === existing))
    ui.provider.value = existing
  updateModels()
}

function updateModels() {
  const previous = ui.model.value || stored.modelChoice?.model
  const models = ui.provider.selectedOptions[0]?.models || []
  ui.model.replaceChildren(...models.map((model) => new Option(model, model)))
  if (models.includes(previous)) ui.model.value = previous
  updateControls()
}

function updateControls() {
  ui.provider.disabled = !connected || !ui.provider.length || Boolean(run)
  ui.model.disabled = !connected || !ui.model.length || Boolean(run)
  ui.submit.disabled =
    !connected || !current || !ui.model.value || Boolean(run) || picking
  ui.stop.hidden = !run
  ui.pick.disabled = !current || Boolean(run)
  ui.pick.textContent = picking ? "取消点选" : "点选元素"
  ui.revoke.hidden = !current
  ui.threads.disabled = !current || !connected
  ui["new-thread"].disabled = ui.threads.disabled
  ui["delete-thread"].disabled =
    ui.threads.disabled || !threadId || run?.threadId === threadId
}

async function refreshScope(force = false) {
  const revision = ++scopeRevision
  const result = await request("scope")
  if (revision !== scopeRevision) return
  const page = result.page
  activeTab = result.tabId
  if (!force && page?.id === current?.id) return
  const previous = current
  current = page
  if (previous?.id !== page?.id) {
    if (picking) void request("cancel-pick").catch(() => {})
    selected = []
    renderElements()
  }
  ui.hostname.textContent = page?.hostname ?? "未授权网页"
  ui["page-title"].textContent =
    page?.title || (page ? page.url : "请在目标页点击扩展图标")
  ui["page-title"].title = page?.url || ""
  updateControls()
  if (previous?.hostname !== page?.hostname || force) {
    threadId = page ? previousThreads.get(page.hostname) || "" : ""
    if (run?.hostname === page?.hostname && run.revision === historyRevision)
      return
    ui.messages.replaceChildren()
    ui.older.hidden = true
    ui.threads.replaceChildren(new Option("新会话", ""))
    if (page && connected) await loadThreads(true)
  }
}

async function loadThreads(loadHistory) {
  const page = current
  if (!page || !connected) return
  const data = await request("threads")
  if (current?.hostname !== page.hostname) return
  const threads = data.threads || []
  const options = [
    new Option("新会话", ""),
    ...threads.map((item) => new Option(item.title || "新对话", item.id))
  ]
  if (data.hasMore) options.push(new Option("加载更多会话…", "more"))
  ui.threads.replaceChildren(...options)
  ui.threads.dataset.page = "0"
  if (threadId && !threads.some((item) => item.id === threadId)) threadId = ""
  if (!threadId && !previousThreads.has(page.hostname))
    threadId = threads[0]?.id || ""
  ui.threads.value = threadId
  updateControls()
  if (loadHistory) await openThread(threadId)
}

function addMessage(role, text, parent = ui.messages) {
  const note = document.createElement("div")
  note.className = "message"
  note.dataset.role = role
  note.textContent = text
  parent.append(note)
  return note
}

async function openThread(id, older = false) {
  const revision = ++historyRevision
  threadId = id
  if (current) previousThreads.set(current.hostname, id)
  if (!older) {
    messagePage = 0
    ui.older.hidden = true
    ui.messages.replaceChildren()
  }
  updateControls()
  if (!id) return
  const page = older ? messagePage + 1 : 0
  const data = await request("messages", { threadId: id, page })
  if (revision !== historyRevision) return
  messagePage = page
  const history = document.createDocumentFragment()
  for (const message of data.messages ?? []) {
    if (!["user", "assistant"].includes(message.role)) continue
    const text =
      message.content?.parts
        ?.filter((part) => part.type === "text")
        .map((part) => part.text)
        .join("") ||
      message.content?.content ||
      (typeof message.content === "string" ? message.content : "") ||
      message.error ||
      ""
    if (typeof text === "string" && text)
      addMessage(
        message.role,
        text.split("\n\n[本轮用户点选的元素引用]")[0],
        history
      )
  }
  ui.messages.prepend(history)
  ui.older.hidden = !data.hasMore
  if (!older) scrollToBottom()
}

function scrollToBottom() {
  ui.chat.scrollTop = ui.chat.scrollHeight
}

function renderElements() {
  ui.elements.replaceChildren(
    ...selected.map((element) => {
      const button = document.createElement("button")
      button.type = "button"
      button.textContent = `${element.label || `<${element.tag}>`} ×`
      button.title = "移除此元素"
      button.onclick = () => {
        selected = selected.filter(
          (item) => item.elementId !== element.elementId
        )
        renderElements()
      }
      return button
    })
  )
}

function showApproval(message) {
  const item = document.createElement("div")
  const description = document.createElement("p")
  description.textContent = `${toolLabels[message.method]} · ${message.info.label || message.info.tag}\n${message.url}${message.text ? `\n填写：${message.text}` : ""}`
  item.append(description)
  for (const [label, approved] of [
    ["执行", true],
    ["取消", false]
  ]) {
    const button = document.createElement("button")
    button.type = "button"
    button.textContent = label
    button.onclick = () => {
      for (const control of item.querySelectorAll("button"))
        control.disabled = true
      void request("approve", { id: message.id, approved }).catch((error) =>
        notify(error.message)
      )
    }
    item.append(button)
  }
  approvals.set(message.id, item)
  ui.approval.append(item)
  ui.approval.hidden = false
}

ui.pick.onclick = async () => {
  try {
    if (picking) return await request("cancel-pick")
    if (selected.length >= 8) return notify("同时最多点选 8 个元素")
    const bindingId = current?.id
    picking = true
    notify("移动鼠标预览元素，点击选取，Esc 取消。")
    updateControls()
    const selection = await request("pick")
    if (selection && current?.id === bindingId) {
      selected.push(selection)
      renderElements()
      ui.prompt.focus()
    }
    notify()
  } catch (error) {
    notify(error.message)
  } finally {
    picking = false
    updateControls()
  }
}
ui.revoke.onclick = () =>
  void request("revoke").catch((error) => notify(error.message))
ui.provider.onchange = updateModels
ui.threads.onchange = async () => {
  try {
    if (ui.threads.value !== "more") return await openThread(ui.threads.value)
    const morePage = Number(ui.threads.dataset.page) + 1
    const hostname = current?.hostname
    ui.threads.value = threadId
    const data = await request("threads", { page: morePage })
    if (current?.hostname !== hostname) return
    ui.threads.querySelector('option[value="more"]')?.remove()
    for (const item of data.threads ?? [])
      ui.threads.add(new Option(item.title || "新对话", item.id))
    if (data.hasMore) ui.threads.add(new Option("加载更多会话…", "more"))
    ui.threads.dataset.page = String(morePage)
  } catch (error) {
    notify(error.message)
  }
}
ui["new-thread"].onclick = () => {
  ui.threads.value = ""
  void openThread("").catch((error) => notify(error.message))
}
ui["delete-thread"].onclick = async () => {
  if (!threadId || !confirm("删除当前站点会话及其消息？")) return
  try {
    await request("delete-thread", { threadId })
    await openThread("")
    await loadThreads(false)
  } catch (error) {
    notify(error.message)
  }
}
ui.older.onclick = () =>
  void openThread(threadId, true).catch((error) => notify(error.message))
ui.stop.onclick = () =>
  void request("cancel", { runId: run?.id }).catch((error) =>
    notify(error.message)
  )
ui.compose.onsubmit = async (event) => {
  event.preventDefault()
  const message = ui.prompt.value.trim()
  if (!message || ui.submit.disabled) return
  const id = crypto.randomUUID()
  const targetId = ui.provider.value
  const model = ui.model.value
  const attachments = selected.map((item) => item.elementId)
  const turn = {
    id,
    hostname: current.hostname,
    threadId,
    revision: historyRevision,
    text: "",
    output: null
  }
  run = turn
  notify()
  void chrome.storage.local.set({ modelChoice: { provider: targetId, model } })
  addMessage("user", message)
  turn.output = addMessage("assistant", "正在思考…")
  ui.prompt.value = ""
  ui.progress.textContent = "等待回复"
  scrollToBottom()
  updateControls()
  try {
    const result = await request(
      "send",
      {
        threadId: threadId || null,
        message,
        targetId,
        model,
        skill: ui.skill.value,
        elements: attachments
      },
      id
    )
    turn.output.textContent = result.cancelled
      ? turn.text || "已停止"
      : result.text || turn.text
    if (turn.revision === historyRevision) {
      selected = []
      renderElements()
    }
  } catch (error) {
    turn.output.textContent = turn.text || "本轮未完成"
    notify(error.message)
    if (turn.revision === historyRevision && !ui.prompt.value)
      ui.prompt.value = message
  } finally {
    run = null
    ui.progress.textContent = ""
    updateControls()
    if (
      current?.hostname === turn.hostname &&
      turn.revision === historyRevision
    )
      void loadThreads(false).catch((error) => notify(error.message))
  }
}
chrome.tabs.onActivated.addListener((info) => {
  if (info.windowId === windowId)
    void refreshScope().catch((error) => notify(error.message))
})
connect()
