import { createContentScript } from "./base"
import { readStructuredComposerText as readStructuredText } from "./composerText"
import {
  distinctSemanticResponseTurns,
  responsesFollowingAnchor
} from "./responseTracking"
import { contentMatchesPrompt } from "./sendConfirmation"
import { controlLabel, isUsableControl, isVisible } from "./webChatDom"

const currentComposer = "._77cefa5"
const inputs = [
  `${currentComposer} textarea`,
  '.ds-textarea-wrapper > textarea[name="search"]'
]
const sendControl = "._52c986b"
const sendLabel = /^(?:发送(?:消息)?|Send(?: message| prompt)?)(?:\s|$)/i
const stopLabel =
  /^(?:停止(?:生成|回答|回复)?|Stop(?: generating| generation)?)(?:\s|$)/i
const stopControls = `:is(button, [role="button"], ${sendControl}):is([aria-label], [title], :has(svg[data-icon="stop"]))`
const currentMessages = "._2bd7b35"
const currentList = `${currentMessages} .ds-virtual-list-visible-items`
const legacyList = "._3586175:not(:has(a._546d736))"
const messageScope = `:is(${currentList}, ${legacyList})`
const userRole =
  '[data-message-author-role="user"], [data-role="user"], ._9663006'
const userBody = ".ds-message .ds-collapsible-text > div > span"
const userSelectors = [
  `${currentList} > :is(${userRole})`,
  `${legacyList} :is(${userRole})`
]
const assistantBody = ".ds-assistant-message-main-content"
const assistantTurn =
  '.bubble-message-wrap, [data-message-author-role="assistant"], [data-role="assistant"]'
const busy = '[aria-busy="true"], [role="progressbar"], .loading-dots'

function isEditableInput(element: Element): boolean {
  return (
    element instanceof HTMLTextAreaElement &&
    !element.disabled &&
    !element.readOnly &&
    !element.closest(
      'dialog, [role="dialog"], [role="search"], [disabled], [aria-disabled="true"], [aria-readonly="true"]'
    ) &&
    !/^\s*(?:搜索|Search)\s*$/i.test(element.placeholder) &&
    isVisible(element) &&
    (element.checkVisibility?.({ checkOpacity: true }) ?? true)
  )
}

function usableInput(element: Element): boolean {
  if (!isEditableInput(element)) return false
  // 搜索弹窗可能保留背景输入框的可编辑属性。
  if (
    Array.from(document.querySelectorAll('dialog[open], [role="dialog"]')).some(
      isVisible
    )
  )
    return false
  const candidates = Array.from(
    document.querySelectorAll(inputs.join(", "))
  ).filter(isEditableInput)
  return candidates.length === 1 && candidates[0] === element
}

function composerScope(input: Element): Element | null {
  return (
    input.closest(currentComposer) ??
    input.closest('.b8f3fc3f, [data-testid="chat-composer"], form') ??
    input.parentElement?.closest(".ds-scroll-area") ??
    input.parentElement
  )
}

function hasStopSignal(element: Element): boolean {
  return (
    element.matches(`button, [role="button"], ${sendControl}`) &&
    (stopLabel.test(controlLabel(element)) ||
      Boolean(element.querySelector('svg[data-icon="stop"]')))
  )
}

function isStop(element: Element): boolean {
  return (
    isUsableControl(element) &&
    hasStopSignal(element) &&
    Array.from(document.querySelectorAll(inputs.join(", "))).some(
      (input) => isVisible(input) && composerScope(input)?.contains(element)
    )
  )
}

function isSend(element: Element): boolean {
  return (
    isUsableControl(element) &&
    !hasStopSignal(element) &&
    ((element.matches(sendControl) &&
      (element as HTMLElement).tabIndex === 0) ||
      sendLabel.test(controlLabel(element)))
  )
}

function readable(element: Element): boolean {
  return (
    isVisible(element) &&
    (element.checkVisibility?.({ checkOpacity: true }) ?? true)
  )
}

function messageList(): Element | undefined {
  const modern = document.querySelector(
    `${currentComposer}, ${currentMessages}`
  )
  // 只在没有新版标记时回退，并确认旧容器确实包含会话消息。
  const lists = Array.from(
    document.querySelectorAll(modern ? currentList : legacyList)
  ).filter(
    (list) =>
      readable(list) &&
      (modern || list.querySelector(`${userRole}, ${assistantTurn}`))
  )
  if (lists.length === 1) return lists[0]
}

function inMessageList(element: Element): boolean {
  return readable(element) && Boolean(messageList()?.contains(element))
}

const sessionPath = /^\/a\/chat\/s\/[^/]+$/

function createSubmissionTracker(text: string): (() => Element | null) | null {
  const originalPath = location.pathname.replace(/\/$/, "")
  const continuing = sessionPath.test(originalPath)
  const list = messageList()
  const readUsers = (root: Element) =>
    distinctSemanticResponseTurns(
      Array.from(root.querySelectorAll(userSelectors.join(", "))).filter(
        readable
      )
    )
  const originalUsers = list ? readUsers(list) : []
  const originalTail = originalUsers.at(-1)
  // 会话 URL 先于虚拟列表渲染。没有历史锚点时等待，避免以零条消息取基线。
  if (continuing && !originalTail) return null

  const rowKey = (row: Element) =>
    row.getAttribute("data-virtual-list-item-key")
  const readUser = (row: Element) => {
    const body = row.querySelector(userBody)
    if (!body && row.closest(currentList)) return null
    return readStructuredText(body ?? row).replace(/\r\n?/g, "\n")
  }
  const replyRows = (root: Element) =>
    Array.from(root.children).filter(
      (row) => readable(row) && Boolean(row.querySelector(assistantBody))
    )
  const originalReply =
    list && originalTail
      ? responsesFollowingAnchor(replyRows(list), originalTail).at(-1)
      : undefined
  const replyKey = originalReply && rowKey(originalReply)
  const replyText = originalReply?.querySelector(assistantBody)?.textContent
  const originalKeys = new Set(originalUsers.map(rowKey).filter(Boolean))
  const tailKey = originalTail && rowKey(originalTail)
  const tailText = originalTail && readUser(originalTail)
  const expected = text.replace(/\r\n?/g, "\n")
  const knownPaths = new Set(
    Array.from(
      document.querySelectorAll<HTMLAnchorElement>('a[href*="/a/chat/s/"]')
    )
      .filter((link) => link.origin === location.origin)
      .map((link) => link.pathname.replace(/\/$/, ""))
  )
  let boundPath = continuing ? originalPath : undefined
  let invalid = false
  let acceptedRow: Element | undefined
  let acceptedKey: string | null = null
  const recoverRow = (
    rows: Element[],
    original: Element | undefined,
    key: string | null | undefined,
    matches: (row: Element) => boolean
  ) => {
    if (original && rows.includes(original) && matches(original))
      return original
    if (!key) return null
    const found = rows.filter((row) => rowKey(row) === key)
    return found.length === 1 && matches(found[0]) ? found[0] : null
  }

  return () => {
    if (invalid) return null
    const path = location.pathname.replace(/\/$/, "")
    if (!boundPath && path !== originalPath) {
      if (!sessionPath.test(path) || knownPaths.has(path)) {
        invalid = true
        return null
      }
      boundPath = path
    }
    if (boundPath && path !== boundPath) {
      invalid = true
      return null
    }
    if (!boundPath) return null
    const current = messageList()
    if (!current) return null
    const users = readUsers(current)
    const matches = (row: Element) => {
      const actual = readUser(row)
      return (
        actual !== null &&
        (actual === expected ||
          (!current.matches(currentList) &&
            contentMatchesPrompt(actual, expected)))
      )
    }
    if (acceptedRow) return recoverRow(users, acceptedRow, acceptedKey, matches)

    // 虚拟列表键只用于同一请求内找回锚点，需同时核对会话和原文。
    const tail = recoverRow(
      users,
      originalTail,
      tailKey,
      (row) => readUser(row) === tailText
    )
    const previousReply = recoverRow(
      replyRows(current),
      originalReply,
      replyKey,
      (row) => row.querySelector(assistantBody)?.textContent === replyText
    )
    const anchor = previousReply ?? tail
    if (continuing && !anchor) return null
    const following = anchor ? responsesFollowingAnchor(users, anchor) : users
    const candidates = following.filter(
      (row) =>
        !originalUsers.includes(row) &&
        !originalKeys.has(rowKey(row)) &&
        matches(row)
    )
    if (candidates.length !== 1 || (!continuing && users[0] !== candidates[0]))
      return null
    const candidate = candidates[0]
    const key = rowKey(candidate)
    if (key && users.some((row) => row !== candidate && rowKey(row) === key))
      return null
    acceptedRow = candidate
    acceptedKey = key
    return acceptedRow
  }
}

const authPath = /^\/sign_(?:in|up)\/?$/

function loggedOut(): boolean {
  if (authPath.test(location.pathname)) return true
  return Array.from(document.querySelectorAll("a[href]")).some((link) => {
    const { origin, pathname } = link as HTMLAnchorElement
    return (
      origin === location.origin && authPath.test(pathname) && isVisible(link)
    )
  })
}

createContentScript({
  provider: "deepseek",
  inputSelectors: inputs,
  requireVisibleInput: true,
  inputFilter: usableInput,
  sendConfirmation: "single-activation",
  requireMatchingUserMessageForGenerationSignals: true,
  anchorSemanticResponsesAfterMatchingUserMessage: true,
  createSubmissionTracker,
  userMessageSelectors: userSelectors,
  userMessageFilter: inMessageList,
  userMessageText: readStructuredText,
  sendButtonSelectors: [
    sendControl,
    'button[aria-label], [role="button"][aria-label], button[title], [role="button"][title]',
    "button"
  ],
  sendButtonFilter: isSend,
  sendButtonScope: composerScope,
  stopButtonSelectors: [stopControls],
  stopButtonFilter: isStop,
  responseSelectors: [
    `${currentList} ${assistantBody}`,
    `${messageScope} :is(${assistantTurn}) :is(.content, .ds-markdown)`
  ],
  responseFilter: (element) => {
    if (
      !inMessageList(element) ||
      element.closest(`${userRole}, .thinking-region, .ds-think-content`)
    )
      return false
    // 同一条回复同时命中外层内容区和新版正文时，优先读取正文根。
    return (
      element.matches(assistantBody) ||
      !(
        element.closest(assistantBody) ||
        element.closest(assistantTurn)?.querySelector(assistantBody)
      )
    )
  },
  responseTracking: "semantic-latest",
  responseContentRoot: (response) => {
    const copy = response.cloneNode(true) as Element
    for (const extra of copy.querySelectorAll(
      '.thinking-region, .ds-think-content, .message-action-bar, [role="button"]'
    ))
      extra.remove()
    return copy
  },
  loggedOutDetector: loggedOut,
  loginDetector: () => {
    if (loggedOut()) return false
    const account = document.querySelector(
      '._2afd28d, [data-testid="account-menu"], [aria-label="用户菜单"], [aria-label="User menu"]'
    )
    return account &&
      Array.from(document.querySelectorAll(inputs.join(", "))).some(usableInput)
      ? true
      : null
  },
  isThinking: () => {
    if (Array.from(document.querySelectorAll(stopControls)).some(isStop))
      return true
    const last = Array.from(
      document.querySelectorAll(
        `${messageScope} :is(${assistantTurn}, ${assistantBody})`
      )
    )
      .filter(inMessageList)
      .at(-1)
    const latest = last?.closest(assistantTurn) ?? last
    return Boolean(
      latest?.matches(busy) ||
      Array.from(latest?.querySelectorAll(busy) ?? []).some(isVisible)
    )
  },
  acknowledgeOnRequestStart: true,
  immediateSendAfterInsertion: true,
  sendConfirmationTimeoutMs: 30_000,
  streamWhileThinking: true,
  requireStableResponse: true,
  doneDelay: 4000
})
