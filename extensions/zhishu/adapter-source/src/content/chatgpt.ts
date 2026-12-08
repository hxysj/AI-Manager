import { createContentScript } from "./base"
import { readStructuredComposerText } from "./composerText"
import {
  CHATGPT_ACCOUNT_SELECTORS,
  CHATGPT_INPUT_SELECTORS,
  CHATGPT_LOGGED_OUT_SELECTORS,
  CHATGPT_RESPONSE_SELECTORS,
  CHATGPT_SEND_SELECTORS,
  CHATGPT_STOP_SELECTORS,
  CHATGPT_USER_MESSAGE_SELECTORS,
  chatGptComposerScope,
  chatGptResponseContentRoot,
  isChatGptResponseCandidate,
  isChatGptResponseComplete,
  isChatGptSendControl,
  isChatGptStopControl,
  isChatGptVisibleMessage,
  isUsableChatGptComposerInput
} from "./chatgptDom"

function hasVisibleElement(
  selectors: readonly string[],
  filter: (element: Element) => boolean = () => true
): boolean {
  return selectors.some((selector) =>
    Array.from(document.querySelectorAll(selector)).some((element) => {
      if (filter(element) === false) return false
      if (!(element instanceof HTMLElement)) return true
      const style = window.getComputedStyle(element)
      return (
        style.display !== "none" &&
        style.visibility !== "hidden" &&
        !(style.opacity !== "" && Number(style.opacity) === 0) &&
        element.getClientRects().length > 0
      )
    })
  )
}

function chatGptLoginStatus(): boolean | null {
  // Guests also have a composer. Require account UI as well as an editable input,
  // and reserve Sign in for explicit login/signup evidence.
  if (hasVisibleElement(CHATGPT_LOGGED_OUT_SELECTORS)) return false
  // The account menu can remain mounted inside a collapsed sidebar.
  if (
    CHATGPT_ACCOUNT_SELECTORS.some(
      (selector) => document.querySelectorAll(selector).length > 0
    ) &&
    hasVisibleElement(CHATGPT_INPUT_SELECTORS, isUsableChatGptComposerInput)
  )
    return true
  // Hydration, SPA remounts and unrecognized markup are unknown, not a logout.
  return null
}

createContentScript({
  provider: "chatgpt",
  preserveExistingDraft: true,
  readInputText: readStructuredComposerText,
  inputMatchesPrompt: (input, text) => {
    const expected = text.replace(/\r\n?/g, "\n")
    const actual = readStructuredComposerText(input).replace(/\r\n?/g, "\n")
    // Chrome 会用不换行空格保留富文本中的缩进，只在对应普通空格时视为一致。
    return (
      actual.replace(/\u00a0/g, (space, index) =>
        expected[index] === " " ? " " : space
      ) === expected
    )
  },
  sendConfirmation: "single-activation",

  // ChatGPT's prompt input (contenteditable div in 2026)
  inputSelectors: CHATGPT_INPUT_SELECTORS,
  requireVisibleInput: true,
  inputFilter: isUsableChatGptComposerInput,

  sendButtonSelectors: CHATGPT_SEND_SELECTORS,
  sendButtonFilter: isChatGptSendControl,
  sendButtonScope: chatGptComposerScope,
  userMessageSelectors: CHATGPT_USER_MESSAGE_SELECTORS,
  userMessageFilter: isChatGptVisibleMessage,
  userMessageKey: (message) =>
    message.closest("[data-turn-key]")?.getAttribute("data-turn-key") ||
    message
      .closest("[data-chatgpt-search-unit-key]")
      ?.getAttribute("data-chatgpt-search-unit-key") ||
    null,
  userMessageText: (message) => {
    const bubble = message.matches("[data-user-message-bubble]")
      ? message
      : (message.querySelector("[data-user-message-bubble]") ?? message)
    return (bubble as HTMLElement).innerText || bubble.textContent || ""
  },
  // 先确认本次提交的用户轮次，再从该轮次之后收集回复。
  requireMatchingUserMessageForGenerationSignals: true,
  anchorSemanticResponsesAfterMatchingUserMessage: true,

  // Response container — ChatGPT uses multiple assistant messages
  // (thinking messages + final response all share the same structure)
  responseSelectors: CHATGPT_RESPONSE_SELECTORS,
  responseFilter: isChatGptResponseCandidate,
  responseContentRoot: chatGptResponseContentRoot,
  prepareResponse: isChatGptResponseComplete,
  // ChatGPT can remount the latest assistant turn while it transitions from
  // streaming to complete. Compare semantic turn growth/text rather than DOM
  // element identity so a visible remounted response is still collected.
  responseTracking: "semantic-latest",

  stopButtonSelectors: CHATGPT_STOP_SELECTORS,
  stopButtonFilter: isChatGptStopControl,

  loginDetector: chatGptLoginStatus,
  loggedOutDetector: () => chatGptLoginStatus() === false,

  isThinking: () =>
    hasVisibleElement(CHATGPT_STOP_SELECTORS, isChatGptStopControl),

  // ChatGPT needs longer done delay because of multi-step thinking
  doneDelay: 3000,
  chunkDebounce: 800
})
