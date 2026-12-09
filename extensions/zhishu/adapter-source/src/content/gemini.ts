import { createContentScript } from "./base"
import { readStructuredComposerText } from "./composerText"
import { injectGeminiInput, geminiComposerMatches } from "./geminiInput"
import { distinctSemanticResponseTurns } from "./responseTracking"
import {
  GEMINI_INPUT_SELECTORS,
  GEMINI_USER_MESSAGE_SELECTORS,
  GEMINI_SEND_SELECTORS,
  GEMINI_STOP_SELECTORS,
  isUsableGeminiComposerInput,
  isGeminiSendControl,
  isGeminiStopControl,
  isVisibleGeminiElement,
  readGeminiUserMessageText
} from "./geminiDom"

const responseHost = "model-response, .model-response"
const userMessages = GEMINI_USER_MESSAGE_SELECTORS.join(", ")
const responseIndicators =
  '.loading-indicator, .thinking-indicator, mat-progress-bar, [data-test-id="response-loading"]'

function hasVisibleElement(
  selectors: readonly string[],
  filter: (element: Element) => boolean = () => true
): boolean {
  return Array.from(document.querySelectorAll(selectors.join(", "))).some(
    (element) => isVisibleGeminiElement(element) && filter(element)
  )
}

createContentScript({
  provider: "gemini",

  inputSelectors: GEMINI_INPUT_SELECTORS,
  requireVisibleInput: true,
  inputFilter: (element) =>
    isVisibleGeminiElement(element) && isUsableGeminiComposerInput(element),
  readInputText: readStructuredComposerText,
  inputMatchesPrompt: geminiComposerMatches,
  sendConfirmation: "single-activation",
  userMessageSelectors: GEMINI_USER_MESSAGE_SELECTORS,
  userMessageFilter: isVisibleGeminiElement,
  userMessageTracking: "semantic-count",
  userMessageText: readGeminiUserMessageText,
  requireMatchingUserMessageForGenerationSignals: true,
  anchorSemanticResponsesAfterMatchingUserMessage: true,
  sendConfirmationTimeoutMs: 30_000,
  acknowledgeOnRequestStart: true,
  // The verified click must not wait on a timer: Chrome can defer timers in a
  // background provider tab, which otherwise leaves a valid draft unsent until
  // the user visits Gemini.
  immediateSendAfterInsertion: true,

  sendButtonSelectors: GEMINI_SEND_SELECTORS,
  sendButtonFilter: (element) =>
    isVisibleGeminiElement(element) && isGeminiSendControl(element),

  responseSelectors: [
    responseHost,
    // Gemini response containers
    ".model-response-text .markdown",
    ".model-response-text",
    "model-response .markdown",
    "model-response message-content",
    // Newer Gemini
    ".response-content .markdown",
    ".message-content[data-message-id]"
  ],
  responseFilter: (element) =>
    isVisibleGeminiElement(element) && !element.closest(userMessages),
  responseContentRoot: (response) => {
    if (!response.matches(responseHost)) return response
    const bodies = Array.from(
      response.querySelectorAll(
        "message-content, .model-response-text, .markdown"
      )
    ).filter(isVisibleGeminiElement)
    // 回复容器可以直接挂载正文，也可以分多个正文块流式更新。
    if (bodies.length) return distinctSemanticResponseTurns(bodies)
    const copy = response.cloneNode(true) as Element
    for (const element of copy.querySelectorAll(responseIndicators))
      element.remove()
    return copy
  },
  responseTracking: "semantic-latest",
  streamWhileThinking: true,
  completeAfterIdle: true,

  stopButtonSelectors: GEMINI_STOP_SELECTORS,
  stopButtonFilter: (element) =>
    isVisibleGeminiElement(element) && isGeminiStopControl(element),

  loginDetector: () => {
    // Missing markup can mean loading, navigation or usage gating, not logout.
    return hasVisibleElement(
      GEMINI_INPUT_SELECTORS,
      isUsableGeminiComposerInput
    )
      ? true
      : null
  },

  // Detect if Gemini is still generating (thinking indicator or stop button)
  isThinking: () => {
    // Gemini shows a loading/thinking indicator while generating
    if (hasVisibleElement([responseIndicators])) return true
    // Stop button visible during generation
    if (hasVisibleElement(GEMINI_STOP_SELECTORS, isGeminiStopControl))
      return true
    // Gemini's streaming dots
    if (hasVisibleElement([".response-streaming"])) return true
    return false
  },

  injectInput: injectGeminiInput,

  doneDelay: 4000,
  chunkDebounce: 600
})
