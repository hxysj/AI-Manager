import { createContentScript } from "./base"
import { readStructuredComposerText } from "./composerText"
import { focusWithoutScroll } from "./focusWithoutScroll"
import { serializeResponseText } from "./responseSerializer"
import { distinctSemanticResponseTurns } from "./responseTracking"
import { isUsableControl, isVisible } from "./webChatDom"

const sessionPath = /^\/chat\/(?!history\/?$)[^/]+\/?$/
const sendConfirmationTimeoutMs = 30_000
const composer = ".chat-editor-content"
const editorSelector = `${composer} div.chat-input-editor`
const control = "div.send-button-container"
const send = `${control}:not(.disabled, .loading, .stop):has(> svg.send-icon)`
const stop = `${control}.stop`
const list = ".chat-content-list"
const user = ".chat-content-item-user"
const userSelector = `${list} > ${user}`
const assistant = `${list} > .chat-content-item-assistant`
const answer =
  ".segment-assistant .segment-content-box .toolcall-rollup__tail-in .markdown-container > .markdown"
const answerFallback =
  ".segment-assistant .segment-content-box .markdown-container > .markdown"
const running =
  ".thinking-container .is-running, .toolcall-title-container.is-running"
const thinkingPanels =
  ".thinking-container > .toolcall-title-container.is-thinking-title + .process-resize-host.toolcall-content"
const loginModal = ".login-modal-next-mask > .login-desktop-cn"
const account =
  'aside .user-info-container.user-area__main[aria-haspopup="menu"] button.user-profile-trigger'
const guest =
  ".header-right > button.login-button, .next-sidebar__section--history-guest-empty button.next-sidebar-history-list__login, .user-area > button.user-area__main:has(.not-login-icon)"

function isChatPage(): boolean {
  return location.pathname === "/" || sessionPath.test(location.pathname)
}

function onScreen(element: Element): boolean {
  if (
    !isVisible(element) ||
    element.checkVisibility?.({ checkOpacity: true }) === false
  )
    return false
  const { top, right, bottom, left } = element.getBoundingClientRect()
  return right > 0 && bottom > 0 && left < innerWidth && top < innerHeight
}

function visibleGuestEntry(): boolean {
  return Array.from(document.querySelectorAll(guest)).some(onScreen)
}

function loggedOut(): boolean {
  if (Array.from(document.querySelectorAll(loginModal)).some(onScreen))
    return true
  return !document.querySelector(account) && visibleGuestEntry()
}

function primaryEditor(): HTMLElement | null {
  if (
    !isChatPage() ||
    Array.from(
      document.querySelectorAll(
        `${loginModal}, [role="dialog"][aria-modal="true"], dialog:modal`
      )
    ).some(isVisible)
  )
    return null
  const editors = Array.from(
    document.querySelectorAll<HTMLElement>(editorSelector)
  ).filter(
    (element) =>
      element.isContentEditable &&
      isVisible(element) &&
      !element.closest(
        `${user}, [aria-disabled="true"], [aria-readonly="true"]`
      )
  )
  return editors.length === 1 ? editors[0] : null
}

function primaryControl(): Element | undefined {
  const editor = primaryEditor()
  const controls = Array.from(
    editor?.closest(composer)?.querySelectorAll(control) ?? []
  ).filter(isVisible)
  if (controls.length === 1) return controls[0]
}

function assistantRows(userMessage: Element): Element[] {
  const rows: Element[] = []
  for (
    let row = userMessage.nextElementSibling;
    row && !row.matches(user);
    row = row.nextElementSibling
  ) {
    if (row.matches(assistant) && isVisible(row)) rows.push(row)
  }
  return rows
}

function isThinking(userMessage?: Element): boolean {
  const action = primaryControl()
  if (!action || action.matches(".loading, .stop")) return true
  // 一次导航可能先卸载主操作，再挂载新会话的操作区。
  if (!action.querySelector(":scope > svg.send-icon")) return true
  const anchor = userMessage ?? userRows().at(-1)
  return Boolean(
    anchor &&
    assistantRows(anchor).some((row) =>
      Array.from(row.querySelectorAll(running)).some(isVisible)
    )
  )
}

function finalAnswerRoot(response: Element): Element {
  const copy = response.cloneNode(true) as Element
  // 代码语言由 code 的属性提供，去掉代码框外重复的语言标签。
  for (const code of copy.querySelectorAll("pre > code")) {
    const language = Array.from(code.classList).find((name) =>
      name.startsWith("language-")
    )
    const pre = code.parentElement
    const frame = pre?.parentElement
    if (!language || !frame || frame === copy) continue
    for (const label of Array.from(frame.children)) {
      if (label === pre || !label.matches("span, div")) continue
      if (
        label.textContent?.trim().toLowerCase() ===
        language.slice(9).toLowerCase()
      )
        label.remove()
    }
  }
  return copy
}

function exactText(actual: string, expected: string): boolean {
  const prompt = expected.replace(/\r\n?/g, "\n")
  return (
    actual
      .replace(/\r\n?/g, "\n")
      .replace(/\u00a0/g, (space, index) =>
        prompt[index] === " " ? " " : space
      ) === prompt
  )
}

function rowKeys(row: Element): string[] {
  return ["data-conversation-turn-id", "data-archer-id"].flatMap(
    (attribute) => {
      const value =
        row.getAttribute(attribute) ??
        row.querySelector(`[${attribute}]`)?.getAttribute(attribute)
      return value ? [`${attribute}:${value}`] : []
    }
  )
}

function userRows(): Element[] {
  return Array.from(document.querySelectorAll(userSelector)).filter(isVisible)
}

function createSubmissionTracker(text: string): (() => Element | null) | null {
  const initialPath = location.pathname
  const continuing = sessionPath.test(initialPath)
  const baseline = userRows()
  const lastUser = baseline.at(-1)
  const lastKeys = lastUser ? rowKeys(lastUser) : []
  // 历史路由先完成切换，等旧消息和轮次标记挂载后再取基线。
  if (continuing ? !lastKeys.length : baseline.length > 0) return null
  const oldKeys = new Set(baseline.flatMap(rowKeys))
  const knownPaths = new Set(
    Array.from(
      document.querySelectorAll<HTMLAnchorElement>('aside a[href*="/chat/"]')
    )
      .filter((link) => link.origin === location.origin)
      .map((link) => link.pathname)
  )
  let boundPath = continuing ? initialPath : undefined
  let handoffPath: string | undefined
  let changedConversation = false
  let confirmed: Element | undefined
  let confirmedTurnKey: string | undefined
  const confirmationStartedAt = Date.now()

  return () => {
    if (changedConversation) return null
    const path = location.pathname
    if (!boundPath && path !== initialPath) {
      if (!sessionPath.test(path) || knownPaths.has(path)) {
        changedConversation = true
        return null
      }
      boundPath = path
    }
    if (!boundPath) return null
    const switchingPath = path !== boundPath
    if (handoffPath && path !== handoffPath) {
      changedConversation = true
      return null
    }
    if (switchingPath) {
      // 首发只在原发送确认窗口内等待一次正式地址交接。
      if (
        continuing ||
        confirmedTurnKey ||
        !confirmed ||
        !sessionPath.test(path) ||
        knownPaths.has(path) ||
        Date.now() - confirmationStartedAt >= sendConfirmationTimeoutMs
      ) {
        changedConversation = true
        return null
      }
      handoffPath = path
    }

    const rows = userRows()
    const matches = (row: Element) => {
      const body = row.querySelector<HTMLElement>(".user-content__text")
      return (
        body &&
        (exactText(body.innerText, text) ||
          exactText(readStructuredComposerText(body), text))
      )
    }
    if (confirmed && !switchingPath) {
      const active = rows.find(
        (row) =>
          (confirmedTurnKey
            ? rowKeys(row).includes(confirmedTurnKey)
            : row === confirmed) && matches(row)
      )
      if (active) {
        confirmed = active
        confirmedTurnKey ??= rowKeys(active).find((key) =>
          key.startsWith("data-conversation-turn-id:")
        )
        return active
      }
      if (confirmedTurnKey) return null
    }
    const lastIndex = rows.findIndex(
      (row) =>
        row === lastUser || rowKeys(row).some((key) => lastKeys.includes(key))
    )
    if (continuing && lastIndex < 0) return null
    const candidates = rows
      .slice(lastIndex + 1)
      .filter(
        (row) =>
          !baseline.includes(row) &&
          !rowKeys(row).some((key) => oldKeys.has(key)) &&
          matches(row)
      )
    if (candidates.length !== 1 || (!continuing && candidates[0] !== rows[0]))
      return null
    // Archer ID 可以随临时行一起消失，只有正式轮次 ID 才锁定后续读取。
    const turnKey = rowKeys(candidates[0]).find((key) =>
      key.startsWith("data-conversation-turn-id:")
    )
    if (confirmed && !turnKey) return null
    confirmed = candidates[0]
    confirmedTurnKey = turnKey
    boundPath = path
    handoffPath = undefined
    return confirmed
  }
}

createContentScript({
  provider: "kimi",
  inputSelectors: [editorSelector],
  requireVisibleInput: true,
  inputFilter: (element) => primaryEditor() === element,
  readInputText: (element) => (element as HTMLElement).innerText,
  inputMatchesPrompt: (element, text) =>
    exactText((element as HTMLElement).innerText, text) ||
    exactText(readStructuredComposerText(element), text),
  injectInput: async (element, text, isActive) => {
    if (primaryEditor() !== element) throw new Error("Kimi 主输入框不可用")
    const editor = element as HTMLElement
    const rect = editor.getBoundingClientRect()
    const hit = document.elementFromPoint(
      rect.x + rect.width / 2,
      rect.y + rect.height / 2
    )
    if (!editor.contains(hit)) throw new Error("Kimi 主输入框被遮挡")
    focusWithoutScroll(editor)
    if (!editor.contains(document.activeElement))
      throw new Error("Kimi 主输入框未获得焦点")
    // 实测 Lexical 会在收到 input 后将纯文本重新渲染为段落。
    editor.textContent = text
    editor.dispatchEvent(
      new InputEvent("input", {
        bubbles: true,
        inputType: "insertText",
        data: text
      })
    )
    const started = Date.now()
    while (isActive?.() !== false && primaryEditor() === editor) {
      if (
        editor.querySelector(":scope > p") &&
        (exactText(editor.innerText, text) ||
          exactText(readStructuredComposerText(editor), text))
      )
        return
      if (Date.now() - started >= 2500) break
      await new Promise((resolve) => setTimeout(resolve, 50))
    }
    throw new Error("Kimi 编辑器未完整接收文本")
  },
  sendConfirmation: "single-activation",
  createSubmissionTracker,
  sendButtonSelectors: [send],
  sendButtonScope: (input) => input.closest(composer),
  sendButtonFilter: isUsableControl,
  stopButtonSelectors: [stop],
  stopButtonFilter: (element) =>
    primaryControl() === element && isUsableControl(element),
  userMessageSelectors: [userSelector],
  userMessageFilter: isVisible,
  userMessageKey: (row) => rowKeys(row)[0] ?? null,
  userMessageText: (row) =>
    readStructuredComposerText(row.querySelector(".user-content__text") ?? row),
  requireMatchingUserMessageForGenerationSignals: true,
  anchorSemanticResponsesAfterMatchingUserMessage: true,
  responseSelectors: [`${assistant} ${answerFallback}`],
  responseFilter: isVisible,
  readTurnResponse: (anchor) => {
    const parts = assistantRows(anchor).flatMap((row) => {
      const markdown = Array.from(row.querySelectorAll(answerFallback)).filter(
        (root) =>
          isVisible(root) &&
          !root.closest(".thinking-container, .toolcall-content")
      )
      // 兼容直接挂载的正文，优先读取有末段标记的回答。
      const bodies = distinctSemanticResponseTurns(markdown)
        .map((root) => ({
          text: serializeResponseText(finalAnswerRoot(root)),
          marked: root.matches(answer)
        }))
        .filter(({ text }) => text)
      const identified = bodies.filter(({ marked }) => marked)
      return (identified.length ? identified : bodies).map(({ text }) => text)
    })
    return parts.join("\n\n") || null
  },
  readTurnThinking: (anchor) => {
    // 仅提取网页已经挂载的公开思考内容，避免把工具运行标题写进正文。
    const roots = assistantRows(anchor).flatMap((row) =>
      Array.from(row.querySelectorAll(`${thinkingPanels} .markdown`))
    )
    return distinctSemanticResponseTurns(roots)
      .map((root) => serializeResponseText(root))
      .filter(Boolean)
      .join("\n\n")
  },
  responseTracking: "semantic-latest",
  loggedOutDetector: loggedOut,
  loginDetector: () => {
    if (!isChatPage()) return null
    if (loggedOut()) return false
    if (
      !document.querySelector(account) ||
      visibleGuestEntry() ||
      !primaryEditor() ||
      isThinking()
    )
      return null
    if (
      sessionPath.test(location.pathname) &&
      !userRows().some((row) => rowKeys(row).length)
    )
      return null
    return true
  },
  isThinking,
  streamWhileThinking: true,
  completeAfterIdle: true,
  acknowledgeOnRequestStart: true,
  immediateSendAfterInsertion: true,
  sendConfirmationTimeoutMs,
  doneDelay: 4000
})
