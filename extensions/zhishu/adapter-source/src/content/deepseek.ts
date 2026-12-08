import { createContentScript } from "./base"
import { readStructuredComposerText as readStructuredText } from "./composerText"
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
const legacyMessages = "._3586175"
const messageScope = `:is(${currentMessages}, ${legacyMessages})`
const userRole =
  '[data-message-author-role="user"], [data-role="user"], ._9663006'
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

function inMessageList(element: Element): boolean {
  // 新版的旧容器类属于侧栏，只有旧版页面才从该容器读取消息。
  return (
    isVisible(element) &&
    (element.checkVisibility?.({ checkOpacity: true }) ?? true) &&
    Boolean(
      element.closest(currentMessages) ||
      (!document.querySelector(`${currentComposer}, ${currentMessages}`) &&
        element.closest(legacyMessages))
    )
  )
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
  preserveExistingDraft: true,
  sendConfirmation: "single-activation",
  requireMatchingUserMessageForGenerationSignals: true,
  anchorSemanticResponsesAfterMatchingUserMessage: true,
  userMessageTracking: "semantic-count",
  userMessageSelectors: [`${messageScope} :is(${userRole})`],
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
    `${currentMessages} ${assistantBody}`,
    `${messageScope} :is(${assistantTurn}) :is(.content, .ds-markdown)`
  ],
  responseFilter: (element) => {
    if (
      !inMessageList(element) ||
      element.closest(`${userRole}, .thinking-region`)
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
      '.thinking-region, .message-action-bar, [role="button"]'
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
  doneDelay: 4000
})
