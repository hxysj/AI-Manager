import type { DeepSeekModes } from "../shared/types"
import { createContentScript } from "./base"
import { readStructuredComposerText as readStructuredText } from "./composerText"
import { extractResponseContent } from "./responseSerializer"
import {
  distinctSemanticResponseTurns,
  responsesFollowingAnchor
} from "./responseTracking"
import { contentMatchesPrompt } from "./sendConfirmation"
import { controlLabel, isUsableControl, isVisible } from "./webChatDom"

const currentComposer = "._77cefa5"
const inputs = [
  `${currentComposer} textarea`,
  'textarea[placeholder*="DeepSeek"]',
  '.ds-textarea-wrapper > textarea[name="search"]'
]
const sendControl = "._52c986b"
const sendLabel = /^(?:发送(?:消息)?|Send(?: message| prompt)?)(?:\s|$)/i
const stopLabel =
  /^(?:停止(?:生成|回答|回复)?|Stop(?: generating| generation)?)(?:\s|$)/i
const stopCircle =
  '[role="button"].ds-button--primary.ds-button--filled.ds-button--circle'
const stopControls = `:is(button, [role="button"], ${sendControl}):is([aria-label], [title], :has(svg[data-icon="stop"])), ${stopCircle}`
const currentMessages = "._2bd7b35"
const currentList = `${currentMessages} .ds-virtual-list-visible-items`
const legacyList = "._3586175:not(:has(a._546d736))"
const messageScope = `:is(${currentList}, ${legacyList})`
const userRole =
  '[data-message-author-role="user"], [data-role="user"], ._9663006, .fbb737a4'
const userBody =
  ".ds-message .ds-collapsible-text, .fbb737a4 .ds-collapsible-text"
const itemKey = "data-virtual-list-item-key"
const userSelectors = [
  `${currentList} > [${itemKey}^="-"]`,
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
      `dialog, [role="dialog"], [role="search"], [${itemKey}], [disabled], [aria-disabled="true"], [aria-readonly="true"]`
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

function modeControl(input: Element, label: string): HTMLElement | undefined {
  const controls = Array.from(
    composerScope(input)?.querySelectorAll<HTMLElement>(
      ':is(.ds-toggle-button, button, [role="button"])[aria-pressed]'
    ) ?? []
  ).filter(
    (control) =>
      readable(control) &&
      [control.getAttribute("aria-label"), control.textContent].some(
        (text) => text?.trim() === label
      )
  )
  if (controls.length === 1) return controls[0]
}

// 两个开关独立回读，某个控件缺失时仍可操作另一个。
function readModes(input: Element): DeepSeekModes {
  const thinking = modeControl(input, "深度思考")?.getAttribute("aria-pressed")
  const search = modeControl(input, "智能搜索")?.getAttribute("aria-pressed")
  const modes: DeepSeekModes = {}
  if (thinking === "true" || thinking === "false")
    modes.deepThinking = thinking === "true"
  if (search === "true" || search === "false")
    modes.smartSearch = search === "true"
  return modes
}

async function applyModes(
  input: Element,
  modes: DeepSeekModes,
  isActive: () => boolean
): Promise<boolean> {
  // 每项最多点击一次，并按当前 DOM 回读，兼容 React 重挂控件。
  for (const [label, enabled] of [
    ["深度思考", modes.deepThinking],
    ["智能搜索", modes.smartSearch]
  ] as const) {
    if (typeof enabled !== "boolean") continue
    const deadline = Date.now() + 1200
    let clicked = false
    while (isActive()) {
      const control = modeControl(input, label)
      const pressed = control?.getAttribute("aria-pressed")
      if (pressed === String(enabled)) break
      if (Date.now() >= deadline) return false
      if (
        !clicked &&
        control &&
        isUsableControl(control) &&
        (pressed === "true" || pressed === "false")
      ) {
        clicked = true
        control.click()
      }
      await new Promise((resolve) => setTimeout(resolve, 50))
    }
    if (!isActive()) return false
  }
  return modesMatch(input, modes)
}

function modesMatch(input: Element, modes: DeepSeekModes): boolean {
  return (
    (typeof modes.deepThinking !== "boolean" ||
      modeControl(input, "深度思考")?.getAttribute("aria-pressed") ===
        String(modes.deepThinking)) &&
    (typeof modes.smartSearch !== "boolean" ||
      modeControl(input, "智能搜索")?.getAttribute("aria-pressed") ===
        String(modes.smartSearch))
  )
}

function hasStopSignal(element: Element): boolean {
  return (
    element.matches(`button, [role="button"], ${sendControl}`) &&
    (stopLabel.test(controlLabel(element)) ||
      Boolean(element.querySelector('svg[data-icon="stop"]')) ||
      (element.matches(stopCircle) &&
        !element.matches(sendControl) &&
        !sendLabel.test(controlLabel(element))))
  )
}

function isStop(element: Element): boolean {
  return (
    isUsableControl(element) &&
    !element.matches(".ds-button--warning") &&
    hasStopSignal(element) &&
    Array.from(document.querySelectorAll(inputs.join(", "))).some(
      (input) => isVisible(input) && composerScope(input)?.contains(element)
    )
  )
}

function isSend(element: Element): boolean {
  return (
    isUsableControl(element) &&
    !element.matches(".ds-button--warning") &&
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
const chatPath = /^\/(?:a\/chat\/?)?$/
const rowKey = (row: Element) => row.getAttribute(itemKey)
const isUserKey = (key: string | null) => /^-[1-9]\d*$/.test(key ?? "")
const isAssistantKey = (key: string | null) => /^[1-9]\d*$/.test(key ?? "")
const turnBindings = new WeakMap<
  Element,
  { answerKey: string | null; thinking: string }
>()

function readUser(row: Element): string | null {
  const body = row.querySelector(userBody)
  if (!body && row.closest(currentList)) return null
  return readStructuredText(
    body?.querySelector(":scope > div > span") ?? body ?? row
  ).replace(/\r\n?/g, "\n")
}

function replyRow(user: Element): Element | null {
  if (!inMessageList(user)) return null
  const next = user.nextElementSibling
  if (!next || !readable(next)) return null
  if (!user.closest(currentList))
    return next.querySelector(assistantBody) || next.matches(assistantTurn)
      ? next
      : null
  const key = rowKey(next)
  if (
    !isAssistantKey(key) ||
    Array.from(next.parentElement?.children ?? []).filter(
      (row) => rowKey(row) === key
    ).length !== 1
  )
    return null
  const binding = turnBindings.get(user)
  if (!binding || (binding.answerKey && binding.answerKey !== key)) return null
  binding.answerKey = key
  return next
}

function turnLocator(user: Element): string | undefined {
  const key = rowKey(user)
  const answerKey = turnBindings.get(user)?.answerKey
  if (isUserKey(key) && answerKey) return `${key}:${answerKey}`
}

function recoverTurn(text: string, locator: string): Element | null {
  if (!/^-[1-9]\d*:[1-9]\d*$/.test(locator)) return null
  const [key, answerKey] = locator.split(":")
  const rows = Array.from(messageList()?.children ?? []).filter(
    (row) => rowKey(row) === key && readable(row)
  )
  const user = rows.length === 1 ? rows[0] : null
  if (!user || readUser(user) !== text.replace(/\r\n?/g, "\n")) return null
  if (!turnBindings.has(user))
    turnBindings.set(user, { answerKey, thinking: "" })
  return user
}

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

  const replyRows = (root: Element) =>
    Array.from(root.children).filter(
      (row) => readable(row) && Boolean(row.querySelector(assistantBody))
    )
  // 保留候选消息的元素类型，避免从锚点的比较方法推断成 Node。
  const originalReply =
    list && originalTail
      ? responsesFollowingAnchor<Element>(replyRows(list), originalTail).at(-1)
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
  const binding = { answerKey: null, thinking: "" }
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
    if (acceptedRow) {
      const recovered = recoverRow(users, acceptedRow, acceptedKey, matches)
      if (recovered) turnBindings.set(recovered, binding)
      return recovered
    }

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
    const following = anchor
      ? responsesFollowingAnchor<Element>(users, anchor)
      : users
    const candidates = following.filter(
      (row) =>
        !originalUsers.includes(row) &&
        !originalKeys.has(rowKey(row)) &&
        (!current.matches(currentList) ||
          (isUserKey(rowKey(row)) &&
            (!tailKey || Number(rowKey(row)) < Number(tailKey)))) &&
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
    turnBindings.set(candidate, binding)
    return acceptedRow
  }
}

const authPath = /^\/sign_(?:in|up)\/?$/
const warningControl = '[role="button"].ds-button--warning.ds-button--circle'
const stoppedControl = 'button, [role="button"], [title], [aria-label]'
const thoughtBody = ".ds-think-content"

function responseRoot(row: Element | null): Element | undefined {
  if (!row) return
  const roots = Array.from(
    row.querySelectorAll(
      row.closest(currentList)
        ? assistantBody
        : `${assistantBody}, .content, .ds-markdown`
    )
  ).filter((root) => readable(root) && !root.closest(thoughtBody))
  return roots.find((root) => root.matches(assistantBody)) ?? roots[0]
}

function cleanResponse(response: Element): Element {
  const copy = response.cloneNode(true) as Element
  for (const extra of copy.querySelectorAll(
    '.thinking-region, .ds-think-content, .message-action-bar, [role="button"]:not([data-citation-group], .ds-markdown-cite)'
  ))
    extra.remove()
  return copy
}

function readThinking(user: Element): string {
  const binding = turnBindings.get(user)
  const node = replyRow(user)?.querySelector(thoughtBody)
  // 网页收起思考会卸载正文，保留本轮之前读到的公开内容。
  if (binding && node && readable(node)) {
    const text = extractResponseContent(
      node,
      (root) => root.cloneNode(true) as Element
    )
    if (text) binding.thinking = text
  }
  return binding?.thinking ?? ""
}

function hasRowControl(row: Element, pattern: RegExp): boolean {
  return Array.from(row.querySelectorAll(stoppedControl)).some(
    (element) =>
      readable(element) &&
      !element.closest(`${assistantBody}, ${thoughtBody}`) &&
      pattern.test(controlLabel(element))
  )
}

function readTurnError(user: Element): string | undefined {
  const reply = replyRow(user)
  if (
    reply &&
    hasRowControl(reply, /^(?:继续生成|Continue generating)(?:\s|$)/i)
  )
    return "error.deepseek_response_stopped"
  if (!reply && /请检查网络后重试/.test(user.textContent ?? "")) {
    const input = Array.from(document.querySelectorAll(inputs.join(", "))).find(
      usableInput
    )
    if (
      Array.from(
        composerScope(input ?? user)?.querySelectorAll(warningControl) ?? []
      ).some(readable) ||
      Array.from(user.querySelectorAll(warningControl)).some(readable)
    )
      return "error.deepseek_send_network"
  }
}

function hasCompletion(user?: Element): boolean {
  if (!user) return false
  const row = replyRow(user)
  if (!row || readTurnError(user)) return false
  return (
    hasRowControl(
      row,
      /^(?:朗读|本轮消耗额度|复制(?:回答)?|Read aloud|Copy)(?:\s|$)/i
    ) ||
    Array.from(row.querySelectorAll("._17e14c5, .dd7e4fda")).some(
      (version) =>
        readable(version) &&
        /^\s*\d+\s*\/\s*\d+\s*$/.test(version.textContent ?? "")
    )
  )
}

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
  confirmTrackedSubmission: (user, input) =>
    input instanceof HTMLTextAreaElement &&
    input.value === "" &&
    Boolean(replyRow(user)),
  readTurnError,
  readDeepSeekModes: readModes,
  applyDeepSeekModes: applyModes,
  verifyDeepSeekModes: modesMatch,
  turnLocator,
  recoverTurn,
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
  responseContentRoot: cleanResponse,
  readTurnResponse: (user) => {
    const root = responseRoot(replyRow(user))
    return root ? extractResponseContent(root, cleanResponse) : null
  },
  readTurnThinking: readThinking,
  readTurnStability: (user) => [
    turnLocator(user) ?? "",
    replyRow(user) ?? user
  ],
  deferUnconfirmedCompletion: (user) => !hasCompletion(user),
  loggedOutDetector: loggedOut,
  loginDetector: () => {
    if (loggedOut()) return false
    if (
      !chatPath.test(location.pathname) &&
      !sessionPath.test(location.pathname.replace(/\/$/, ""))
    )
      return null
    const account = document.querySelector(
      '._2afd28d, [data-testid="account-menu"], [aria-label="用户菜单"], [aria-label="User menu"]'
    )
    return account &&
      Array.from(document.querySelectorAll(inputs.join(", "))).some(usableInput)
      ? true
      : null
  },
  isThinking: (user) => {
    if (user) readThinking(user)
    if (Array.from(document.querySelectorAll(stopControls)).some(isStop))
      return true
    const last = Array.from(
      document.querySelectorAll(
        `${messageScope} :is(${assistantTurn}, ${assistantBody})`
      )
    )
      .filter(inMessageList)
      .at(-1)
    const latest = user
      ? replyRow(user)
      : (last?.closest(assistantTurn) ?? last)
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
  completeAfterIdle: true,
  doneDelay: 650
})
