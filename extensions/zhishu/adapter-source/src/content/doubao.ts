import { createContentScript, defaultInjectInput } from "./base"
import { focusWithoutScroll } from "./focusWithoutScroll"
import { readStructuredComposerText as readStructuredText } from "./composerText"
import { serializeResponseText } from "./responseSerializer"
import { distinctSemanticResponseTurns } from "./responseTracking"
import { controlLabel, isUsableControl, isVisible } from "./webChatDom"

const inputRoot = "#input-engine-container"
const textarea = 'textarea[data-testid="chat_input_input"]'
const inputSelectors = [
  `${inputRoot} .tiptap.ProseMirror[contenteditable="true"]`,
  `${inputRoot} ${textarea}`
]
const blockingDialog =
  '[data-testid="search-dialog-content"], #search-dialog-content, .search-dialog-content, [role="dialog"][aria-modal="true"], dialog:modal'
const actionArea = '[data-testid="chat_input_action_mode"]'
const sendButton =
  '[data-testid="chat_input_send_button"], .guidance-input-actions button#flow-end-msg-send'
const stopButton = '[data-testid="chat_input_stop_button"]'
const sendControls = 'button, [role="button"]'
const turns =
  '[data-testid="union_message"] [data-testid="message-block-container"]'
const user = '[data-testid="send_message"]'
const assistant = '[data-testid="receive_message"]'
const body = '[data-testid="message_text_content"]'
const thinkingBox = '[class~="group/thinking-box-root"]'
const thinkingContent = '[data-thinking-box="content"]'
const thinkingTitle = '[data-thinking-box="title"]'
const responseUi = [
  thinkingBox,
  '[data-testid="message_action_bar"]',
  ".message-action-bar",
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

function assistantRows(anchor: Element): Element[] {
  const userRow = anchor.closest(turns)
  if (!userRow) return []
  const rows: Element[] = []
  // 消息可能分属于不同的 union_message，按消息行顺序限制本轮范围。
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

function visibleLoginPrompt(element: Element): boolean {
  if (
    !isVisible(element) ||
    element.checkVisibility?.({ checkOpacity: true }) === false
  )
    return false
  // 收起的侧栏可能移出视口，但内部登录按钮仍有布局盒。
  const { top, right, bottom, left } = element.getBoundingClientRect()
  return (
    right > 0 &&
    bottom > 0 &&
    left < window.innerWidth &&
    top < window.innerHeight
  )
}

function loggedOut(): boolean {
  const dialogs = document.querySelectorAll('[role="dialog"]')
  if (
    Array.from(dialogs).some(
      (element) =>
        visibleLoginPrompt(element) &&
        (element.querySelector('[data-testid="login_agreement_check"]') ||
          element.textContent?.includes("登录以解锁更多功能"))
    )
  )
    return true
  // 访客首页的登录入口位于主内容区。
  return Array.from(
    document.querySelectorAll(
      'button[data-testid="to_login_button"], [data-testid="login_button"], header button, aside button, nav button'
    )
  ).some(
    (element) =>
      visibleLoginPrompt(element) &&
      [
        element.getAttribute("aria-label"),
        element.getAttribute("title"),
        element.textContent
      ].some((label) =>
        /^(?:登录|登录豆包|立即登录)$/.test(label?.trim() ?? "")
      )
  )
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
  userMessageTracking: "semantic-count",
  userMessageSelectors: [`${turns} ${user}`, `${turns}${user}`],
  userMessageFilter: isVisible,
  userMessageText: (element) => {
    const content = element.querySelector<HTMLElement>(body)
    // 展示层可能用多级 div 渲染正文，按可见换行读取可避免把两段拼成一个词。
    return content?.innerText || readStructuredText(content ?? element)
  },
  sendButtonSelectors: [sendControls],
  sendButtonFilter: isSend,
  stopButtonSelectors: [sendControls],
  stopButtonFilter: isStop,
  responseSelectors: [`${turns} ${assistant}`, `${turns}${assistant}`],
  responseFilter: isVisible,
  responseTracking: "semantic-latest",
  readTurnResponse: (anchor) => {
    const roots = assistantRows(anchor).flatMap((row) =>
      Array.from(row.querySelectorAll(body)).filter(
        (element) => rendered(element) && !element.closest(responseUi)
      )
    )
    return (
      distinctSemanticResponseTurns(roots)
        .map(readResponse)
        .filter(Boolean)
        .join("\n\n") || null
    )
  },
  readTurnThinking: (anchor) => readThinking(assistantRows(anchor)),
  readTurnStability: (anchor) => {
    const rows = assistantRows(anchor)
    return [...rows, readThinking(rows)]
  },
  loggedOutDetector: loggedOut,
  loginDetector: () => {
    if (loggedOut()) return false
    // 收起侧栏后，已登录头像仍挂载在导航栏账户菜单内。
    const account =
      Boolean(
        document.querySelector(
          'nav button[aria-haspopup="menu"] img[data-testid="chat_header_avatar_button"]'
        )
      ) ||
      Array.from(
        document.querySelectorAll(
          '[data-testid="user_avatar"], [data-testid="user_menu"], [data-testid="sidebar_user_info"], [aria-label="用户菜单"], [aria-label="账户设置"]'
        )
      ).some(isVisible)
    const existingChat = Boolean(
      document.querySelector(`${turns} ${user}, ${turns}${user}`) &&
      document.querySelector(`${turns} ${assistant}, ${turns}${assistant}`)
    )
    return composer() && (account || existingChat) ? true : null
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
    return rows.some((row) =>
      Array.from(row.querySelectorAll(".render-text-loading")).some(isVisible)
    )
  },
  acknowledgeOnRequestStart: true,
  immediateSendAfterInsertion: true,
  sendConfirmationTimeoutMs: 30_000,
  streamWhileThinking: true,
  completeAfterIdle: true,
  deferUnconfirmedCompletion: true,
  doneDelay: 4000
})
