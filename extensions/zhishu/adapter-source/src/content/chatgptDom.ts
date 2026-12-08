import { isUsableControl, isVisible } from "./webChatDom"

interface ClosestCapableElement {
  id: string
  closest(selectors: string): unknown
  getAttribute(name: string): string | null
  matches?(selectors: string): boolean
  ownerDocument?: Document
}

interface QueryCapableContainer {
  querySelector(selectors: string): unknown
  querySelectorAll?(selectors: string): NodeListOf<Element>
}

interface ChatGptComposerElement extends ClosestCapableElement {
  tagName: string
  isContentEditable?: boolean
  disabled?: boolean
  readOnly?: boolean
}

interface ChatGptTurnElement {
  matches(selectors: string): boolean
  querySelector(selectors: string): unknown
}

export const CHATGPT_INPUT_SELECTORS = [
  "#prompt-textarea",
  '.ProseMirror[contenteditable="true"]',
  'div[contenteditable="true"][data-placeholder]'
]

export const CHATGPT_LOGGED_OUT_SELECTORS = [
  '[data-testid="login-button"]',
  '[data-testid="signup-button"]',
  'a[href^="/auth/login"]',
  'a[href^="/auth/signup"]'
]

export const CHATGPT_ACCOUNT_SELECTORS = [
  'button[data-testid="accounts-profile-button"]',
  'button[aria-label="Open profile menu"]',
  'button[aria-label="打开个人资料菜单"]'
]

export const CHATGPT_SEND_SELECTORS = [
  '[data-testid="send-button"]',
  "#composer-submit-button",
  'button[data-testid*="composer-send"]',
  'button[aria-label="Send prompt"]',
  'button[aria-label="Send"]',
  'button[type="submit"][aria-label="发送"]'
]

export const CHATGPT_STOP_SELECTORS = [
  '[data-testid="stop-button"]',
  '[data-testid="composer-stop-button"]',
  'button[aria-label="Stop generating"]',
  'button[aria-label="Stop streaming"]',
  'button[aria-label="Stop"]',
  'button[aria-label="停止"]',
  '[role="button"][aria-label="停止"]'
]

export const CHATGPT_USER_MESSAGE_SELECTORS = [
  '[data-message-author-role="user"]',
  "[data-user-message-bubble]"
]

const CURRENT_RESPONSE_BODY =
  "[data-chatgpt-assistant-response][data-final-response] > [data-response-body]"

export const CHATGPT_RESPONSE_SELECTORS = [
  '[data-message-author-role="assistant"]',
  '[data-testid="assistant-message"]',
  '[data-message-author-role="assistant"] .markdown',
  '[data-message-author-role="assistant"] .prose',
  '[data-testid="assistant-message"] .markdown',
  '[data-testid^="conversation-turn-"]',
  // Observed in the current signed-in web layout, which has no legacy
  // message-role or conversation-turn test IDs.
  '[data-markdown-text-style="assistant-message"]',
  CURRENT_RESPONSE_BODY
]

const EXPLICIT_COMPOSER_SELECTOR =
  '[data-testid*="composer"], form[data-type="unified-composer"], form[data-chatgpt-composer]'
const CONVERSATION_TURN_SELECTOR =
  '[data-turn-key], [data-chatgpt-search-unit-key], [data-message-author-role], [data-testid^="conversation-turn-"]'
const NON_COMPOSER_SELECTOR = [
  CONVERSATION_TURN_SELECTOR,
  "[data-user-message-bubble]",
  "article",
  "dialog",
  '[role="dialog"]',
  '[role="search"]',
  "nav",
  "aside",
  "[inert]",
  "[disabled]",
  "[readonly]",
  '[aria-disabled="true"]',
  '[aria-readonly="true"]',
  '[aria-hidden="true"]'
].join(", ")
const COMPOSER_ACTION_SELECTOR = [
  '[data-testid="send-button"]',
  "#composer-submit-button",
  'button[data-testid*="composer-send"]',
  '[data-testid="stop-button"]',
  '[data-testid="composer-stop-button"]'
].join(", ")

function isWithinChatGptComposer(element: ClosestCapableElement): boolean {
  if (element.closest(EXPLICIT_COMPOSER_SELECTOR)) return true
  const form = element.closest("form") as QueryCapableContainer | null
  return (
    Boolean(form?.querySelector(COMPOSER_ACTION_SELECTOR)) ||
    Array.from(
      form?.querySelectorAll?.('.ProseMirror[contenteditable="true"]') ?? []
    ).some(isUnmarkedChatGptComposer)
  )
}

function isUnmarkedChatGptComposer(element: ClosestCapableElement): boolean {
  const doc = element.ownerDocument
  if (
    !doc?.defaultView ||
    !element.matches?.('.ProseMirror[contenteditable="true"]') ||
    !element.closest("form") ||
    element.closest(NON_COMPOSER_SELECTOR)
  )
    return false

  // Empty composers can omit both the old markers and the Send button. Accept
  // only the sole visible editor outside message edits, dialogs and navigation.
  // A second candidate (including a marked composer) makes this fallback unsafe.
  const candidates = Array.from(
    doc.querySelectorAll(CHATGPT_INPUT_SELECTORS.join(", "))
  ).filter((candidate) => {
    if (candidate.closest(NON_COMPOSER_SELECTOR)) return false
    const style = doc.defaultView!.getComputedStyle(candidate)
    return (
      style.display !== "none" &&
      style.visibility !== "hidden" &&
      candidate.getClientRects().length > 0
    )
  })
  return candidates.length === 1 && candidates[0] === element
}

export function isChatGptComposerInput(
  element: ClosestCapableElement
): boolean {
  if (element.closest(NON_COMPOSER_SELECTOR)) return false
  if (element.id === "prompt-textarea" || isWithinChatGptComposer(element))
    return true
  // 中文对话页的主输入框可以通过编辑器标签识别。
  return Boolean(
    element.matches?.(
      'div.ProseMirror[contenteditable="true"][role="textbox"][aria-label="询问 ChatGPT"]'
    )
  )
}

export function isUsableChatGptComposerInput(element: Element): boolean {
  const input = element as Element & ChatGptComposerElement
  const editable =
    input.isContentEditable ||
    input.tagName === "TEXTAREA" ||
    input.tagName === "INPUT"
  // 前台模态窗口会阻断其外部的编辑器，即使其 contenteditable 属性仍在。
  const modal = element.ownerDocument.querySelector(
    'dialog:modal, [role="dialog"][aria-modal="true"]'
  )
  return (
    isChatGptComposerInput(input) &&
    isVisible(element) &&
    !(modal && isVisible(modal) && !modal.contains(element)) &&
    editable &&
    !input.disabled &&
    !input.readOnly &&
    !element.closest(
      '[inert], [disabled], [readonly], [data-disabled="true"], [aria-disabled="true"], [aria-readonly="true"], [aria-hidden="true"]'
    )
  )
}

export function chatGptComposerScope(element: Element): Element | null {
  return element.closest("form") ?? element.closest(EXPLICIT_COMPOSER_SELECTOR)
}

export function isChatGptSendControl(element: Element): boolean {
  return (
    isUsableControl(element) &&
    !element.matches(CHATGPT_STOP_SELECTORS.join(", "))
  )
}

export function isChatGptStopControl(element: Element): boolean {
  const scope = chatGptComposerScope(element)
  if (
    !scope ||
    !isUsableControl(element) ||
    element.closest(NON_COMPOSER_SELECTOR)
  )
    return false
  return (
    scope.matches(EXPLICIT_COMPOSER_SELECTOR) ||
    Array.from(scope.querySelectorAll(CHATGPT_INPUT_SELECTORS.join(", "))).some(
      (candidate) =>
        isChatGptComposerInput(candidate) &&
        chatGptComposerScope(candidate) === scope
    )
  )
}

export function isChatGptVisibleMessage(element: Element): boolean {
  // 保留滚出视口的历史轮次，过滤页面中隐藏的会话副本。
  return (
    isVisible(element) &&
    (element.checkVisibility?.({ checkOpacity: true }) ?? true)
  )
}

// ChatGPT sometimes places the assistant reply inside a conversation-turn wrapper,
// while older builds expose data-message-author-role directly. The outer wrapper
// is a safe fallback only when it demonstrably belongs to an assistant turn:
// a generic conversation-turn wrapper may contain a user prompt instead.
export function isChatGptAssistantResponseTurn(
  turn: ChatGptTurnElement
): boolean {
  return (
    turn.matches(
      '[data-message-author-role="assistant"], [data-testid="assistant-message"], [data-turn="assistant"], [data-role="assistant"]'
    ) ||
    Boolean(turn.querySelector('[data-message-author-role="assistant"]')) ||
    Boolean(
      turn.querySelector(
        '[data-testid="assistant-message"], [data-turn="assistant"], [data-role="assistant"]'
      )
    )
  )
}

export function chatGptResponseContentRoot(response: Element): Element {
  const body = response.querySelector(CURRENT_RESPONSE_BODY)
  if (body) return body
  if (response.matches('[data-testid^="conversation-turn-"]')) {
    // Do not serialize the surrounding turn's status/actions as answer text.
    return (
      response.querySelector(
        '[data-message-author-role="assistant"], [data-testid="assistant-message"], [data-turn="assistant"], [data-role="assistant"]'
      ) ?? response
    )
  }
  return response
}

export function isChatGptResponseCandidate(response: Element): boolean {
  if (!isChatGptVisibleMessage(response)) return false
  // 同一轮次同时挂载多个面板时，优先采用明确标为最终回答的正文。
  const body = response
    .closest("[data-turn-key]")
    ?.querySelector(CURRENT_RESPONSE_BODY)
  if (body && !response.contains(body) && !body.contains(response)) return false
  return (
    !response.matches('[data-testid^="conversation-turn-"]') ||
    isChatGptAssistantResponseTurn(response) ||
    Boolean(body)
  )
}

export function isChatGptResponseComplete(response: Element): boolean {
  const modernTurn = response.closest("[data-turn-key]")
  if (modernTurn) {
    // 完成态可以在轮次内，也可以在只包住本轮的外层。复制控件位于正文外。
    const state = response.closest("[data-talvt-turn-state]")
    if (
      state &&
      (modernTurn.contains(state) ||
        (state.contains(modernTurn) &&
          state.querySelectorAll("[data-turn-key]").length === 1))
    ) {
      return state.getAttribute("data-talvt-turn-state") === "complete"
    }
    return Boolean(
      modernTurn.querySelector(
        '.turn-action-controls button[aria-label="复制"], .turn-action-controls button[aria-label="Copy"], [data-testid="copy-turn-action-button"]'
      )
    )
  }
  const legacyTurn = response.closest('[data-testid^="conversation-turn-"]')
  return (
    !legacyTurn ||
    Boolean(legacyTurn.querySelector('[data-testid="copy-turn-action-button"]'))
  )
}
