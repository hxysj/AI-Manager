import { createContentScript } from "./base"
import { focusWithoutScroll } from "./focusWithoutScroll"
import {
  GROK_ANCHOR_RESPONSES_AFTER_MATCHING_USER_MESSAGE,
  GROK_ASSISTANT_SELECTOR,
  GROK_ACCOUNT_SELECTORS,
  GROK_GUEST_SELECTORS,
  GROK_INPUT_SELECTORS,
  GROK_LOGGED_OUT_SELECTORS,
  GROK_REQUIRE_MATCHING_USER_MESSAGE_FOR_GENERATION_SIGNALS,
  GROK_REQUIRE_SAME_COMPOSER_FOR_CLEAR_CONFIRMATION,
  GROK_RESPONSE_SELECTORS,
  GROK_STOP_SELECTORS,
  GROK_TRANSCRIPT,
  isGrokComposerInput,
  isGrokGenerationActive,
  isGrokStopControl,
  isGrokSendControl,
  grokComposerMatches,
  readGrokComposerText,
  grokResponseContentRoots,
  isGrokAssistantResponseCandidate,
  grokGuestReady,
  grokLoginStatus,
  updateGrokTextControl
} from "./grokDom"
import { grokUserMessageKey, readGrokUserMessageText } from "./grokUserMessage"
import { extractResponseContent } from "./responseSerializer"
import {
  distinctSemanticResponseTurns,
  responsesFollowingAnchor
} from "./responseTracking"
import { isVisible as hasVisibleBox } from "./webChatDom"

const userMessage = '[data-testid="user-message"]'

function isVisible(element: Element): boolean {
  return (
    hasVisibleBox(element) &&
    element.checkVisibility?.({ checkOpacity: true }) !== false
  )
}

function queryAll(selectors: readonly string[]): Element[] {
  return Array.from(document.querySelectorAll(selectors.join(", ")))
}

let completionStatusAtRequestStart = ""
let completionStatusChangedSinceRequestStart = false

function inConversation(element: Element): boolean {
  // 新版主会话有独立滚动区，老布局继续使用原来的消息候选。
  const transcripts = queryAll([GROK_TRANSCRIPT])
  return (
    !transcripts.length ||
    transcripts.some(
      (transcript) => isVisible(transcript) && transcript.contains(element)
    )
  )
}

function turnElements(anchor: Element, selector: string): Element[] {
  const transcript = anchor.closest(GROK_TRANSCRIPT)
  const scope = transcript ?? document
  // 只看本轮用户气泡之后、下一条用户消息之前的可见节点。
  const nextUser = responsesFollowingAnchor<Element>(
    Array.from(scope.querySelectorAll(userMessage)).filter(
      (element) =>
        element.closest(GROK_TRANSCRIPT) === transcript && isVisible(element)
    ),
    anchor
  )[0]

  // Grok exposes the current assistant turn as rid in the URL and repeats that
  // identifier in response-{rid}, aria-labelledby and the heading ID. Prefer
  // this stable key over DOM-order matching whenever the page has published it.
  const rid = new URLSearchParams(location.search).get("rid")
  const ridRow =
    rid && /^[\w-]+$/.test(rid)
      ? document.getElementById(`response-${rid}`)
      : null
  if (ridRow && ridRow.closest(GROK_TRANSCRIPT) === transcript) {
    const assistant = ridRow.matches(GROK_ASSISTANT_SELECTOR)
      ? ridRow
      : ridRow.querySelector(GROK_ASSISTANT_SELECTOR)
    const headingId = `turn-heading-${rid}`
    const hasHeading = Boolean(
      assistant &&
      Array.from(assistant.querySelectorAll("[id]")).some(
        (element) => element.id === headingId
      )
    )
    const followsAnchor = Boolean(
      anchor.compareDocumentPosition(ridRow) & Node.DOCUMENT_POSITION_FOLLOWING
    )
    const precedesNextUser =
      !nextUser ||
      Boolean(
        ridRow.compareDocumentPosition(nextUser) &
        Node.DOCUMENT_POSITION_FOLLOWING
      )
    if (
      assistant?.getAttribute("aria-labelledby") === headingId &&
      hasHeading &&
      followsAnchor &&
      precedesNextUser
    ) {
      const exact = ridRow.matches(selector)
        ? [ridRow]
        : Array.from(ridRow.querySelectorAll(selector))
      const visible = exact.filter(
        (element) =>
          isVisible(element) && element.closest(GROK_TRANSCRIPT) === transcript
      )
      if (visible.length) return visible
    }
  }

  // Older Grok layouts do not publish rid; retain the verified user-anchor
  // fallback and stop at the next user message.
  return responsesFollowingAnchor<Element>(
    Array.from(scope.querySelectorAll(selector)),
    anchor
  ).filter(
    (element) =>
      isVisible(element) &&
      element.closest(GROK_TRANSCRIPT) === transcript &&
      (!nextUser ||
        Boolean(
          element.compareDocumentPosition(nextUser) &
          Node.DOCUMENT_POSITION_FOLLOWING
        ))
  )
}

function grokGenerationActive(anchor?: Element): boolean {
  return isGrokGenerationActive(
    queryAll(GROK_STOP_SELECTORS).filter(isGrokStopControl),
    anchor
      ? turnElements(anchor, GROK_ASSISTANT_SELECTOR)
      : queryAll([GROK_ASSISTANT_SELECTOR])
          .filter((turn) => inConversation(turn) && isVisible(turn))
          .slice(-1),
    isVisible,
    (turn) => {
      const streamingCandidates = [
        turn,
        ...Array.from(
          turn.querySelectorAll(
            '[data-streaming="true"], [data-is-streaming="true"]'
          )
        )
      ]
      const thinkingContainers = Array.from(
        turn.querySelectorAll(".thinking-container")
      ).filter(isVisible)
      return {
        streaming: streamingCandidates.some(
          (candidate) =>
            isVisible(candidate) &&
            (candidate.getAttribute("data-streaming") === "true" ||
              candidate.getAttribute("data-is-streaming") === "true")
        ),
        thinkingTexts: [
          ...thinkingContainers.map((container) => container.textContent ?? ""),
          ...readGrokStatusTexts()
        ]
      }
    }
  )
}

function hasVisibleComposer(): boolean {
  return queryAll(GROK_INPUT_SELECTORS).some(
    (element) => isVisible(element) && isGrokComposerInput(element)
  )
}

function hasVisibleAccountUi(): boolean {
  return queryAll(GROK_ACCOUNT_SELECTORS).some(isVisible)
}

function hasVisibleGuestLinks(): boolean {
  return queryAll(GROK_GUEST_SELECTORS).some(isVisible)
}

function readGrokStatusTexts(): string[] {
  const texts = queryAll(['[role="status"][aria-live="polite"]']).map(
    (status) => status.textContent ?? ""
  )
  if (texts.join("\\n") !== completionStatusAtRequestStart)
    completionStatusChangedSinceRequestStart = true
  return texts
}

function hasGrokCompletedStatus(): boolean {
  return readGrokStatusTexts().some((text) => text.includes("Grok 已完成回复"))
}

createContentScript({
  provider: "grok",

  inputSelectors: GROK_INPUT_SELECTORS,
  requireVisibleInput: true,
  inputFilter: isGrokComposerInput,
  readInputText: readGrokComposerText,
  inputMatchesPrompt: grokComposerMatches,

  sendButtonSelectors: [
    'button[data-testid="chat-submit"]',
    'button[aria-label="Submit"]',
    'form button[type="submit"]',
    'button[type="submit"]'
  ],
  sendButtonFilter: isGrokSendControl,

  userMessageSelectors: [userMessage],
  userMessageTracking: "semantic-key",
  userMessageKey: grokUserMessageKey,
  userMessageFilter: (element) => isVisible(element) && inConversation(element),
  userMessageText: readGrokUserMessageText,
  sendConfirmation: "single-activation",
  requireSameComposerForClearConfirmation:
    GROK_REQUIRE_SAME_COMPOSER_FOR_CLEAR_CONFIRMATION,

  responseSelectors: GROK_RESPONSE_SELECTORS,
  // Grok 可能替换助手气泡。确认本轮用户消息后，每次按当前 DOM 读取正文。
  responseTracking: "semantic-latest",
  requireMatchingUserMessageForGenerationSignals:
    GROK_REQUIRE_MATCHING_USER_MESSAGE_FOR_GENERATION_SIGNALS,
  anchorSemanticResponsesAfterMatchingUserMessage:
    GROK_ANCHOR_RESPONSES_AFTER_MATCHING_USER_MESSAGE,
  responseContentRoot: grokResponseContentRoots,
  readTurnResponse: (anchor) => {
    const responses = turnElements(
      anchor,
      GROK_RESPONSE_SELECTORS.join(", ")
    ).filter(isGrokAssistantResponseCandidate)
    const roots = distinctSemanticResponseTurns(responses).flatMap(
      grokResponseContentRoots
    )
    return (
      distinctSemanticResponseTurns(roots)
        .map((root) => extractResponseContent(root))
        .filter(Boolean)
        .join("\n\n") || null
    )
  },
  responseFilter: (element) =>
    isVisible(element) &&
    inConversation(element) &&
    isGrokAssistantResponseCandidate(element),

  stopButtonSelectors: GROK_STOP_SELECTORS,
  stopButtonFilter: isGrokStopControl,

  loginDetector: () =>
    grokLoginStatus(
      hasVisibleComposer(),
      grokGenerationActive(),
      hasVisibleAccountUi(),
      hasVisibleGuestLinks()
    ),
  guestReady: () =>
    grokGuestReady(
      hasVisibleComposer(),
      hasVisibleAccountUi(),
      hasVisibleGuestLinks()
    ),
  loginLossDelay: 2500,
  loggedOutDetector: () => queryAll(GROK_LOGGED_OUT_SELECTORS).some(isVisible),

  isThinking: grokGenerationActive,

  // Grok has both a native textarea and a ProseMirror editor. One native edit
  // is safer than synthetic DOM replacement: replacing React/ProseMirror-owned
  // nodes can look right for a frame, but React restores its state before Send.
  injectInput: async (
    el: Element,
    text: string,
    isActive: () => boolean = () => true
  ) => {
    completionStatusAtRequestStart = queryAll([
      '[role="status"][aria-live="polite"]'
    ])
      .map((status) => status.textContent ?? "")
      .join("\\n")
    completionStatusChangedSinceRequestStart = false
    const editor = el as HTMLElement
    focusWithoutScroll(editor)
    if (el instanceof HTMLTextAreaElement || el instanceof HTMLInputElement) {
      const prototype =
        el instanceof HTMLTextAreaElement
          ? window.HTMLTextAreaElement.prototype
          : window.HTMLInputElement.prototype
      const setter = Object.getOwnPropertyDescriptor(prototype, "value")?.set
      updateGrokTextControl(
        el,
        text,
        (value) => (setter ? setter.call(el, value) : (el.value = value)),
        (value) =>
          el.dispatchEvent(
            new InputEvent("input", {
              bubbles: true,
              inputType: "insertText",
              data: value
            })
          )
      )
      return
    }
    const selection = window.getSelection()
    if (!selection || typeof document.execCommand !== "function") {
      throw new Error("native contenteditable insertion unavailable")
    }
    const range = document.createRange()
    range.selectNodeContents(editor)
    selection.removeAllRanges()
    selection.addRange(range)
    const accepted = document.execCommand("insertText", false, text)
    // 等待 ProseMirror 完成替换，并核对输入框中的实际内容。
    const deadline = Date.now() + 4_000
    while (true) {
      if (!isActive())
        throw new Error("request cancelled during native editor reconciliation")
      if (grokComposerMatches(el, text)) return
      if (!editor.isConnected)
        throw new Error("editor remounted after native insertion")
      if (Date.now() >= deadline) break
      await new Promise<void>((resolve) => setTimeout(resolve, 50))
    }
    if (readGrokComposerText(el).trim()) {
      throw new Error("editor content changed after native insertion")
    }
    throw new Error(
      accepted
        ? "native editor lost the requested prompt"
        : "native editor did not accept the requested prompt"
    )
  },

  readTurnStability: (anchor) => [
    ...turnElements(anchor, GROK_ASSISTANT_SELECTOR),
    hasGrokCompletedStatus() ? "completed-status" : "completion-status-missing",
    queryAll(GROK_STOP_SELECTORS).some(
      (element) => isGrokStopControl(element) && isVisible(element)
    )
      ? "stop-visible"
      : "stop-hidden",
    ...turnElements(anchor, '[data-testid="response-footer-actions"]')
  ],
  // A stop disappearing with stable text is sufficient to return the captured
  // body, but without Grok's completed status it must not be presented as a
  // confirmed natural completion (e.g. the user manually stopped generation).
  isResponseCompletionUnconfirmed: () => {
    const completed = hasGrokCompletedStatus()
    const staleCompletionStatus =
      completionStatusAtRequestStart.includes("Grok 已完成回复") &&
      !completionStatusChangedSinceRequestStart
    return !completed || staleCompletionStatus
  },

  // Grok can pause for several seconds. Wait for stop to disappear and the body
  // plus turn state to remain unchanged before finalizing.
  doneDelay: 8000,
  completeAfterIdle: true,
  streamWhileThinking: true,
  logSubmissionDiagnostics: true,
  chunkDebounce: 600
})
