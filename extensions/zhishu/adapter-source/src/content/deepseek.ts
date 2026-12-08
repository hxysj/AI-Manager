import { createContentScript } from "./base"
import { readStructuredComposerText as readStructuredText } from "./composerText"
import { controlLabel, isUsableControl, isVisible } from "./webChatDom"

const inputs = '.ds-textarea-wrapper > textarea[name="search"]'
const sendLabel = /^(?:发送(?:消息)?|Send(?: message| prompt)?)(?:\s|$)/i
const stopLabel =
  /^(?:停止(?:生成|回答|回复)?|Stop(?: generating| generation)?)(?:\s|$)/i
const stopControls =
  '[aria-label], [title], [role="button"]:has(svg[data-icon="stop"]), button:has(svg[data-icon="stop"])'
const replies = "._3586175 .bubble-message-wrap .content"
const userTurns = [
  '._3586175 [data-message-author-role="user"]',
  '._3586175 [data-role="user"]',
  "._3586175 ._9663006"
]

function usableInput(element: Element): boolean {
  return (
    element instanceof HTMLTextAreaElement &&
    !element.disabled &&
    !element.readOnly &&
    !element.closest(
      '[role="dialog"], [role="search"], [aria-disabled="true"]'
    ) &&
    !/^\s*(?:搜索|Search)\s*$/i.test(element.placeholder) &&
    isVisible(element)
  )
}

function composer() {
  const input = Array.from(document.querySelectorAll(inputs)).find(usableInput)
  return (
    input?.closest('.b8f3fc3f, [data-testid="chat-composer"], form') ??
    input?.closest(".ds-scroll-area") ??
    input?.parentElement
  )
}

function isStop(element: Element): boolean {
  return (
    Boolean(composer()?.contains(element)) &&
    element.matches('button, [role="button"]') &&
    isUsableControl(element) &&
    (stopLabel.test(controlLabel(element)) ||
      Boolean(element.querySelector('svg[data-icon="stop"]')))
  )
}

function isSend(element: Element): boolean {
  const scope = composer()
  if (
    !scope?.contains(element) ||
    !element.matches('button, [role="button"], .ds-button--iconLabelPrimary') ||
    !isUsableControl(element) ||
    isStop(element)
  )
    return false
  if (sendLabel.test(controlLabel(element))) return true
  // 样本的主操作可能只有图标，仅在编辑区内恰好有一个可用的无标签主按钮时采用。
  if (!element.matches(".ds-button--iconLabelPrimary") || controlLabel(element))
    return false
  return (
    Array.from(scope.querySelectorAll(".ds-button--iconLabelPrimary")).filter(
      (item) => isUsableControl(item) && !controlLabel(item) && !isStop(item)
    ).length === 1
  )
}

function loggedOut(): boolean {
  if (/^\/sign_(?:in|up)\/?$/.test(location.pathname)) return true
  return Array.from(
    document.querySelectorAll('a[href^="/sign_in"], a[href^="/sign_up"]')
  ).some(isVisible)
}

createContentScript({
  provider: "deepseek",
  inputSelectors: [inputs],
  requireVisibleInput: true,
  inputFilter: usableInput,
  preserveExistingDraft: true,
  sendConfirmation: "single-activation",
  requireMatchingUserMessageForGenerationSignals: true,
  anchorSemanticResponsesAfterMatchingUserMessage: true,
  userMessageTracking: "semantic-count",
  userMessageSelectors: userTurns,
  userMessageText: readStructuredText,
  sendButtonSelectors: [
    'button[aria-label], [role="button"][aria-label], button[title], [role="button"][title]',
    ".ds-button--iconLabelPrimary",
    "button"
  ],
  sendButtonFilter: isSend,
  stopButtonSelectors: [stopControls],
  stopButtonFilter: isStop,
  responseSelectors: [replies, "._3586175 .bubble-message-wrap .ds-markdown"],
  responseFilter: (element) =>
    isVisible(element) &&
    !element.closest([...userTurns, ".thinking-region"].join(", ")),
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
    return account && composer() ? true : null
  },
  isThinking: () => {
    if (
      Array.from(composer()?.querySelectorAll(stopControls) ?? []).some(isStop)
    )
      return true
    const latest = Array.from(
      document.querySelectorAll("._3586175 .bubble-message-wrap")
    ).at(-1)
    return Array.from(
      latest?.querySelectorAll(
        '[aria-busy="true"], [role="progressbar"], .loading-dots'
      ) ?? []
    ).some(isVisible)
  },
  acknowledgeOnRequestStart: true,
  immediateSendAfterInsertion: true,
  sendConfirmationTimeoutMs: 30_000,
  streamWhileThinking: true,
  doneDelay: 4000
})
