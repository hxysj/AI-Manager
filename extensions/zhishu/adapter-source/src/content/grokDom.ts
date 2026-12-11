import { isVisible } from "./webChatDom"

interface ClosestCapableElement {
  disabled?: boolean
  readOnly?: boolean
  getAttribute(name: string): string | null
  closest(selectors: string): unknown
  matches?(selectors: string): boolean
}

interface QueryCapableContainer {
  querySelector(selectors: string): unknown
}

export interface GrokAssistantSignals {
  streaming: boolean
  thinkingTexts: readonly string[]
}

export const GROK_INPUT_SELECTORS = [
  '[data-testid="chat-input"] .tiptap.ProseMirror[contenteditable="true"][role="textbox"][data-query-bar-editor]',
  '[data-query-bar-editor][contenteditable="true"][role="textbox"]',
  '[data-testid="chat-input"] textarea[aria-label="Ask Grok anything"]',
  'textarea[aria-label="Ask Grok anything"]',
  '[data-testid="chat-input"] textarea',
  '[data-testid="chat-input"] .ProseMirror[contenteditable="true"]',
  '[data-testid="chat-input"] [contenteditable="true"]',
  '.ProseMirror[contenteditable="true"]'
]

// Grok guest pages expose sign-in links but remain usable until an explicit
// paywall is shown after submission.
export const GROK_GUEST_SELECTORS = [
  'a[href^="/sign-in"]',
  'a[href^="/sign-up"]'
]
export const GROK_ACCOUNT_SELECTORS = [
  'button[aria-label*="账户菜单"]',
  '[role="complementary"][aria-label="应用导航"]',
  'aside[aria-label="应用导航"]'
]
export const GROK_LOGGED_OUT_SELECTORS = [
  '[data-testid="anon-paywall-sign-up-card"]'
]

export const GROK_STOP_SELECTORS = [
  '[data-testid="composer-stop"]',
  'button[data-testid="chat-stop"]',
  'button[data-testid="chat-stop-button"]',
  'button[aria-label="Stop"]',
  'button[aria-label="Stop generating"]',
  'button[aria-label="Stop response"]'
]

export const GROK_REQUIRE_SAME_COMPOSER_FOR_CLEAR_CONFIRMATION = true
export const GROK_REQUIRE_MATCHING_USER_MESSAGE_FOR_GENERATION_SIGNALS = true
export const GROK_ANCHOR_RESPONSES_AFTER_MATCHING_USER_MESSAGE = true
export const GROK_TRANSCRIPT =
  '[data-testid="chat-transcript-scroller"][role="log"]'
const assistantMessage = '[data-testid="assistant-message"]'
const responseMarkdown = '[data-response-markdown="true"]'
const legacyMarkdown = ".response-content-markdown"
const responseUi =
  '.thinking-container, [data-testid="conversation-trace-slot"]'
export const GROK_ASSISTANT_SELECTOR = `${assistantMessage}, .message-bubble.assistant`
export const GROK_RESPONSE_SELECTORS = [
  assistantMessage,
  `${assistantMessage} ${responseMarkdown}`,
  legacyMarkdown,
  ".message-bubble.assistant"
]

export function isGrokComposerInput(element: ClosestCapableElement): boolean {
  if (
    element.disabled ||
    element.readOnly ||
    element.getAttribute("disabled") !== null ||
    element.getAttribute("readonly") !== null ||
    element.getAttribute("aria-disabled") === "true" ||
    element.getAttribute("contenteditable") === "false"
  )
    return false
  return (
    element.getAttribute("aria-label") === "Ask Grok anything" ||
    element.getAttribute("aria-label") === "向 Grok 发送消息" ||
    element.getAttribute("data-query-bar-editor") !== null ||
    Boolean(element.closest('[data-testid="chat-input"]')) ||
    Boolean(element.matches?.('.ProseMirror[contenteditable="true"]'))
  )
}

export function isGrokSendControl(element: ClosestCapableElement): boolean {
  if (element.getAttribute("data-testid") === "chat-submit") return true
  if (element.closest('[data-testid="chat-input"]')) return true
  const form = element.closest("form") as QueryCapableContainer | null
  return Boolean(
    form?.querySelector(
      '[data-testid="chat-input"], textarea[aria-label="Ask Grok anything"], .ProseMirror[contenteditable="true"]'
    )
  )
}

export function isGrokStopControl(element: ClosestCapableElement): boolean {
  const form = element.closest("form") as QueryCapableContainer | null
  if (element.getAttribute("data-testid") === "composer-stop")
    return Boolean(form?.querySelector('[data-testid="chat-input"]'))
  if (element.closest('[data-testid="chat-input"]')) return true
  return Boolean(
    form?.querySelector(
      '[data-testid="chat-input"], textarea[aria-label="Ask Grok anything"], .ProseMirror[contenteditable="true"]'
    )
  )
}

export function isGrokGenerationActive<T>(
  stopControls: readonly T[],
  assistantTurns: readonly T[],
  isVisible: (element: T) => boolean,
  readAssistantSignals: (turn: T) => GrokAssistantSignals
): boolean {
  if (stopControls.some(isVisible)) return true

  return assistantTurns.some((turn) => {
    if (!isVisible(turn)) return false
    const signals = readAssistantSignals(turn)
    return signals.streaming || signals.thinkingTexts.some(isActiveThinkingText)
  })
}

export function updateGrokTextControl(
  control: { value: string },
  text: string,
  setNativeValue: (value: string) => void,
  dispatchInput: (value: string) => void
): void {
  setNativeValue(text)
  dispatchInput(text)
}

/**
 * Read the same visual/editor content used for send verification. ProseMirror
 * renders paragraphs as DOM blocks: textContent concatenates them while
 * innerText adds layout line breaks. Both are legitimate representations of
 * the exact typed prompt, so compare their formatting without discarding
 * significant spaces inside quoted text.
 */
export function readGrokComposerText(input: Element): string {
  if (input.tagName === "TEXTAREA" || input.tagName === "INPUT")
    return (input as HTMLTextAreaElement).value
  const editor = input as HTMLElement
  return editor.innerText || editor.textContent || ""
}

export function grokComposerMatches(input: Element, expected: string): boolean {
  const normalizeEndings = (value: string) => value.replace(/\r\n?/g, "\n")
  const visual = normalizeEndings(readGrokComposerText(input))
  if (input.tagName === "TEXTAREA" || input.tagName === "INPUT")
    return visual === normalizeEndings(expected)
  const raw = normalizeEndings(input.textContent ?? "")
  return (
    normalizedComposerText(visual) === normalizedComposerText(expected) ||
    normalizedComposerText(raw) === normalizedComposerText(expected)
  )
}

// Layout whitespace can differ between a ProseMirror editor's innerText and
// textContent. Preserve literal whitespace inside quoted strings, and never
// remove content characters or ignore differences between words.
function normalizedComposerText(value: string): string {
  const literals =
    /"(?:\\.|[^"\\])*"|(?<![\p{L}\p{N}_])'(?:\\.|[^'\\])*'(?![\p{L}\p{N}_])/gu
  let result = ""
  let end = 0
  for (const match of value.matchAll(literals)) {
    result += value.slice(end, match.index).replace(/\s+/g, " ") + match[0]
    end = match.index + match[0].length
  }
  return (result + value.slice(end).replace(/\s+/g, " ")).trim()
}

export function grokResponseContentRoots(response: Element): Element[] {
  if (response.matches(`${responseMarkdown}, ${legacyMarkdown}`))
    return [response]

  // 新版助手行也可能只挂载通用 Markdown 容器。
  for (const selector of [responseMarkdown, legacyMarkdown, ".markdown"]) {
    const roots = Array.from(response.querySelectorAll(selector)).filter(
      (element) =>
        isVisible(element) &&
        element.checkVisibility?.({ checkOpacity: true }) !== false &&
        !element.closest(responseUi) &&
        (Boolean(element.textContent?.trim()) ||
          Boolean(element.querySelector("img, canvas, video")))
    )
    if (roots.length) return roots
  }
  return response.closest(GROK_TRANSCRIPT) ? [] : [response]
}

export function isGrokAssistantResponseCandidate(response: Element): boolean {
  // Both user and assistant bubbles use response-content-markdown. A fallback
  // match inside the newly accepted user bubble is still the prompt, not a reply.
  if (
    response.closest(
      `[data-testid="user-message"], [data-message-author-role="user"], .message-bubble.user, ${responseUi}`
    )
  )
    return false
  // 新版助手轮次可能先挂载仅包含标题和思考状态的空壳。
  if (response.closest(GROK_TRANSCRIPT)) {
    if (response.matches(GROK_ASSISTANT_SELECTOR))
      return grokResponseContentRoots(response).length > 0
    return Boolean(response.closest(GROK_ASSISTANT_SELECTOR))
  }
  return true
}

export function grokLoginStatus(
  hasVisibleComposer: boolean,
  hasVisibleGenerationUi: boolean,
  hasVisibleAccountUi: boolean,
  hasVisibleGuestLinks: boolean
): boolean | null {
  if (hasVisibleAccountUi) return true
  // Guest links coexist with a usable composer; leave authentication unknown
  // and let guestReady report that the page can still accept messages.
  if (hasVisibleGuestLinks) return null
  return hasVisibleComposer || hasVisibleGenerationUi ? true : null
}

export function grokGuestReady(
  hasVisibleComposer: boolean,
  hasVisibleAccountUi: boolean,
  hasVisibleGuestLinks: boolean
): boolean {
  return hasVisibleComposer && hasVisibleGuestLinks && !hasVisibleAccountUi
}

function isActiveThinkingText(text: string): boolean {
  return (
    (text.includes("Thinking") && !text.includes("Thought for")) ||
    /重新连接|正在思考|等待回复|正在处理中|规划下一步行动|撰写/.test(text)
  )
}
