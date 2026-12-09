import { createContentScript } from "./base"
import { composerMatchesPrompt, readComposerText } from "./composerText"
import { distinctSemanticResponseTurns } from "./responseTracking"

const assistant = '[data-testid="assistant-message"]'
const user = '[data-testid="user-message"]'
const responseBody = '[data-perf-reply-text], [class*="font-claude-response"]'
const legacyResponseBody = ".font-claude-message"
const stopButtons = [
  'button[aria-label="Stop Response"]',
  'button[aria-label="Stop response"]',
  'button[aria-label="Stop"]',
  'button[aria-label="停止回應"]',
  'button[aria-label="停止"]'
]

function isVisible(element: Element): boolean {
  if (!(element instanceof HTMLElement)) return true
  const style = window.getComputedStyle(element)
  return (
    style.display !== "none" &&
    style.visibility !== "hidden" &&
    !(style.opacity !== "" && Number(style.opacity) === 0) &&
    element.getClientRects().length > 0
  )
}

function isUsableClaudeComposer(element: Element): boolean {
  const editable =
    element.getAttribute("contenteditable") === "true" ||
    (element as HTMLElement).isContentEditable
  if (!editable || !isVisible(element)) return false
  if (
    (element as HTMLInputElement).disabled ||
    element.getAttribute("aria-disabled") === "true"
  )
    return false
  if (element.closest('[inert], [aria-hidden="true"]')) return false
  // Claude's supported composer is ProseMirror. The fieldset fallback covers
  // the normal composer wrapper without accepting an arbitrary page editor.
  return (
    element.matches(
      '.ProseMirror[contenteditable="true"], [contenteditable="true"].ProseMirror'
    ) || Boolean(element.closest("fieldset"))
  )
}

function isClaudeSendControl(element: Element): boolean {
  if (!element.matches("button") || !isVisible(element)) return false
  if (
    (element as HTMLButtonElement).disabled ||
    element.getAttribute("aria-disabled") === "true"
  )
    return false
  const label = element.getAttribute("aria-label") ?? ""
  return (
    label === "Send Message" ||
    label === "Send message" ||
    label === "Send" ||
    Boolean(element.closest("fieldset"))
  )
}

createContentScript({
  provider: "claude",

  inputSelectors: [
    // ProseMirror editor used by Claude
    '.ProseMirror[contenteditable="true"]',
    '[contenteditable="true"].ProseMirror',
    "div.ProseMirror",
    // Fallback
    'fieldset div[contenteditable="true"]'
  ],
  requireVisibleInput: true,
  inputFilter: isUsableClaudeComposer,
  readInputText: readComposerText,
  inputMatchesPrompt: composerMatchesPrompt,
  sendConfirmation: "single-activation",
  responseTracking: "semantic-latest",
  userMessageSelectors: [user],
  userMessageFilter: isVisible,
  userMessageTracking: "semantic-count",
  requireMatchingUserMessageForGenerationSignals: true,
  anchorSemanticResponsesAfterMatchingUserMessage: true,

  sendButtonSelectors: [
    'button[aria-label="Send Message"]',
    'button[aria-label="Send message"]',
    'button[aria-label="Send"]',
    // The send button is often the last button in the input area
    'fieldset button[type="button"]:last-of-type'
  ],
  sendButtonFilter: isClaudeSendControl,

  responseSelectors: [
    assistant,
    `[data-test-render-count]:has(:is(${responseBody}))`,
    responseBody,
    legacyResponseBody
  ],
  responseFilter: (element) => isVisible(element) && !element.closest(user),
  responseContentRoot: (response) => {
    // 按助手轮次合并正文块，避免只读到最后一个文字段。
    if (response.matches(responseBody)) return response
    const blocks = Array.from(response.querySelectorAll(responseBody)).filter(
      isVisible
    )
    if (blocks.length) return distinctSemanticResponseTurns(blocks)
    if (response.matches(legacyResponseBody)) return response
    return distinctSemanticResponseTurns(
      Array.from(
        response.querySelectorAll(
          `[data-transcript-engine-root], ${legacyResponseBody}`
        )
      ).filter(isVisible)
    )
  },

  stopButtonSelectors: stopButtons,
  stopButtonFilter: isVisible,

  loginDetector: () => {
    // Missing markup can mean loading, navigation or usage gating, not logout.
    return document.querySelector('.ProseMirror[contenteditable="true"]') ||
      document.querySelector('[contenteditable="true"].ProseMirror')
      ? true
      : null
  },

  isThinking: () =>
    Array.from(
      document.querySelectorAll(
        ['[data-is-streaming="true"]', ...stopButtons].join(", ")
      )
    ).some(isVisible),
  streamWhileThinking: true,
  completeAfterIdle: true,

  // Custom input for ProseMirror — it needs special handling
  injectInput: async (el: Element, text: string) => {
    const editor = el as HTMLElement
    editor.focus()
    const selection = window.getSelection()
    const range = document.createRange()
    range.selectNodeContents(editor)
    selection?.removeAllRanges()
    selection?.addRange(range)
    const clipboard = new DataTransfer()
    clipboard.setData("text/plain", text)
    editor.dispatchEvent(
      new ClipboardEvent("paste", {
        clipboardData: clipboard,
        bubbles: true,
        cancelable: true
      })
    )
    await Promise.resolve()

    if (!composerMatchesPrompt(editor, text)) {
      editor.focus()
      range.selectNodeContents(editor)
      selection?.removeAllRanges()
      selection?.addRange(range)
      document.execCommand("insertText", false, text)
      editor.dispatchEvent(
        new InputEvent("input", {
          bubbles: true,
          inputType: "insertText",
          data: text
        })
      )
      await Promise.resolve()
    }

    if (!composerMatchesPrompt(editor, text)) {
      editor.replaceChildren()
      const paragraph = document.createElement("p")
      paragraph.textContent = text
      editor.appendChild(paragraph)
      editor.dispatchEvent(
        new InputEvent("input", {
          bubbles: true,
          inputType: "insertText",
          data: text
        })
      )
    }
  },

  doneDelay: 5000,
  chunkDebounce: 500
})
