import { createContentScript, defaultInjectInput } from "./base"
import { focusWithoutScroll } from "./focusWithoutScroll"
import { readStructuredComposerText as readStructuredText } from "./composerText"
import { serializeResponseText } from "./responseSerializer"
import { distinctSemanticResponseTurns } from "./responseTracking"
import { contentMatchesPrompt } from "./sendConfirmation"
import { controlLabel, isUsableControl, isVisible } from "./webChatDom"

const inputRoot = "#input-engine-container"
const textarea = 'textarea[data-testid="chat_input_input"]'
const inputSelectors = [
  `${inputRoot} ${textarea}`,
  `${inputRoot} .tiptap.ProseMirror[contenteditable="true"]`
]
const blockingDialog =
  '[data-testid="search-dialog-content"], #search-dialog-content, .search-dialog-content, [role="dialog"][aria-modal="true"], dialog:modal'
const actionArea = '[data-testid="chat_input_action_mode"]'
const modelChip = '[data-testid="chat_input_action_model"]'
const sendButton =
  'button#flow-end-msg-send[data-testid="chat_input_send_button"], button#flow-end-msg-send, .guidance-input-actions button#flow-end-msg-send'
const stopButton = 'div[data-testid="chat_input_local_break_button"]'
const sendControls = `button, [role="button"], ${stopButton}`
const turns = '[data-testid="union_message"]'
const user = '[data-testid="send_message"]'
const assistant = '[data-testid="receive_message"]'
const body = '[data-testid="message_text_content"]'
const messageContent = '[data-testid="message_content"]'
const replyActions = '[data-testid="message_action_bar"], .message-action-bar'
const freshPath = /^\/chat\/?$/
const temporaryPath = /^\/chat\/local_[^/]+\/?$/
const conversationPath = /^\/chat\/(?!local_)[^/]+\/?$/
const thinkingBox = '[class~="group/thinking-box-root"]'
const thinkingContent = '[data-thinking-box="content"]'
const thinkingTitle = '[data-thinking-box="title"]'
const responseUi = [
  thinkingBox,
  replyActions,
  ".render-text-loading",
  '[data-testid="suggested_questions"]',
  ".free-plan-cta",
  '[data-testid="free_plan_cta"]'
].join(", ")

function rendered(element: Element): boolean {
  return (
    isVisible(element) &&
    element.checkVisibility?.({
      checkOpacity: true,
      checkVisibilityCSS: true
    }) !== false
  )
}

function userRows(): Element[] {
  return Array.from(document.querySelectorAll(turns)).flatMap((row) => {
    const bubble = row.matches(user) ? row : row.querySelector(user)
    return bubble && rendered(bubble) ? [bubble] : []
  })
}

function userText(row: Element): string {
  const root =
    row.querySelector<HTMLElement>(body) ??
    row.querySelector<HTMLElement>(messageContent) ??
    row
  return root instanceof HTMLElement
    ? root.innerText || readStructuredText(root)
    : readStructuredText(root)
}

function matchesUser(row: Element, text: string): boolean {
  const root =
    row.querySelector(body) ?? row.querySelector(messageContent) ?? row
  return (
    contentMatchesPrompt(userText(row), text) ||
    contentMatchesPrompt(serializeResponseText(root), text)
  )
}

function userMessageKey(row: Element): string | null {
  const id =
    row.getAttribute("data-message-id") ??
    row
      .querySelector<HTMLElement>(`${messageContent}[data-message-id]`)
      ?.getAttribute("data-message-id") ??
    row
      .querySelector<HTMLElement>("[data-message-id]")
      ?.getAttribute("data-message-id")
  return id ? `doubao:${id}` : null
}

function turnLocator(anchor: Element): string | undefined {
  const key = userMessageKey(anchor)
  if (key) return `message:${key}`
  const rows = userRows()
  const index = rows.indexOf(anchor)
  if (index < 0) return
  // 旧布局没有稳定消息 ID 时，使用顺序和历史正文作为降级定位。
  let hash = 2166136261
  for (const row of rows.slice(0, index)) {
    const text = userText(row)
    for (const character of `${text.length}:${text}\n`)
      hash = Math.imul(hash ^ character.charCodeAt(0), 16777619)
  }
  return `legacy:${index}:${hash >>> 0}`
}

function createSubmissionTracker(text: string): (() => Element | null) | null {
  const initialPath = location.pathname
  const initialRows = userRows()
  const fresh = freshPath.test(initialPath) && !initialRows.length
  if (!fresh && !initialRows.length) return null
  const baseline = initialRows.map(userText)
  const hadMatchingPrompt = initialRows.some((row) => matchesUser(row, text))
  const knownPaths = new Set(
    Array.from(document.querySelectorAll<HTMLAnchorElement>("a[href]"))
      .filter(
        (link) =>
          link.origin === location.origin &&
          conversationPath.test(link.pathname)
      )
      .map((link) => link.pathname)
  )
  let pathname = initialPath
  let phase: "new" | "temporary" | "formal" | "existing" = fresh
    ? "new"
    : "existing"
  let bound: Element | undefined
  let locator: string | undefined
  let changed = false
  return () => {
    if (changed) return null
    const current = location.pathname
    if (pathname !== current) {
      const temporary = temporaryPath.test(current)
      const formal = conversationPath.test(current)
      // 豆包先生成 local_* 临时路由，再替换成正式会话 ID。
      const allowed =
        fresh &&
        phase !== "formal" &&
        ((phase === "new" && (temporary || formal)) ||
          (phase === "temporary" && formal)) &&
        (!formal || !knownPaths.has(current))
      if (!allowed) {
        changed = true
        return null
      }
      pathname = current
      if (temporary) phase = "temporary"
      if (formal) phase = "formal"
    }
    const rows = userRows()
    if (bound && rows.includes(bound) && matchesUser(bound, text)) return bound
    if (locator) {
      const recovered = rows.filter(
        (row) => matchesUser(row, text) && turnLocator(row) === locator
      )
      if (recovered.length === 1) {
        bound = recovered[0]
        return bound
      }
      return null
    }
    const previous = initialRows.at(-1)
    const visibleTail = previous ? rows.indexOf(previous) : -1
    // 历史节点被虚拟列表卸载时，只有旧轮没出现过这段提问才可用唯一新气泡定位。
    let start = visibleTail + 1
    if (visibleTail < 0) {
      const hasHistoryPrefix = baseline.every(
        (value, index) => rows[index] && userText(rows[index]) === value
      )
      if (hasHistoryPrefix) start = baseline.length
      else if (hadMatchingPrompt) return null
    }
    const candidates = rows
      .slice(start)
      .filter((row) => !initialRows.includes(row) && matchesUser(row, text))
    if (candidates.length !== 1) return null
    bound = candidates[0]
    locator = turnLocator(bound)
    return bound
  }
}

function assistantRows(anchor: Element): Element[] {
  const userRow = anchor.closest(turns)
  if (!userRow) return []
  const rows: Element[] = []
  // 豆包的 union_message 按用户、助手交替排列；遇到下一条用户消息立即停止。
  for (const row of anchor.ownerDocument.querySelectorAll(turns)) {
    if (
      !(userRow.compareDocumentPosition(row) & Node.DOCUMENT_POSITION_FOLLOWING)
    )
      continue
    if (row.matches(user) || row.querySelector(user)) break
    const response = row.matches(assistant) ? row : row.querySelector(assistant)
    if (response && rendered(response)) rows.push(response)
  }
  return rows
}

function readResponse(root: Element): string {
  const copy = root.cloneNode(true) as Element
  for (const extra of copy.querySelectorAll(responseUi)) extra.remove()
  // 豆包资源链接以按钮呈现，先转换为安全的标准链接再交给 Markdown 序列化器。
  for (const button of Array.from(
    copy.querySelectorAll<HTMLButtonElement>(
      'button[data-message-link="resource"][data-copy-href]'
    )
  )) {
    const href = button.getAttribute("data-copy-href")
    const label =
      button
        .querySelector('[data-message-resource-label="true"]')
        ?.textContent?.trim() ||
      button.textContent?.trim() ||
      href ||
      ""
    try {
      const url = new URL(href ?? "")
      if (!["http:", "https:"].includes(url.protocol)) {
        button.remove()
        continue
      }
      const link = copy.ownerDocument.createElement("a")
      link.href = url.href
      link.textContent = label
      button.replaceWith(link)
    } catch {
      button.remove()
    }
  }
  // 代码语言取自 code 元素，保留代码框内的原始换行和缩进。
  for (const code of copy.querySelectorAll("pre > code")) {
    const pre = code.parentElement
    const frame = pre?.parentElement
    const language = Array.from(code.classList).find((name) =>
      name.startsWith("language-")
    )
    if (!pre || !frame || !language) continue
    for (const label of Array.from(frame.children)) {
      if (
        label !== pre &&
        label.matches("div, span") &&
        label.textContent?.trim().toLowerCase() ===
          language.slice(9).toLowerCase()
      )
        label.remove()
    }
  }
  return serializeResponseText(copy)
}

function responseRoots(row: Element): Element[] {
  const usable = (node: Element) => rendered(node) && !node.closest(responseUi)
  // 正文盒可能混排 div 与 Markdown 节点，整盒读取以保留首尾。
  const textRoots = Array.from(row.querySelectorAll(body)).filter(usable)
  const markdownRoots = Array.from(row.querySelectorAll(".md-box-root")).filter(
    (root) =>
      usable(root) && !textRoots.some((textRoot) => textRoot.contains(root))
  )
  const roots = [...textRoots, ...markdownRoots]
  if (roots.length) return roots
  const structured = Array.from(
    row.querySelectorAll(
      `${messageContent} :is(.markdown, h1, h2, h3, h4, h5, h6, p, pre, ul, ol, table, blockquote)`
    )
  ).filter(usable)
  if (structured.length) return structured
  const content = Array.from(row.querySelectorAll(messageContent)).filter(
    usable
  )
  return content.length ? content : usable(row) ? [row] : []
}

function readThinking(rows: Element[]): string {
  const parts: string[] = []
  for (const row of rows) {
    for (const panel of row.querySelectorAll(
      `${thinkingBox} ${thinkingContent}`
    )) {
      if (!rendered(panel)) continue
      const title = panel.querySelector<HTMLElement>(thinkingTitle)
      if (title && rendered(title) && title.innerText.trim())
        parts.push(title.innerText.trim())
      const copy = panel.cloneNode(true) as Element
      const nodes = Array.from(panel.querySelectorAll("*"))
      Array.from(copy.querySelectorAll("*")).forEach((node, index) => {
        if (nodes[index].closest(thinkingTitle) || !rendered(nodes[index]))
          node.remove()
      })
      const content = serializeResponseText(copy)
      if (content) parts.push(content)
    }
  }
  return parts.join("\n\n")
}

function isEditable(element: Element): boolean {
  return (
    element instanceof HTMLElement &&
    (element instanceof HTMLTextAreaElement
      ? !element.disabled && !element.readOnly
      : element.isContentEditable) &&
    isVisible(element) &&
    !element.closest(
      'dialog, [role="dialog"], [role="search"], [disabled], [aria-disabled="true"], [aria-readonly="true"]'
    )
  )
}

function usableEditor(element: Element): boolean {
  if (!isEditable(element)) return false
  // 搜索弹窗与主编辑器分属不同子树，检查祖先无法判断遮挡。
  if (Array.from(document.querySelectorAll(blockingDialog)).some(isVisible))
    return false
  const rect = element.getBoundingClientRect()
  if (rect.width <= 0 || rect.height <= 0) return false
  const hit = document.elementFromPoint(
    rect.left + rect.width / 2,
    rect.top + rect.height / 2
  )
  // 首页 textarea 与 ProseMirror 可能同时挂载；只选择真实位于最上层的编辑器。
  if (!hit || (hit !== element && !element.contains(hit))) return false
  if (element instanceof HTMLTextAreaElement) {
    const candidates = element.closest(inputRoot)?.querySelectorAll(textarea)
    return Array.from(candidates ?? []).filter(isEditable).length === 1
  }
  return true
}

function composer() {
  for (const selector of inputSelectors) {
    const editor = Array.from(document.querySelectorAll(selector)).find(
      usableEditor
    )
    if (editor) return editor.closest(inputRoot)
  }
  return null
}

function inActionArea(element: Element): boolean {
  return (
    Boolean(composer()?.contains(element)) &&
    (Boolean(element.closest(actionArea)) ||
      element.matches(`${sendButton}, ${stopButton}`))
  )
}

const modeLabels: Record<"quick" | "expert", string> = {
  quick: "快速",
  expert: "专家"
}
const appliedModes = new WeakMap<Element, "quick" | "expert">()

function modelChipFor(input: Element): HTMLElement | null {
  const chip = input.closest(inputRoot)?.querySelector<HTMLElement>(modelChip)
  return chip && rendered(chip) ? chip : null
}

function visibleModelMenuItems(): HTMLElement[] {
  const labelMatches = (item: HTMLElement) =>
    /^(快速|专家)(?:\s|模式|$)/.test(modelItemLabel(item))
  const menus = Array.from(
    document.querySelectorAll<HTMLElement>(
      '[role="menu"], [role="listbox"], [role="dialog"], [data-radix-popper-content-wrapper], [data-floating-ui-portal], [class*="popover"], [class*="dropdown"], [class*="menu"], [class*="popup"]'
    )
  ).filter(rendered)
  const semanticItems = menus
    .flatMap((menu) =>
      Array.from(
        menu.querySelectorAll<HTMLElement>(
          '[role="menuitem"], [role="option"], button, [role="button"], [tabindex="0"], [class*="item"]'
        )
      )
    )
    .filter(rendered)
    .filter(labelMatches)
  if (semanticItems.length) return semanticItems

  const fallback = Array.from(
    document.querySelectorAll<HTMLElement>(
      '[role="menuitem"], [role="option"], button, [role="button"], [tabindex="0"], li, [class*="item"]'
    )
  )
    .filter(rendered)
    .filter(labelMatches)
  // 同一选项可能同时命中外层 item 和内部 button，保留最具体的可点击节点。
  return fallback.filter(
    (item) =>
      !fallback.some(
        (other) => other !== item && item.contains(other) && labelMatches(other)
      )
  )
}
function modelItemLabel(item: HTMLElement): string {
  return (
    item.innerText?.replace(/\s+/g, " ").trim() ||
    item.getAttribute("aria-label")?.trim() ||
    item.textContent?.replace(/\s+/g, " ").trim() ||
    ""
  )
}

function isSelectedModelMenuItem(item: HTMLElement): boolean {
  let current: Element | null = item
  for (let depth = 0; current && depth < 5; depth++) {
    const selected =
      current.getAttribute("data-model-selected") === "true" ||
      current.getAttribute("aria-checked") === "true" ||
      current.getAttribute("aria-selected") === "true" ||
      current.getAttribute("aria-pressed") === "true" ||
      current.getAttribute("data-selected") === "true" ||
      current.getAttribute("data-state") === "active" ||
      current.getAttribute("data-state") === "checked" ||
      Array.from(current.classList).some((name) =>
        /(?:selected|active|checked|current)/i.test(name)
      )
    if (selected) return true
    current = current.parentElement
  }
  return Boolean(
    item.querySelector(
      '[aria-checked="true"], [aria-selected="true"], [aria-pressed="true"], [data-state="checked"], [class*="check"], [data-testid*="check"]'
    )
  )
}

function selectedDoubaoMode(): "quick" | "expert" | null {
  for (const item of visibleModelMenuItems()) {
    const label = modelItemLabel(item)
    if (isSelectedModelMenuItem(item) && label.startsWith("快速"))
      return "quick"
    if (isSelectedModelMenuItem(item) && label.startsWith("专家"))
      return "expert"
  }
  return null
}
function doubaoModeMatches(input: Element, mode: "quick" | "expert"): boolean {
  const root = input.closest(inputRoot) ?? input
  const chipText =
    modelChipFor(input)?.textContent?.replace(/\s+/g, " ").trim() ?? ""
  const chipMode = chipText.includes("快速")
    ? "quick"
    : chipText.includes("专家")
      ? "expert"
      : null
  if (chipMode) return chipMode === mode
  const selected = selectedDoubaoMode()
  if (selected) return selected === mode
  return appliedModes.get(root) === mode
}

async function applyDoubaoMode(
  input: Element,
  mode: "quick" | "expert",
  isActive: () => boolean
): Promise<boolean> {
  if (!isActive()) return false
  const root = input.closest(inputRoot) ?? input
  if (doubaoModeMatches(input, mode)) {
    appliedModes.set(root, mode)
    return true
  }
  const chip = modelChipFor(input)
  if (!chip || !isUsableControl(chip)) return false
  chip.click()
  const deadline = Date.now() + 1800
  let target: HTMLElement | undefined
  while (isActive() && Date.now() < deadline) {
    const matches = visibleModelMenuItems().filter((item) => {
      const label = modelItemLabel(item).replace(/\s+/g, " ").trim()
      return (
        label === modeLabels[mode] ||
        label.startsWith(modeLabels[mode] + " ") ||
        label.startsWith(modeLabels[mode] + "模式")
      )
    })
    if (matches.length === 1 && isUsableControl(matches[0])) {
      target = matches[0]
      break
    }
    await new Promise((resolve) => setTimeout(resolve, 50))
  }
  if (!isActive() || !target) return false

  const alreadySelected = isSelectedModelMenuItem(target)
  if (!alreadySelected) target.click()
  else modelChipFor(input)?.click()

  const applied = await waitFor(
    () => {
      const currentChip =
        modelChipFor(input)?.textContent?.replace(/\s+/g, " ").trim() ?? ""
      if (currentChip.includes(modeLabels[mode])) return true
      const currentItems = visibleModelMenuItems().filter((item) =>
        modelItemLabel(item).startsWith(modeLabels[mode])
      )
      if (currentItems.some(isSelectedModelMenuItem)) return true
      return !currentItems.length
    },
    isActive,
    1400
  )
  if (!isActive() || !applied) return false
  if (visibleModelMenuItems().length) modelChipFor(input)?.click()
  appliedModes.set(root, mode)
  return true
}
function isStop(element: Element): boolean {
  return (
    inActionArea(element) &&
    isUsableControl(element) &&
    (element.matches(stopButton) ||
      /^(?:停止(?:生成|回答|回复)?|Stop(?: generating| generation)?)(?:\s|$)/i.test(
        controlLabel(element)
      ))
  )
}

function isSend(element: Element): boolean {
  return (
    inActionArea(element) &&
    isUsableControl(element) &&
    !isStop(element) &&
    (element.matches(sendButton) ||
      /^(?:发送(?:消息)?|Send(?: message| prompt)?)(?:\s|$)/i.test(
        controlLabel(element)
      ))
  )
}

function loggedOut(): boolean {
  // 访客页面的登录入口不阻止聊天；只有豆包实际弹出的遮罩层才代表发送受限。
  return Array.from(
    document.querySelectorAll('[data-slot="dialog-overlay"]')
  ).some(rendered)
}

function injectPrompt(element: Element, text: string): void {
  if (!usableEditor(element)) throw new Error("豆包编辑器当前不可用")
  const editor = element as HTMLElement
  const rect = editor.getBoundingClientRect()
  const hit = document.elementFromPoint(
    rect.x + rect.width / 2,
    rect.y + rect.height / 2
  )
  if (hit && !editor.contains(hit)) throw new Error("豆包编辑器被其他控件遮挡")
  focusWithoutScroll(editor)
  if (
    document.activeElement !== editor &&
    !editor.contains(document.activeElement)
  ) {
    throw new Error("豆包编辑器未获得焦点")
  }
  if (editor instanceof HTMLTextAreaElement) {
    defaultInjectInput(editor, text)
    return
  }
  // 选中整个输入框，让 ProseMirror 用一次纯文本粘贴替换原草稿。
  const selection = window.getSelection()
  if (!selection) throw new Error("豆包编辑器无法选中文本")
  const range = document.createRange()
  range.selectNodeContents(editor)
  selection.removeAllRanges()
  selection.addRange(range)
  const clipboard = new DataTransfer()
  clipboard.setData("text/plain", text)
  editor.dispatchEvent(
    new ClipboardEvent("paste", {
      clipboardData: clipboard,
      bubbles: true,
      cancelable: true
    })
  )
}

createContentScript({
  provider: "doubao",
  inputSelectors,
  requireVisibleInput: true,
  inputFilter: usableEditor,
  readInputText: readStructuredText,
  injectInput: injectPrompt,
  sendConfirmation: "single-activation",
  requireMatchingUserMessageForGenerationSignals: true,
  anchorSemanticResponsesAfterMatchingUserMessage: true,
  createSubmissionTracker,
  turnLocator: (anchor) => turnLocator(anchor),
  applyDoubaoMode,
  verifyDoubaoMode: (input, mode) => doubaoModeMatches(input, mode),

  recoverTurn: (text, locator) => {
    const matches = userRows().filter((row) => {
      if (!matchesUser(row, text)) return false
      if (locator.startsWith("message:"))
        return `message:${userMessageKey(row)}` === locator
      return turnLocator(row) === locator
    })
    return matches.length === 1 ? matches[0] : null
  },
  userMessageSelectors: [`${turns} ${user}`, `${turns}${user}`],
  userMessageFilter: rendered,
  userMessageKey,
  userMessageText: userText,
  sendButtonSelectors: [sendControls],
  sendButtonFilter: isSend,
  stopButtonSelectors: [sendControls],
  stopButtonFilter: isStop,
  responseSelectors: [`${turns} ${assistant}`, `${turns}${assistant}`],
  responseFilter: isVisible,
  responseTracking: "semantic-latest",
  readTurnResponse: (anchor) => {
    const roots = assistantRows(anchor).flatMap(responseRoots)
    return (
      distinctSemanticResponseTurns(roots)
        .map(readResponse)
        .filter(Boolean)
        .join("\n\n") || null
    )
  },
  readTurnThinking: (anchor) => readThinking(assistantRows(anchor)),
  readTurnDiagnostics: (anchor) => {
    const rows = assistantRows(anchor)
    return {
      userAnchorCount: 1,
      assistantRowCount: rows.length,
      bodyRootCount: distinctSemanticResponseTurns(rows.flatMap(responseRoots))
        .length
    }
  },
  readTurnStability: (anchor) => {
    const rows = assistantRows(anchor)
    const streaming = rows
      .flatMap((row) => Array.from(row.querySelectorAll(body)))
      .map(
        (root) =>
          `${root.getAttribute("data-streaming") ?? "unset"}:${root.getAttribute("data-is-streaming") ?? "unset"}`
      )
      .join("|")
    const stopVisible = Array.from(
      composer()?.querySelectorAll(stopButton) ?? []
    ).some(rendered)
    return [
      ...rows,
      streaming,
      stopVisible ? "stop-visible" : "stop-hidden",
      readThinking(rows)
    ]
  },
  loggedOutDetector: loggedOut,
  guestReady: () => Boolean(composer()) && !loggedOut(),
  loginDetector: () => {
    if (loggedOut()) return false
    // 访客也能直接使用聊天输入框；账户头像只用于区分登录状态。
    const account =
      Array.from(
        document.querySelectorAll(
          'nav button[aria-haspopup="menu"] img[data-testid="chat_header_avatar_button"]'
        )
      ).some(isVisible) ||
      Array.from(
        document.querySelectorAll(
          '[data-testid="user_avatar"], [data-testid="user_menu"], [data-testid="sidebar_user_info"], [aria-label="用户菜单"], [aria-label="账户设置"]'
        )
      ).some(isVisible)
    return composer() ? Boolean(account) : null
  },
  isThinking: (anchor) => {
    const scope = composer()
    if (
      Array.from(scope?.querySelectorAll(sendControls) ?? []).some(isStop) ||
      Array.from(
        scope?.querySelectorAll(
          `${actionArea}[aria-busy="true"], ${actionArea} [aria-busy="true"]`
        ) ?? []
      ).some(isVisible)
    )
      return true
    const latest = Array.from(document.querySelectorAll(turns)).at(-1)
    const rows = anchor ? assistantRows(anchor) : latest ? [latest] : []
    return rows.some(
      (row) =>
        Array.from(row.querySelectorAll(body)).some(
          (root) =>
            root.getAttribute("data-streaming") === "true" ||
            root.getAttribute("data-is-streaming") === "true"
        ) ||
        Array.from(row.querySelectorAll(".render-text-loading")).some(isVisible)
    )
  },
  acknowledgeOnRequestStart: true,
  immediateSendAfterInsertion: true,
  sendConfirmationTimeoutMs: 30_000,
  logSubmissionDiagnostics: true,
  streamWhileThinking: true,
  completeAfterIdle: true,
  deferUnconfirmedCompletion: (anchor) => {
    const latest = anchor && assistantRows(anchor).at(-1)
    // 只要求本轮已出现可读正文；最终完成由停止信号和稳定窗口共同确认。
    return (
      !latest ||
      !responseRoots(latest).some((root) => readResponse(root).trim())
    )
  },
  chunkDebounce: 0,
  doneDelay: 4000
})
