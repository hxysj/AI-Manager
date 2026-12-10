import {
  assistantModelGroups,
  assistantModelSwitch,
  reasoningEffortLabels,
  renderMarkdown
} from "./markdown.js"

const ui = Object.fromEntries(
  [...document.querySelectorAll("[id]")].map((element) => [element.id, element])
)
// 每个侧栏实例只展示它所属的标签页。
const tabId = Number(new URLSearchParams(location.search).get("tabId"))
const pending = new Map()
const approvals = new Map()
const desktopUnavailable =
  "无法连接 AI-Manager，请确认桌面应用和 SIMO 服务已启动。"
const toolLabels = {
  load_browser_skill: "加载网页技能",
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
  inspect_network: "查看网页网络请求",
  execute_page_script: "执行页面 JavaScript",
  read_page: "读取网页内容",
  read_fields: "读取网页字段",
  read_table: "读取网页表格",
  read_action_receipts: "查看网页操作记录",
  reconcile_action: "核对待确认操作",
  browser_plan: "顺序执行网页步骤",
  upload_files: "将所选文件放入网页",
  download_file: "下载网页文件",
  download_status: "检查下载进度",
  inspect_page: "检查页面元素",
  scroll_page: "滚动页面",
  click_element: "点击元素",
  fill_element: "填写元素"
}
let channel
let current
let catalog
let connected = false
let threadId = ""
let threads = []
let threadPage = 0
let moreThreads = false
let run
let backgroundTurn
let picking = false
let selected = []
let draftImages = []
let addingImages = false
let reasoningRevision = 0
let messagePage = 0
let scopeRevision = 0
let scopePending = false
let historyHostname
let historyRevision = 0
let renderFrame = 0
let followMessages = true
let lastChatTop = 0
let savingExecutionMode = false
let skillMention
let composing = false
let modelGroups = []
let modelProvider = ""
let refreshingModels = false
let modelCatalogTask
let routingMode = ""
const threadKey = `threads-${tabId}`
const previousThreads = new Map(
  (await chrome.storage.session.get(threadKey))[threadKey] || []
)
const stored = await chrome.storage.local.get([
  "modelChoice",
  "modelChoices",
  "autoExecute"
])

function notify(text = "") {
  ui.notice.textContent = text
  ui.notice.hidden = !text
}

// 记住本标签页在每个站点选中的对话。
function rememberThread(hostname, id) {
  if (previousThreads.get(hostname) === id) return
  previousThreads.set(hostname, id)
  void chrome.storage.session
    .set({ [threadKey]: [...previousThreads] })
    .catch((error) => notify(error.message))
}

function request(method, params = {}, id = crypto.randomUUID()) {
  return new Promise((resolve, reject) => {
    if (!channel) return reject(new Error("浏览器扩展连接中，请稍候"))
    pending.set(id, { resolve, reject })
    try {
      channel.postMessage({
        id,
        method,
        params: { bindingId: current?.id, ...params }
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
      const reconnecting = !connected || !catalog
      connected = message.connected
      if (!connected && ui.notice.hidden) notify(desktopUnavailable)
      if (connected && ui.notice.textContent === desktopUnavailable) notify()
      if (message.catalog) {
        catalog = message.catalog
        updateProviders()
        renderSkillTags()
        if (reconnecting)
          void refreshScope(true).catch((error) => notify(error.message))
      }
      updateControls()
    } else if (message.type === "scope" && message.tabId === tabId) {
      void refreshScope().catch((error) => notify(error.message))
    } else if (message.type === "event" && run && run.id === message.runId) {
      const event = message.event
      if (event.type === "thread") {
        run.threadId = event.threadId
        rememberThread(run.hostname, run.threadId)
        if (
          current?.hostname === run.hostname &&
          run.revision === historyRevision
        )
          threadId = run.threadId
      }
      if (event.type === "text-delta") {
        run.text += event.text
        const turn = run
        if (!renderFrame)
          renderFrame = requestAnimationFrame(() => {
            renderFrame = 0
            if (run !== turn || !turn.output.isConnected) return
            if (turn.text.trim()) {
              turn.output.hidden = false
              renderReply(turn.output, turn.text)
            }
            scrollToBottom()
          })
      }
      if (event.type === "model-switch") {
        showModelSwitch(run.question, event.modelSwitch)
        scrollToBottom()
      }
      if (event.type.startsWith("tool-")) {
        updateToolStep(run, event)
        scrollToBottom()
      }
    } else if (message.type === "native-dialog" && run?.id === message.runId) {
      run.trace.title.textContent = message.open
        ? "请在目标网页处理浏览器弹窗"
        : "正在执行"
      scrollToBottom()
    } else if (message.type === "approval") {
      if (run?.id === message.runId) showApproval(run, message)
    } else if (message.type === "approval-end") {
      approvals.get(message.id)?.remove()
      approvals.delete(message.id)
      if (run?.id === message.runId && !approvals.size) {
        run.trace.title.textContent = "正在执行"
        lastChatTop = ui.chat.scrollTop
        scrollToBottom()
      }
    }
  })
  channel.onDisconnect.addListener(() => {
    void chrome.runtime.lastError
    channel = null
    connected = false
    for (const entry of pending.values())
      entry.reject(new Error("与扩展后台的连接已断开"))
    pending.clear()
    for (const item of approvals.values()) item.remove()
    approvals.clear()
    updateControls()
    setTimeout(connect, 1200)
  })
  void refreshScope().catch((error) => notify(error.message))
}

function updateProviders() {
  const groups = assistantModelGroups({ ...catalog, chatMenu: true })
  if (
    catalog.routingMode === routingMode &&
    JSON.stringify(groups) === JSON.stringify(modelGroups)
  )
    return
  const remembered =
    stored.modelChoices?.[catalog.routingMode] || stored.modelChoice
  const sameMode = routingMode === catalog.routingMode
  const existing = (sameMode && ui.provider.value) || remembered?.provider
  const previous = (sameMode && ui.model.value) || remembered?.model
  routingMode = catalog.routingMode
  modelGroups = groups
  const options = groups.map((group) => {
    const option = new Option(group.label, group.value)
    option.models = group.children
      .filter((model) => !model.disabled)
      .map((model) => model.value)
    return option
  })
  ui.provider.replaceChildren(...options)
  if (
    options.some((option) => option.value === existing && option.models.length)
  )
    ui.provider.value = existing
  else
    ui.provider.value =
      options.find((option) => option.models.length)?.value || ""
  updateModels(previous)
  modelProvider = ui.provider.value || groups[0]?.value
  renderModelMenu()
}

function updateModels(previous = ui.model.value) {
  const models = ui.provider.selectedOptions[0]?.models || []
  ui.model.replaceChildren(...models.map((model) => new Option(model, model)))
  if (models.includes(previous)) ui.model.value = previous
  updateModelChoice()
}

function updateModelChoice() {
  const revision = ++reasoningRevision
  const targetId = ui.provider.value
  const model = ui.model.value
  ui.reasoning.replaceChildren(new Option("自动", ""))
  updateControls()
  if (!connected || !targetId || !model) return
  void request("reasoning-options", { targetId, model })
    .then((result) => {
      if (revision !== reasoningRevision) return
      for (const level of result.levels || [])
        ui.reasoning.add(
          new Option(reasoningEffortLabels[level] || level, level)
        )
      const remembered =
        stored.modelChoices?.[routingMode] || stored.modelChoice
      if (
        remembered?.provider === targetId &&
        remembered.model === model &&
        [...ui.reasoning.options].some(
          (option) => option.value === remembered.effort
        )
      )
        ui.reasoning.value = remembered.effort
      updateControls()
    })
    .catch((error) => {
      if (revision === reasoningRevision && connected) notify(error.message)
    })
}

function updateControls() {
  ui.provider.disabled = !connected || !ui.provider.length || Boolean(run)
  ui.model.disabled = !connected || !ui.model.length || Boolean(run)
  ui.submit.disabled =
    !connected ||
    !current ||
    scopePending ||
    !ui.model.value ||
    Boolean(run) ||
    refreshingModels ||
    savingExecutionMode ||
    picking ||
    addingImages ||
    (!ui.prompt.value.trim() && !draftImages.length)
  ui.submit.hidden = Boolean(run)
  ui.stop.hidden = !run
  ui["execution-toggle"].disabled = Boolean(run) || savingExecutionMode
  ui.pick.disabled = !current || scopePending || Boolean(run)
  ui["pick-label"].textContent = picking ? "取消选择" : "选择元素"
  ui.pick.setAttribute("aria-pressed", String(picking || selected.length > 0))
  ui["model-toggle"].disabled = ui.provider.disabled
  ui["model-label"].textContent = ui.model.value || "选择模型"
  ui["model-provider-label"].textContent =
    ui.provider.selectedOptions[0]?.text || ""
  ui["model-toggle"].title =
    [ui.provider.selectedOptions[0]?.text, ui.model.value]
      .filter(Boolean)
      .join(" / ") || "切换模型"
  ui.reasoning.disabled = !connected || ui.reasoning.length < 2 || Boolean(run)
  ui["reasoning-label"].textContent =
    ui.reasoning.selectedOptions[0]?.textContent || "自动"
  ui.attach.disabled = !current || scopePending || Boolean(run) || addingImages
  ui["new-thread"].disabled =
    !current || scopePending || !connected || Boolean(run)
  ui["empty-chat"].hidden =
    ui.messages.childElementCount > 0 || !ui["background-run"].hidden
}

async function refreshScope(force = false) {
  const revision = ++scopeRevision
  scopePending = true
  updateControls()
  const result = await request("scope").catch((error) => ({
    issue: error.message
  }))
  if (revision !== scopeRevision) return
  scopePending = false
  const page = result.page
  const previous = current
  current = page
  if (previous?.id !== page?.id) {
    if (picking) void request("cancel-pick").catch(() => {})
    selected = []
    draftImages = []
    renderElements()
    renderAttachments()
  }
  ui["history-domain"].textContent =
    page?.hostname ?? (result.loading ? "正在读取当前网页" : "当前页不可读取")
  ui.pick.title = page ? "选择元素" : result.issue || "请切换到普通网站"
  if (!page && result.issue) notify(result.issue)
  else if (page && !previous && ui.notice.textContent !== desktopUnavailable)
    notify()
  updateControls()
  if (result.loading) return
  if (historyHostname !== page?.hostname || force) {
    if (run?.hostname === page?.hostname && run?.revision === historyRevision)
      return
    // 切换站点时保留正在运行的消息和确认按钮，侧栏可独立读取新站点历史。
    if (run && run.revision === historyRevision) {
      backgroundTurn = run
      ui["background-domain"].textContent = `${run.hostname} 的任务正在运行`
      ui["background-run"].append(run.question, run.output.closest(".message"))
      ui["background-run"].hidden = false
    } else if (!run && backgroundTurn?.hostname === page?.hostname) {
      clearBackgroundRun()
    }
    historyHostname = page?.hostname
    threadId = page ? previousThreads.get(page.hostname) || "" : ""
    historyRevision++
    ui.messages.replaceChildren()
    ui.older.hidden = true
    threads = []
    threadPage = 0
    moreThreads = false
    renderHistory()
    updateControls()
    if (page && connected) await loadThreads(true)
  }
}

function clearBackgroundRun() {
  if (!backgroundTurn) return
  backgroundTurn.question.remove()
  backgroundTurn.output.closest(".message").remove()
  ui["background-run"].hidden = true
  backgroundTurn = undefined
}

async function loadThreads(loadHistory) {
  const page = current
  const revision = historyRevision
  if (!page || !connected) return
  const data = await request("threads").catch((error) => {
    if (revision === historyRevision && current?.hostname === page.hostname)
      throw error
  })
  if (
    !data ||
    revision !== historyRevision ||
    current?.hostname !== page.hostname
  )
    return
  threads = data.threads || []
  threadPage = 0
  moreThreads = data.hasMore
  renderHistory()
  updateControls()
  if (loadHistory && run?.hostname !== page.hostname) await openThread(threadId)
}

function addMessage(
  role,
  text,
  parent = ui.messages,
  images = [],
  streaming = false,
  timing
) {
  const note = document.createElement("article")
  note.className = "message"
  note.dataset.role = role
  const content = document.createElement("div")
  content.className =
    role === "assistant" ? "message-content markdown" : "message-content"
  const actions = document.createElement("div")
  actions.className = "message-actions"
  if (role === "assistant") {
    // 头像独占左侧一列，过程、正文和消息操作都在右侧对齐。
    const avatar = document.createElement("img")
    avatar.className = "message-avatar"
    avatar.src = "simo-avatar.png"
    avatar.alt = "SIMO"
    avatar.width = 36
    avatar.height = 36
    const column = document.createElement("div")
    column.className = "message-column"
    const answerLabel = document.createElement("div")
    answerLabel.className = "message-answer-label"
    answerLabel.textContent = "最终回答"
    answerLabel.hidden = true
    actions.append(copyButton("复制回复", () => content.markdownText))
    column.append(answerLabel, content, actions)
    note.append(avatar, column)
    actions.hidden = streaming || !text?.trim()
    if (streaming) note.dataset.streaming = "true"
    content.hidden = !text?.trim()
    renderReply(content, text)
  } else {
    if (text?.trim()) actions.append(copyButton("复制消息", () => text))
    note.append(content, actions)
    content.textContent = text
    if (images.length) {
      const gallery = document.createElement("div")
      gallery.className = "attachments"
      for (const image of images) gallery.append(imagePreview(image))
      content.prepend(gallery)
    }
  }
  setMessageTime(actions, timing)
  if (role === "user") actions.hidden = !actions.childElementCount
  parent.append(note)
  ui["empty-chat"].hidden = true
  return content
}

function setMessageTime(actions, { at, durationMs } = {}) {
  if (at == null) return
  const date = new Date(at)
  if (!Number.isFinite(date.getTime())) return
  const time = document.createElement("time")
  time.dateTime = date.toISOString()
  time.textContent = date.toLocaleString("zh-CN", {
    month: "2-digit",
    day: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit"
  })
  time.title = date.toLocaleString("zh-CN")
  actions.prepend(time)
  if (Number.isFinite(durationMs) && durationMs >= 0) {
    const duration = document.createElement("span")
    const seconds = durationMs / 1000
    duration.textContent =
      seconds < 60
        ? `耗时 ${seconds.toFixed(1)} 秒`
        : `耗时 ${Math.floor(seconds / 60)} 分 ${Math.floor(seconds % 60)} 秒`
    time.after(duration)
  }
}

function showModelSwitch(message, change) {
  if (
    !change?.from ||
    !change?.to ||
    message.previousElementSibling?.classList.contains("model-switch")
  )
    return
  const record = document.createElement("div")
  record.className = "model-switch"
  record.setAttribute("role", "status")
  record.textContent = assistantModelSwitch(change, catalog)
  message.before(record)
}

function messageFailure(output, text) {
  const error = document.createElement("div")
  error.className = "message-error"
  error.setAttribute("role", "alert")
  error.textContent = text
  output.after(error)
}

function iconButton(icon, title) {
  const button = document.createElement("button")
  button.type = "button"
  button.className = "icon-button"
  button.title = title
  button.setAttribute("aria-label", title)
  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg")
  svg.setAttribute("class", "icon")
  svg.setAttribute("aria-hidden", "true")
  const use = document.createElementNS(svg.namespaceURI, "use")
  use.setAttribute("href", `#${icon}`)
  svg.append(use)
  button.append(svg)
  return button
}

function copyButton(title, value) {
  const button = iconButton("copy-icon", title)
  button.onclick = async () => {
    try {
      await navigator.clipboard.writeText(value())
      button.title = "已复制"
    } catch (error) {
      notify(error.message)
    }
  }
  return button
}

function renderReply(content, text) {
  if (content.markdownText === text) return
  content.markdownText = text
  const template = document.createElement("template")
  // Markdown 解析器转义原始 HTML，图片改为链接以免自动访问回复中的外部地址。
  template.innerHTML = renderMarkdown(text)
  for (const image of template.content.querySelectorAll("img")) {
    const link = document.createElement("a")
    link.href = image.getAttribute("src") || ""
    link.textContent = image.alt || "查看图片"
    image.replaceWith(link)
  }
  for (const link of template.content.querySelectorAll("a")) {
    const address = link.getAttribute("href") || ""
    if (!/^https?:\/\//i.test(address)) {
      link.replaceWith(document.createTextNode(link.textContent))
      continue
    }
    link.target = "_blank"
    link.rel = "noopener noreferrer"
  }
  for (const pre of template.content.querySelectorAll("pre")) {
    const code = pre.querySelector("code")
    const wrapper = document.createElement("div")
    wrapper.className = "code-block"
    const header = document.createElement("div")
    header.className = "code-heading"
    const label = document.createElement("span")
    label.textContent = code?.className.replace(/^language-/, "") || "代码"
    header.append(
      label,
      copyButton("复制代码", () => code?.textContent || pre.textContent)
    )
    pre.replaceWith(wrapper)
    wrapper.append(header, pre)
  }
  for (const table of template.content.querySelectorAll("table")) {
    const wrapper = document.createElement("div")
    wrapper.className = "table-wrap"
    table.replaceWith(wrapper)
    wrapper.append(table)
  }
  content.replaceChildren(template.content)
}

// 执行记录与本轮回复放在一起，工具调用 ID 用于定位确认和结果。
function startTrace(output) {
  const trace = document.createElement("details")
  trace.className = "run-trace"
  const toggle = document.createElement("summary")
  toggle.className = "trace-toggle"
  const heading = document.createElement("span")
  heading.className = "trace-heading"
  const title = document.createElement("span")
  title.className = "trace-title"
  title.textContent = "正在思考"
  title.dataset.pending = "true"
  const count = document.createElement("span")
  count.className = "trace-count"
  count.hidden = true
  heading.append(title, count)
  const control = document.createElement("span")
  control.className = "trace-control"
  const action = document.createElement("span")
  action.textContent = "展开"
  const chevron = iconButton("chevron", "展开执行过程").firstElementChild
  control.append(action, chevron)
  toggle.append(heading, control)
  toggle.setAttribute("aria-expanded", "false")
  trace.addEventListener("toggle", () => {
    toggle.setAttribute("aria-expanded", String(trace.open))
    action.textContent = trace.open ? "收起" : "展开"
  })
  const steps = document.createElement("ol")
  steps.className = "trace-steps"
  trace.append(toggle, steps)
  output.parentElement.prepend(trace)
  return { element: trace, title, count, steps, tools: new Map() }
}

function traceEntry(trace) {
  const entry = document.createElement("li")
  entry.className = "trace-entry"
  const marker = document.createElement("span")
  marker.className = "trace-marker"
  marker.textContent = String(trace.steps.childElementCount + 1).padStart(
    2,
    "0"
  )
  marker.setAttribute("aria-hidden", "true")
  const content = document.createElement("div")
  content.className = "trace-entry-content"
  entry.append(marker, content)
  trace.steps.append(entry)
  return content
}

function traceNote(trace, text) {
  const content = traceEntry(trace)
  const label = document.createElement("span")
  label.className = "trace-note-label"
  label.textContent = "执行说明"
  const body = document.createElement("div")
  body.className = "trace-note markdown"
  renderReply(body, text)
  content.append(label, body)
}

function traceSection(step, label, value, collapsible = false) {
  if (value == null || value === "") return
  const details = document.createElement(collapsible ? "details" : "div")
  details.className = "trace-data"
  const title = document.createElement(collapsible ? "summary" : "div")
  title.className = "trace-data-label"
  title.textContent = label
  const body = document.createElement("pre")
  body.textContent =
    typeof value === "string" ? value : JSON.stringify(value, null, 2)
  details.append(title, body)
  step.append(details)
}

function traceStep(trace, id, name) {
  let step = trace.tools.get(id)
  if (step) return step
  const content = traceEntry(trace)
  const row = document.createElement("details")
  row.className = "trace-step"
  row.dataset.state = "pending"
  const header = document.createElement("summary")
  header.className = "trace-step-heading"
  header.setAttribute("aria-expanded", "false")
  row.addEventListener("toggle", () =>
    header.setAttribute("aria-expanded", String(row.open))
  )
  const heading = document.createElement("span")
  heading.className = "trace-tool-heading"
  const title = document.createElement("span")
  title.className = "trace-tool-title"
  title.textContent = toolLabels[name] || name
  const detail = document.createElement("span")
  detail.className = "trace-tool-detail ellipsis"
  detail.textContent = name
  detail.title = name
  heading.append(title, detail)
  const state = document.createElement("small")
  state.textContent = "执行中"
  const chevron = iconButton("chevron", "展开工具详情").firstElementChild
  chevron.classList.add("trace-chevron")
  header.append(heading, state, chevron)
  const body = document.createElement("div")
  body.className = "trace-step-body"
  row.append(header, body)
  content.append(row)
  step = { row, state, body, detail }
  trace.tools.set(id, step)
  trace.count.hidden = false
  trace.count.textContent = `${trace.tools.size} 次调用`
  return step
}

function updateToolStep(turn, event) {
  if (event.type === "tool-start" && turn.text.trim()) {
    // 工具调用前的文字归入执行过程，后续回复继续显示在对话中。
    traceNote(turn.trace, turn.text)
    turn.text = ""
    turn.output.hidden = true
  }
  const step = traceStep(turn.trace, event.id, event.name)
  if (event.type === "tool-verification") {
    step.state.textContent = "正在复查"
    if (!approvals.size) turn.trace.title.textContent = "正在复查页面"
    return
  }
  if (event.type === "tool-start") {
    traceSection(step.body, "调用参数", event.input, true)
    const input = event.input || {}
    const detail =
      input.query || input.url || input.ref || input.elementId || input.id
    if (typeof detail === "string") {
      step.detail.textContent = detail
      step.detail.title = detail
    }
    if (!approvals.size) turn.trace.title.textContent = "正在执行"
    return
  }
  const failed = event.type === "tool-error"
  step.row.dataset.state = failed ? "error" : "done"
  step.state.textContent = failed ? "执行失败" : "已返回"
  const verification = event.output?.verification
  if (verification) {
    const statuses = {
      matched: "已复查 · 与目标一致",
      changed: "已复查 · 发现页面变化",
      unchanged: "已复查 · 暂无可见变化",
      closed: "已确认关闭",
      unverified: "结果待确认",
      stopped: "复查已停止"
    }
    step.state.textContent =
      statuses[verification.status] || step.state.textContent
    const note = document.createElement("div")
    note.className = "trace-note"
    note.textContent = [
      verification.page?.title,
      verification.changes?.join("、"),
      verification.issue
    ]
      .filter(Boolean)
      .join(" · ")
    if (note.textContent) step.body.append(note)
  }
  if (event.output?.actionReceipt?.state === "unknown") {
    step.state.textContent = "操作结果待核对"
    turn.trace.title.textContent = "操作结果待核对"
  }
  if (!step.resultShown || failed) {
    traceSection(
      step.body,
      failed ? "错误信息" : "获取结果",
      failed ? event.error : event.output
    )
    step.resultShown = true
  }
  if (!approvals.size)
    turn.trace.title.textContent = [...turn.trace.tools.values()].some(
      (item) => item.row.dataset.state === "pending"
    )
      ? "正在执行"
      : "正在整理结果"
}

function finishReply(turn, status, finalText = "", timing) {
  const hasFinal = Boolean(finalText.trim())
  if (!hasFinal && turn.text.trim()) traceNote(turn.trace, turn.text)
  turn.output.hidden = !hasFinal
  if (hasFinal) renderReply(turn.output, finalText)
  const message = turn.output.closest(".message")
  delete message.dataset.streaming
  const actions = message.querySelector(".message-actions")
  if (hasFinal && status === "done") {
    const now = Date.now()
    setMessageTime(
      actions,
      timing || { at: now, durationMs: now - turn.sentAt }
    )
    actions.hidden = false
  }
  turn.trace.title.textContent =
    status === "done"
      ? turn.trace.steps.childElementCount
        ? "执行过程"
        : "已完成"
      : status === "stopped"
        ? "已停止"
        : "本轮未完成"
  turn.trace.title.dataset.pending = "false"
  turn.trace.element.dataset.status = status
  for (const step of turn.trace.tools.values()) {
    if (step.row.dataset.state !== "pending") continue
    step.row.dataset.state = "error"
    step.state.textContent = "未完成"
  }
  if (hasFinal && status === "done") {
    turn.trace.element.hidden = !turn.trace.steps.childElementCount
    message.querySelector(".message-answer-label").hidden =
      !turn.trace.steps.childElementCount
  }
}

async function openThread(id, older = false) {
  const revision = ++historyRevision
  threadId = id
  if (current) rememberThread(current.hostname, id)
  if (!older) {
    messagePage = 0
    ui.older.hidden = true
    ui.messages.replaceChildren()
  }
  updateControls()
  if (!older) renderHistory()
  if (!id) return
  const page = older ? messagePage + 1 : 0
  const data = await request("messages", { threadId: id, page })
  if (revision !== historyRevision) return
  messagePage = page
  const history = document.createDocumentFragment()
  for (const message of data.messages ?? []) {
    if (!["user", "assistant"].includes(message.role)) continue
    const parts = message.content?.parts || []
    const images = parts.flatMap((part) => {
      if (
        part.type !== "file" ||
        typeof part.data !== "string" ||
        !/^image\/(?:png|jpeg|webp|gif)$/.test(part.mimeType)
      )
        return []
      const dataUrl = part.data.startsWith("data:")
        ? part.data
        : `data:${part.mimeType};base64,${part.data}`
      if (!/^data:image\/(?:png|jpeg|webp|gif);base64,/.test(dataUrl)) return []
      return [{ name: part.filename || "图片", dataUrl }]
    })
    const text =
      message.content?.parts
        ?.filter((part) => part.type === "text")
        .map((part) => part.text)
        .join("") ||
      message.content?.content ||
      (typeof message.content === "string" ? message.content : "") ||
      message.error ||
      ""
    const calls = parts.flatMap((part) =>
      part.toolInvocation ? [part.toolInvocation] : []
    )
    const finalText = message.error
      ? ""
      : calls.length && message.role === "assistant"
        ? parts
            .slice(parts.findLastIndex((part) => part.toolInvocation) + 1)
            .filter((part) => part.type === "text")
            .map((part) => part.text)
            .join("")
        : text
    if ((typeof text === "string" && text) || images.length || calls.length) {
      const metadata = message.content?.metadata
      const output = addMessage(
        message.role,
        (typeof finalText === "string" ? finalText : "").split(
          "\n\n[本轮用户点选的元素引用]"
        )[0],
        history,
        images,
        false,
        message.role === "user"
          ? { at: metadata?.sentAt ?? message.createdAt }
          : metadata?.replyTiming || { at: message.createdAt }
      )
      if (message.content?.metadata?.modelSwitch)
        showModelSwitch(
          output.closest(".message"),
          message.content.metadata.modelSwitch
        )
      if (message.role === "assistant" && message.error)
        messageFailure(output, message.error)
      if (message.role === "assistant" && (calls.length || message.error)) {
        const trace = startTrace(output)
        trace.title.textContent = message.error
          ? "本轮未完成 · 已保留过程"
          : "执行过程"
        trace.title.dataset.pending = "false"
        trace.element.dataset.status = message.error ? "error" : "done"
        trace.element.open = false
        output
          .closest(".message")
          .querySelector(".message-answer-label").hidden = !finalText.trim()
        const processParts = message.error
          ? parts
          : parts.slice(
              0,
              parts.findLastIndex((part) => part.toolInvocation) + 1
            )
        for (const part of processParts) {
          if (part.type === "text" && part.text) {
            traceNote(trace, part.text)
          }
          const call = part.toolInvocation
          if (!call) continue
          const step = traceStep(trace, call.toolCallId, call.toolName)
          const result = call.result
          const failed = call.state === "error" || Boolean(result?.error)
          step.row.dataset.state = failed ? "error" : "done"
          step.state.textContent = failed
            ? "执行失败"
            : result == null
              ? "未返回"
              : "已返回"
          traceSection(step.body, "调用参数", call.args, true)
          traceSection(
            step.body,
            failed ? "错误信息" : "获取结果",
            result?.mediaType && result?.data
              ? { url: result.url, mediaType: result.mediaType }
              : result
          )
        }
      }
    }
  }
  ui.messages.prepend(history)
  ui.older.hidden = !data.hasMore
  if (!older) scrollToBottom(true)
}

// 用户离开对话末尾后暂停跟随，滚回末尾时恢复。
ui.chat.addEventListener("scroll", () => {
  const { scrollTop, scrollHeight, clientHeight } = ui.chat
  if (scrollTop === lastChatTop) return
  followMessages = scrollHeight - clientHeight - scrollTop <= 2
  lastChatTop = scrollTop
})

function scrollToBottom(force = false) {
  if (approvals.size || (!force && !followMessages)) return
  followMessages = true
  ui.chat.scrollTop = ui.chat.scrollHeight
  lastChatTop = ui.chat.scrollTop
}

function renderElements() {
  ui.elements.replaceChildren(
    ...selected.map((element) => {
      const button = document.createElement("button")
      button.type = "button"
      button.className = "element-chip ellipsis"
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
  updateControls()
}

function imagePreview(image) {
  const preview = document.createElement("img")
  preview.src = image.dataUrl
  preview.alt = image.name
  preview.className = "attachment-preview"
  return preview
}

function renderAttachments() {
  ui.attachments.replaceChildren(
    ...draftImages.map((image) => {
      const tile = document.createElement("div")
      tile.className = "attachment-tile"
      const remove = iconButton("cross", `移除 ${image.name}`)
      remove.onclick = () => {
        draftImages = draftImages.filter((item) => item.id !== image.id)
        renderAttachments()
      }
      tile.append(imagePreview(image), remove)
      return tile
    })
  )
  updateControls()
}

async function attachImages(files) {
  if (!current || run || addingImages || !files.length) return
  const bindingId = current.id
  const room = 3 - draftImages.length
  if (!room) return notify("每条消息最多添加 3 张图片")
  addingImages = true
  notify()
  updateControls()
  const failed = []
  try {
    for (const file of files.slice(0, room)) {
      let bitmap
      try {
        if (
          !/^image\/(?:png|jpeg|gif|webp|bmp|avif)$/.test(file.type) ||
          file.size > 15 * 1024 * 1024
        )
          throw new Error("不支持的图片格式或文件超过 15 MB")
        bitmap = await createImageBitmap(file)
        const canvas = document.createElement("canvas")
        const context = canvas.getContext("2d", { alpha: false })
        const maxSize = Math.max(bitmap.width, bitmap.height)
        let dataUrl = ""
        // 浏览器原生消息帧限制为 256 KiB，为正文和附件一起预留空间。
        for (const dimension of [900, 660, 480, 320]) {
          const scale = Math.min(1, dimension / maxSize)
          canvas.width = Math.max(1, Math.round(bitmap.width * scale))
          canvas.height = Math.max(1, Math.round(bitmap.height * scale))
          context.fillStyle = "#fff"
          context.fillRect(0, 0, canvas.width, canvas.height)
          context.drawImage(bitmap, 0, 0, canvas.width, canvas.height)
          dataUrl = canvas.toDataURL("image/jpeg", 0.7)
          if (dataUrl.length <= 56_000) break
        }
        if (dataUrl.length > 56_000) throw new Error("压缩后的图片仍然过大")
        if (current?.id !== bindingId) return
        draftImages.push({
          id: crypto.randomUUID(),
          name: file.name.slice(0, 160) || "图片",
          dataUrl
        })
      } catch (error) {
        failed.push(`${file.name || "图片"} ${error.message}`)
      } finally {
        bitmap?.close()
      }
    }
    if (files.length > room) failed.push("每条消息最多添加 3 张图片")
    notify(failed.join("\n"))
  } finally {
    addingImages = false
    renderAttachments()
  }
}

function showHistory(open) {
  ui["history-layer"].hidden = !open
  ui["history-toggle"].setAttribute("aria-expanded", String(open))
  if (open) {
    renderHistory()
    ui["history-close"].focus()
  } else {
    ui["history-toggle"].focus()
  }
}

function renderHistory() {
  const list = ui["history-list"]
  list.replaceChildren()
  if (!threads.length) {
    const empty = document.createElement("p")
    empty.className = "history-empty"
    empty.textContent = "当前站点暂无对话"
    list.append(empty)
  }
  for (const item of threads) {
    const row = document.createElement("div")
    row.className = "history-row"
    row.classList.toggle("active", item.id === threadId)
    const select = document.createElement("button")
    select.type = "button"
    select.className = "history-select"
    const title = document.createElement("div")
    title.className = "ellipsis"
    title.textContent = item.title || "新对话"
    const timestamp = new Date(item.updatedAt)
    select.append(title)
    if (Number.isFinite(timestamp.valueOf())) {
      const date = document.createElement("small")
      date.textContent = timestamp.toLocaleString("zh-CN", {
        month: "short",
        day: "numeric",
        hour: "2-digit",
        minute: "2-digit"
      })
      select.append(date)
    }
    select.onclick = () => {
      if (run) {
        notify("当前回复还在进行，请等待完成或先停止")
        showHistory(false)
        return
      }
      showHistory(false)
      void openThread(item.id).catch((error) => notify(error.message))
    }
    const remove = iconButton("trash-icon", `删除对话 ${title.textContent}`)
    remove.disabled = run?.threadId === item.id
    remove.onclick = () => void deleteThread(item.id)
    row.append(select, remove)
    list.append(row)
  }
  if (!moreThreads) return
  const more = document.createElement("button")
  more.className = "quiet-button"
  more.type = "button"
  more.textContent = "加载更多会话"
  more.onclick = async () => {
    more.disabled = true
    const hostname = current?.hostname
    try {
      const data = await request("threads", { page: threadPage + 1 })
      if (current?.hostname !== hostname) return
      threadPage++
      threads.push(...(data.threads || []))
      moreThreads = data.hasMore
      renderHistory()
    } catch (error) {
      notify(error.message)
      more.disabled = false
    }
  }
  list.append(more)
}

function showApproval(turn, message) {
  const id = message.toolCallId || message.id
  const step = traceStep(turn.trace, id, message.method)
  step.state.textContent = "等待确认"
  const item = document.createElement("div")
  item.className = "trace-approval"
  const context = document.createElement("dl")
  const valueLabels = {
    execute_page_script: "脚本",
    fill_element: "填写",
    press_key: "按键",
    select_option: "选项",
    drag_element: "拖到"
  }
  for (const [label, value] of [
    ["目标", message.info.label || message.info.tag],
    ["页面", message.url],
    [valueLabels[message.method], message.text]
  ]) {
    if (!label || !value) continue
    const term = document.createElement("dt")
    term.textContent = label
    const description = document.createElement("dd")
    description.textContent = value
    context.append(term, description)
  }
  const actions = document.createElement("div")
  actions.className = "trace-approval-actions"
  for (const [label, approved] of [
    ["取消", false],
    ["执行", true]
  ]) {
    const button = document.createElement("button")
    button.type = "button"
    button.textContent = label
    button.onclick = async () => {
      step.state.textContent = approved ? "执行并检查结果" : "正在取消"
      for (const control of actions.children) control.disabled = true
      try {
        await request("approve", { id: message.id, approved })
      } catch (error) {
        if (item.isConnected) {
          step.state.textContent = "等待确认"
          for (const control of actions.children) control.disabled = false
        }
        notify(error.message)
      }
    }
    actions.append(button)
  }
  item.append(context, actions)
  approvals.set(message.id, item)
  step.body.prepend(item)
  step.row.open = true
  turn.trace.title.textContent = "等待执行确认"
  turn.trace.element.open = true
  // 定位到确认按钮，长执行记录和后续的流式文字不会把按钮挤出视野。
  if (!ui["history-layer"].hidden) showHistory(false)
  showModels(false)
  showExecutionMenu(false)
  closeSkillMention()
  actions.scrollIntoView({ block: "nearest" })
  lastChatTop = ui.chat.scrollTop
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
ui.provider.onchange = () => updateModels()
ui.model.onchange = () => {
  updateModelChoice()
  showModels(false)
}
ui.reasoning.onchange = updateControls
ui.attach.onclick = () => ui.files.click()
ui.files.onchange = () => {
  void attachImages([...ui.files.files])
  ui.files.value = ""
}
ui.prompt.onpaste = (event) => {
  const files = [...event.clipboardData.files].filter((file) =>
    file.type.startsWith("image/")
  )
  if (files.length) void attachImages(files)
}
ui["history-toggle"].onclick = () => showHistory(ui["history-layer"].hidden)
ui["history-backdrop"].onclick = ui["history-close"].onclick = () =>
  showHistory(false)
ui["close-panel"].onclick = () => {
  if (chrome.sidePanel?.close) {
    void chrome.sidePanel
      .close({ tabId })
      .catch((error) => notify(error.message))
  } else {
    window.close()
  }
}
function showModels(open) {
  ui["model-menu"].hidden = !open
  ui["model-toggle"].setAttribute("aria-expanded", String(open))
  if (open) {
    modelProvider = ui.provider.value || modelGroups[0]?.value
    ui["model-search"].value = ""
    renderModelMenu()
    void refreshModelCatalog().catch((error) => notify(error.message))
  }
}

// 从已保存的执行模式更新入口和菜单的选中状态。
function renderExecutionMode() {
  const auto = stored.autoExecute === true
  const selected = ui[auto ? "execution-auto" : "execution-manual"]
  ui["execution-toggle"].dataset.auto = String(auto)
  ui["execution-label"].textContent =
    selected.querySelector(".execution-title").textContent
  ui["execution-icon"].setAttribute("href", auto ? "#bolt" : "#shield")
  ui["execution-manual"].setAttribute("aria-pressed", String(!auto))
  ui["execution-auto"].setAttribute("aria-pressed", String(auto))
}

function showExecutionMenu(open) {
  ui["execution-menu"].hidden = !open
  ui["execution-toggle"].setAttribute("aria-expanded", String(open))
  if (open) {
    showModels(false)
    closeSkillMention()
    ui["execution-menu"].querySelector('[aria-pressed="true"]').focus()
  }
}

renderExecutionMode()
// 同步同一 Chrome 配置下其他侧栏保存的执行模式。
chrome.storage.onChanged.addListener((changes, area) => {
  if (area !== "local" || !changes.autoExecute) return
  stored.autoExecute = changes.autoExecute.newValue
  renderExecutionMode()
})
ui["execution-toggle"].onclick = () =>
  showExecutionMenu(ui["execution-menu"].hidden)
for (const [id, autoExecute] of [
  ["execution-manual", false],
  ["execution-auto", true]
]) {
  ui[id].onclick = async () => {
    if (run || savingExecutionMode) return
    ui["execution-toggle"].focus()
    showExecutionMenu(false)
    savingExecutionMode = true
    updateControls()
    try {
      await chrome.storage.local.set({ autoExecute })
    } catch (error) {
      notify(error.message)
    } finally {
      savingExecutionMode = false
      updateControls()
    }
  }
}

// 打开菜单和发送前重读目录，网关开关切换后不再使用旧 Provider 列表。
function refreshModelCatalog() {
  if (modelCatalogTask) return modelCatalogTask
  refreshingModels = true
  updateControls()
  modelCatalogTask = request("catalog").finally(() => {
    modelCatalogTask = null
    refreshingModels = false
    updateControls()
  })
  return modelCatalogTask
}

function renderModelMenu() {
  ui["model-sources"].replaceChildren(
    ...modelGroups.map((group) => {
      const button = document.createElement("button")
      button.type = "button"
      button.className = "model-option"
      button.dataset.provider = group.value
      button.setAttribute("aria-pressed", String(group.value === modelProvider))
      const label = document.createElement("span")
      label.className = "ellipsis"
      label.textContent = group.label
      button.title = group.label
      const chevron = iconButton("chevron", "查看模型").firstElementChild
      chevron.classList.add("source-chevron")
      button.append(label, chevron)
      button.onpointerenter = button.onclick = () => {
        modelProvider = group.value
        for (const source of ui["model-sources"].children)
          source.setAttribute("aria-pressed", String(source === button))
        renderModelOptions()
      }
      button.onkeydown = (event) => {
        if (event.key === "ArrowRight") ui["model-search"].focus()
      }
      return button
    })
  )
  renderModelOptions()
}

function renderModelOptions() {
  const group = modelGroups.find((item) => item.value === modelProvider)
  const query = ui["model-search"].value.trim().toLowerCase()
  const options = (group?.children || []).filter((model) =>
    model.label.toLowerCase().includes(query)
  )
  ui["model-options"].replaceChildren(
    ...options.map((model) => {
      const button = document.createElement("button")
      button.type = "button"
      button.className = "model-option"
      button.disabled = model.disabled || Boolean(run)
      button.title = model.label
      button.dataset.model = model.value
      const selected =
        ui.provider.value === group.value && ui.model.value === model.value
      button.setAttribute("aria-pressed", String(selected))
      const label = document.createElement("span")
      label.className = "ellipsis"
      label.textContent = model.label
      button.append(label)
      for (const tag of model.tags || []) {
        const badge = document.createElement("span")
        badge.className = "model-tag"
        badge.textContent = tag
        button.append(badge)
      }
      if (selected) {
        const check = document.createElement("span")
        check.className = "model-check"
        check.textContent = "✓"
        button.append(check)
      }
      button.onclick = () => {
        if (run) return
        ui.provider.value = group.value
        updateModels(model.value)
        ui.reasoning.value = ""
        stored.modelChoice = {
          provider: group.value,
          model: model.value,
          effort: ""
        }
        stored.modelChoices ??= {}
        stored.modelChoices[routingMode] = stored.modelChoice
        void chrome.storage.local.set({
          modelChoice: stored.modelChoice,
          modelChoices: stored.modelChoices
        })
        showModels(false)
        updateControls()
        ui["model-toggle"].focus()
      }
      return button
    })
  )
  if (!options.length) {
    const empty = document.createElement("p")
    empty.className = "model-empty"
    empty.textContent = "没有匹配的模型"
    ui["model-options"].append(empty)
  }
}

ui["model-search"].oninput = renderModelOptions
ui["model-search"].onkeydown = (event) => {
  if (event.key !== "Enter") return
  event.preventDefault()
  event.stopPropagation()
  ui["model-options"].querySelector("button:not(:disabled)")?.click()
}
ui["model-toggle"].onclick = () => showModels(ui["model-menu"].hidden)
window.addEventListener("focus", () => {
  if (connected && !run)
    void refreshModelCatalog().catch((error) => notify(error.message))
})
document.addEventListener("click", (event) => {
  if (!event.target.closest(".model-control")) showModels(false)
  if (!event.target.closest(".execution-control")) showExecutionMenu(false)
})
document.addEventListener("keydown", (event) => {
  if (event.key !== "Escape") return
  if (!ui["history-layer"].hidden) showHistory(false)
  if (!ui["model-menu"].hidden) {
    showModels(false)
    ui["model-toggle"].focus()
  }
  if (!ui["execution-menu"].hidden) {
    ui["execution-toggle"].focus()
    showExecutionMenu(false)
  }
})
function closeSkillMention() {
  skillMention = null
  ui["skill-menu"].hidden = true
  ui.prompt.removeAttribute("aria-controls")
  ui.prompt.removeAttribute("aria-activedescendant")
}

function skillTags(text) {
  const skills = catalog?.skills || []
  return Array.from(text.matchAll(/「[@＠]([^」\r\n]+)」/gu)).flatMap(
    (match) =>
      skills.some(({ name }) => name === match[1])
        ? [
            {
              start: match.index,
              end: match.index + match[0].length,
              text: match[0]
            }
          ]
        : []
  )
}

// 标签和正文共用输入框的行宽与滚动位置，实际编辑由原生输入框处理。
function renderSkillTags() {
  const input = ui.prompt
  const mirror = ui["prompt-mirror"]
  // 先恢复初始高度再测量内容，输入框才能随文字增减伸缩。
  const scrollTop = input.scrollTop
  input.style.height = "0px"
  input.style.height = `${input.scrollHeight}px`
  input.scrollTop = scrollTop
  const tags = composing ? [] : skillTags(input.value)
  mirror.hidden = !tags.length
  input.classList.toggle("highlighted", Boolean(tags.length))
  mirror.replaceChildren()
  if (!tags.length) return
  let offset = 0
  for (const tag of tags) {
    const element = document.createElement("span")
    element.className = "skill-tag"
    element.textContent = tag.text
    mirror.append(input.value.slice(offset, tag.start), element)
    offset = tag.end
  }
  mirror.append(
    input.value.slice(offset),
    input.value.endsWith("\n") ? "\u200b" : ""
  )
  mirror.scrollTop = input.scrollTop
}

function wholeSkillRange(start, end) {
  for (const tag of skillTags(ui.prompt.value)) {
    if (start < tag.end && end > tag.start) {
      start = Math.min(start, tag.start)
      end = Math.max(end, tag.end)
    }
  }
  return [start, end]
}

function expandSkillSelection() {
  const input = ui.prompt
  const [start, end] = wholeSkillRange(input.selectionStart, input.selectionEnd)
  if (start !== input.selectionStart || end !== input.selectionEnd)
    input.setSelectionRange(start, end, input.selectionDirection)
}

function deleteSkillTags(event, backward, forward) {
  const input = ui.prompt
  let { selectionStart: start, selectionEnd: end } = input
  if (start === end) {
    if (backward) start = Math.max(0, start - 1)
    if (forward) end = Math.min(input.value.length, end + 1)
  }
  const [first, last] = wholeSkillRange(start, end)
  if (
    !skillTags(input.value).some((tag) => first < tag.end && last > tag.start)
  )
    return false
  event.preventDefault()
  input.setRangeText("", first, last, "end")
  closeSkillMention()
  renderSkillTags()
  updateControls()
  return true
}

function updateSkillMention() {
  const input = ui.prompt
  if (composing) return
  const end = input.selectionStart
  const match =
    end === input.selectionEnd
      ? input.value
          .slice(0, end)
          .match(/(?<![\w.+-])[@＠]([^@＠\s，。！？；、」]*)$/u)
      : null
  if (!match || run) return closeSkillMention()
  const start = end - match[0].length
  if (skillTags(input.value).some((tag) => start < tag.end && end > tag.start))
    return closeSkillMention()
  const query = match[1].normalize("NFKC").toLowerCase()
  if (skillMention?.start === start && skillMention.query === query) return
  const options = (catalog?.skills || []).filter(
    ({ id, name }) => id.includes(query) || name?.toLowerCase().includes(query)
  )
  skillMention = { start, end, query, options, index: 0 }
  ui["skill-options"].replaceChildren(
    ...options.map((skill, index) => {
      const option = document.createElement("li")
      option.className = "skill-option"
      option.id = `skill-option-${index}`
      option.setAttribute("role", "option")
      const heading = document.createElement("div")
      heading.className = "skill-option-heading"
      const name = document.createElement("span")
      name.className = "ellipsis"
      name.textContent = skill.name
      const source = document.createElement("span")
      source.className = "skill-option-source"
      source.textContent = "内置"
      heading.append(name, source)
      option.append(heading)
      if (skill.description) {
        const description = document.createElement("span")
        description.className = "skill-option-description ellipsis"
        description.textContent = skill.description
        option.append(description)
      }
      option.onpointerdown = (event) => event.preventDefault()
      option.onpointerenter = () => {
        skillMention.index = index
        highlightSkillMention()
      }
      option.onclick = () => selectSkillMention(skill)
      return option
    })
  )
  ui["skill-empty"].hidden = Boolean(options.length)
  ui["skill-menu"].hidden = false
  input.setAttribute("aria-controls", "skill-options")
  highlightSkillMention()
}

function highlightSkillMention() {
  const { index } = skillMention
  const options = ui["skill-options"].children
  for (const [position, option] of Array.from(options).entries())
    option.setAttribute("aria-selected", String(position === index))
  if (options[index]) {
    ui.prompt.setAttribute("aria-activedescendant", options[index].id)
    options[index].scrollIntoView({ block: "nearest" })
  } else {
    ui.prompt.removeAttribute("aria-activedescendant")
  }
}

function selectSkillMention(skill) {
  const input = ui.prompt
  const { start, end } = skillMention
  const text = `「@${skill.name}」`
  if (input.value.length - (end - start) + text.length > input.maxLength) return
  input.setRangeText(text, start, end, "end")
  closeSkillMention()
  input.focus()
  renderSkillTags()
  updateControls()
}

ui.prompt.oninput = (event) => {
  updateControls()
  renderSkillTags()
  if (!event.isComposing) updateSkillMention()
}
ui.prompt.onbeforeinput = (event) => {
  if (event.isComposing || composing) return
  if (event.inputType.startsWith("delete") && event.cancelable)
    deleteSkillTags(
      event,
      event.inputType.endsWith("Backward"),
      event.inputType.endsWith("Forward")
    )
  else if (event.inputType.startsWith("insert")) expandSkillSelection()
}
ui.prompt.oncut = expandSkillSelection
ui.prompt.addEventListener("compositionstart", () => {
  composing = true
  expandSkillSelection()
  closeSkillMention()
  renderSkillTags()
})
ui.prompt.addEventListener("compositionend", () => {
  composing = false
  renderSkillTags()
  updateSkillMention()
})
ui.prompt.onscroll = () => {
  ui["prompt-mirror"].scrollTop = ui.prompt.scrollTop
}
window.addEventListener("resize", renderSkillTags)
ui.prompt.onclick = () => {
  const input = ui.prompt
  if (!composing && input.selectionStart === input.selectionEnd) {
    const cursor = input.selectionStart
    const [start, end] = wholeSkillRange(cursor, cursor)
    if (start !== end) {
      const edge = cursor - start < end - cursor ? start : end
      input.setSelectionRange(edge, edge)
    }
  }
  updateSkillMention()
}
ui.prompt.onkeyup = (event) => {
  if (["ArrowLeft", "ArrowRight", "Home", "End"].includes(event.key))
    updateSkillMention()
}
ui.prompt.onblur = closeSkillMention
ui.prompt.onkeydown = (event) => {
  if (event.isComposing || event.keyCode === 229 || composing) return
  if (
    ["Backspace", "Delete"].includes(event.key) &&
    deleteSkillTags(event, event.key === "Backspace", event.key === "Delete")
  )
    return
  const input = ui.prompt
  if (
    !event.shiftKey &&
    !event.ctrlKey &&
    !event.altKey &&
    !event.metaKey &&
    input.selectionStart === input.selectionEnd &&
    ["ArrowLeft", "ArrowRight"].includes(event.key)
  ) {
    const cursor = input.selectionStart
    const left = event.key === "ArrowLeft"
    const [start, end] = wholeSkillRange(
      left ? cursor - 1 : cursor,
      left ? cursor : cursor + 1
    )
    const edge = left ? start : end
    if (Math.abs(cursor - edge) > 1) {
      event.preventDefault()
      input.setSelectionRange(edge, edge)
      closeSkillMention()
      return
    }
  }
  if (skillMention) {
    if (event.key === "Escape") {
      event.preventDefault()
      closeSkillMention()
      return
    }
    if (
      skillMention.options.length &&
      ["ArrowDown", "ArrowUp"].includes(event.key)
    ) {
      event.preventDefault()
      const count = skillMention.options.length
      const step = event.key === "ArrowDown" ? 1 : -1
      skillMention.index = (skillMention.index + step + count) % count
      highlightSkillMention()
      return
    }
    if (
      skillMention.options.length &&
      event.key === "Enter" &&
      !event.shiftKey
    ) {
      event.preventDefault()
      selectSkillMention(skillMention.options[skillMention.index])
      return
    }
  }
  if (event.key !== "Enter" || event.shiftKey) return
  event.preventDefault()
  if (!ui.submit.disabled) ui.compose.requestSubmit()
}
ui["new-thread"].onclick = () => {
  if (!ui["history-layer"].hidden) showHistory(false)
  void openThread("").catch((error) => notify(error.message))
  ui.prompt.focus()
}
async function deleteThread(id) {
  if (!id || run?.threadId === id || !confirm("删除这条会话及其消息？")) return
  const hostname = current?.hostname
  try {
    await request("delete-thread", { threadId: id })
    if (current?.hostname !== hostname) return
    if (threadId === id) await openThread("")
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
  if (ui.submit.disabled) return
  const sentAt = Date.now()
  const bindingId = current.id
  const previousTarget = ui.provider.value
  const previousModel = ui.model.value
  try {
    await refreshModelCatalog()
  } catch (error) {
    notify(error.message)
    return
  }
  if (ui.submit.disabled) return
  if (current.id !== bindingId) {
    notify("当前网页已切换，请确认后重新发送")
    return
  }
  if (
    ui.provider.value !== previousTarget ||
    ui.model.value !== previousModel
  ) {
    notify("模型目录已更新，请选择本轮使用的模型")
    showModels(true)
    return
  }
  const id = crypto.randomUUID()
  const targetId = ui.provider.value
  const model = ui.model.value
  const effort = ui.reasoning.value
  const images = draftImages.slice()
  const attachments = selected.map((item) => item.elementId)
  // 从当前文本提取引用，编辑或删除引用后会按修改后的文本发送。
  const mentions = new Set(
    Array.from(
      message.matchAll(/(?<![\w.+-])[@＠]([^@＠\s，。！？；、」,.!?;]+)/gu),
      (match) => match[1].normalize("NFKC").toLowerCase()
    )
  )
  const skillIds = (catalog?.skills || [])
    .filter(
      ({ id, name }) => mentions.has(id) || mentions.has(name?.toLowerCase())
    )
    .map(({ id }) => id)
  const turn = {
    id,
    sentAt,
    hostname: current.hostname,
    threadId,
    revision: historyRevision,
    text: "",
    output: null,
    question: null
  }
  clearBackgroundRun()
  run = turn
  showExecutionMenu(false)
  notify()
  stored.modelChoice = { provider: targetId, model, effort }
  stored.modelChoices ??= {}
  stored.modelChoices[routingMode] = stored.modelChoice
  void chrome.storage.local.set({
    modelChoice: stored.modelChoice,
    modelChoices: stored.modelChoices
  })
  turn.question = addMessage("user", message, ui.messages, images, false, {
    at: turn.sentAt
  }).closest(".message")
  turn.output = addMessage("assistant", "", ui.messages, [], true)
  turn.trace = startTrace(turn.output)
  ui.prompt.value = ""
  closeSkillMention()
  renderSkillTags()
  ui.progress.textContent = "等待回复"
  scrollToBottom(true)
  updateControls()
  try {
    const result = await request(
      "send",
      {
        threadId: threadId || null,
        message,
        sentAt: turn.sentAt,
        targetId,
        model,
        reasoningEffort: effort,
        images,
        skillIds,
        elements: attachments
      },
      id
    )
    finishReply(
      turn,
      result.cancelled ? "stopped" : "done",
      result.cancelled ? "" : result.text || "",
      result.replyTiming
    )
    if (turn.revision === historyRevision) {
      selected = []
      draftImages = []
      renderElements()
      renderAttachments()
    }
  } catch (error) {
    finishReply(turn, "error")
    messageFailure(turn.output, error.message)
    if (turn.revision === historyRevision) notify(error.message)
    if (turn.revision === historyRevision && !ui.prompt.value)
      ui.prompt.value = message
    renderSkillTags()
  } finally {
    run = null
    ui.progress.textContent = ""
    updateControls()
    scrollToBottom()
    if (backgroundTurn === turn) {
      ui["background-domain"].textContent = `${turn.hostname} 的执行记录`
      if (current?.hostname === turn.hostname) {
        clearBackgroundRun()
        void loadThreads(true).catch((error) => notify(error.message))
      }
    } else if (
      current?.hostname === turn.hostname &&
      turn.revision === historyRevision
    )
      void loadThreads(false).catch((error) => notify(error.message))
    void refreshScope().catch((error) => notify(error.message))
  }
}
connect()
