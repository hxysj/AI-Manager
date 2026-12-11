import type { QianwenSettings } from "../shared/types"
import { createContentScript } from "./base"
import {
  readStructuredComposerText,
  composerMatchesPrompt
} from "./composerText"
import { extractResponseContent } from "./responseSerializer"
import { controlLabel, isUsableControl, isVisible } from "./webChatDom"

const inputSelector =
  '[role="textbox"][contenteditable="true"][data-placeholder="向千问提问"]'
const sendSelector = 'button[aria-label="发送消息"]'
const stopSelector = 'button[aria-label="停止回答"]'
const userSelector =
  ".message-list-container .chat-round .message-card-wrap.question"
const answerSelector = ".answer-common-card .qk-markdown"
const modelNames = ["Qwen-快速", "Qwen3.7-Max"] as const
const toolLabels = {
  "qwen-go-work": "千问Go!工作",
  video: "AI生视频",
  ppt: "PPT创作",
  image: "AI生图",
  code: "代码",
  translate: "翻译",
  writing: "AI写作",
  meeting: "录音纪要",
  gaokao: "千问高考",
  "audio-video": "音视频速读"
} as const

type StopState = { rounds: WeakSet<Element> }
const globalScope = window as unknown as Record<string, unknown>
const stopStateKey = "__zhishuQianwenStopState"
let stopState = globalScope[stopStateKey] as StopState | undefined
if (!stopState) {
  stopState = { rounds: new WeakSet<Element>() }
  const state = stopState
  document.addEventListener(
    "click",
    (event) => {
      const target = event.target
      if (!(target instanceof Element) || !target.closest(stopSelector)) return
      const round = Array.from(
        document.querySelectorAll(".message-list-container .chat-round")
      ).at(-1)
      if (round) state.rounds.add(round)
    },
    true
  )
  globalScope[stopStateKey] = stopState
}
const manuallyStoppedRounds = stopState.rounds

function visible(element: Element): boolean {
  return (
    isVisible(element) &&
    (element.checkVisibility?.({ checkOpacity: true }) ?? true)
  )
}

function composer(): HTMLElement | null {
  const candidates = Array.from(
    document.querySelectorAll<HTMLElement>(inputSelector)
  ).filter(
    (element) =>
      visible(element) &&
      element.isContentEditable &&
      !element.closest('[aria-hidden="true"], [inert], [disabled]')
  )
  return candidates.length === 1 ? candidates[0] : null
}

function roundFor(user: Element): Element | null {
  return user.closest(".chat-round")
}

function answerRoot(user: Element): Element | null {
  const round = roundFor(user)
  const roots = Array.from(
    round?.querySelectorAll(answerSelector) ?? []
  ).filter(visible)
  return roots.at(-1) ?? null
}

function hasCompletion(user: Element): boolean {
  const root = answerRoot(user)
  return Boolean(
    root?.classList.contains("qk-markdown-complete") &&
    root.querySelector(".qk-md-text.complete")
  )
}

function networkError(user: Element): boolean {
  const round = roundFor(user)
  return Boolean(
    round &&
    !round.querySelector(".answer-common-card") &&
    round.textContent?.includes("请求异常，请检查网络连接")
  )
}

function findExactControl(
  selector: string,
  label: string
): HTMLElement | undefined {
  return Array.from(document.querySelectorAll<HTMLElement>(selector)).find(
    (element) =>
      visible(element) &&
      element.textContent?.replace(/\s+/g, " ").trim() === label
  )
}

function pressedState(control: Element | undefined): boolean | undefined {
  if (!control) return undefined
  const value =
    control.getAttribute("aria-pressed") ??
    control.getAttribute("aria-selected")
  if (value === "true") return true
  if (value === "false") return false
  if (control.getAttribute("data-state") === "active") return true
  if (control.getAttribute("data-state") === "inactive") return false
  return undefined
}

async function waitFor(
  predicate: () => boolean,
  isActive: () => boolean,
  timeoutMs = 1400
): Promise<boolean> {
  const deadline = Date.now() + timeoutMs
  while (isActive() && Date.now() < deadline) {
    if (predicate()) return true
    await new Promise((resolve) => setTimeout(resolve, 50))
  }
  return isActive() && predicate()
}

async function selectModel(
  model: QianwenSettings["model"],
  isActive: () => boolean
): Promise<boolean> {
  const triggerSelector =
    'button[aria-haspopup], button[aria-expanded], [role="combobox"], button'
  const trigger = Array.from(
    document.querySelectorAll<HTMLElement>(triggerSelector)
  ).find(
    (element) =>
      visible(element) &&
      !element.matches('[role="option"], [role="menuitem"]') &&
      modelNames.some((name) => element.textContent?.trim() === name)
  )
  if (!trigger) return false
  if (trigger.textContent?.trim() === model) return true
  if (!isUsableControl(trigger)) return false
  trigger.click()
  let option: HTMLElement | undefined
  const found = await waitFor(() => {
    option = findExactControl(
      '[role="option"], [role="menuitem"], button',
      model
    )
    return Boolean(option && option !== trigger)
  }, isActive)
  if (!found || !option || !isUsableControl(option)) return false
  option.click()
  return waitFor(() => {
    const current = Array.from(
      document.querySelectorAll<HTMLElement>(triggerSelector)
    ).find(
      (element) =>
        visible(element) &&
        !element.matches('[role="option"], [role="menuitem"]') &&
        modelNames.some((name) => element.textContent?.trim() === name)
    )
    return current?.textContent?.trim() === model
  }, isActive)
}

async function setPressedMode(
  selector: string,
  label: string,
  enabled: boolean,
  isActive: () => boolean
): Promise<boolean> {
  const control = findExactControl(selector, label)
  if (!control) return false
  const current = pressedState(control)
  if (current === enabled) return true
  if (current === undefined || !isUsableControl(control)) return false
  control.click()
  return waitFor(
    () => pressedState(findExactControl(selector, label)) === enabled,
    isActive
  )
}

async function setConversationMode(
  mode: QianwenSettings["conversationMode"],
  isActive: () => boolean
): Promise<boolean> {
  const label = mode === "quick" ? "快速" : "千问Go!"
  return setPressedMode(
    '[role="tab"], button[aria-selected], button[aria-pressed]',
    label,
    true,
    isActive
  )
}

async function setToolMode(
  mode: QianwenSettings["toolMode"],
  isActive: () => boolean
): Promise<boolean> {
  const selector = 'button[aria-pressed], [role="button"][aria-pressed]'
  const active = Object.values(toolLabels)
    .map((label) => findExactControl(selector, label))
    .filter((control): control is HTMLElement => Boolean(control))
    .filter((control) => pressedState(control) === true)

  if (mode === "none") {
    for (const control of active) {
      if (!isUsableControl(control)) return false
      const label = control.textContent?.replace(/\s+/g, " ").trim() ?? ""
      control.click()
      if (
        !(await waitFor(
          () => pressedState(findExactControl(selector, label)) === false,
          isActive
        ))
      )
        return false
    }
    return true
  }

  const label = toolLabels[mode]
  if (!label) return false
  return setPressedMode(selector, label, true, isActive)
}

async function applyQianwenSettings(
  input: Element,
  settings: QianwenSettings,
  isActive: () => boolean
): Promise<boolean> {
  if (!isActive() || composer() !== input) return false
  if (!(await selectModel(settings.model, isActive))) return false
  if (!isActive() || composer() !== input) return false
  if (!(await setConversationMode(settings.conversationMode, isActive)))
    return false
  if (!isActive() || composer() !== input) return false
  if (
    !(await setPressedMode(
      'button[aria-pressed], [role="button"][aria-pressed]',
      "思考研究",
      settings.thinkingResearch,
      isActive
    ))
  )
    return false
  if (!isActive() || composer() !== input) return false
  return setToolMode(settings.toolMode, isActive)
}

async function injectQianwenPrompt(
  input: Element,
  text: string,
  isActive: () => boolean = () => true
): Promise<void> {
  const editor = input as HTMLElement
  if (!isActive() || composer() !== input) throw new Error("千问输入框已切换")
  editor.focus()
  editor.replaceChildren()
  // 先发送一次空输入事件，让 Slate/React 同步清空受控编辑器状态。
  editor.dispatchEvent(
    new InputEvent("input", {
      bubbles: true,
      inputType: "deleteContentBackward"
    })
  )
  await new Promise((resolve) => setTimeout(resolve, 0))
  if (!isActive() || composer() !== input) throw new Error("千问输入框已切换")
  const selection = window.getSelection()
  if (!selection) throw new Error("千问编辑器无法获得文本选区")
  const range = document.createRange()
  range.selectNodeContents(editor)
  selection.removeAllRanges()
  selection.addRange(range)
  const inserted =
    typeof document.execCommand === "function" &&
    document.execCommand("insertText", false, text)
  if (!inserted || !composerMatchesPrompt(editor, text)) {
    editor.textContent = text
    editor.dispatchEvent(
      new InputEvent("input", {
        bubbles: true,
        inputType: "insertText",
        data: text
      })
    )
  }
  if (!composerMatchesPrompt(editor, text))
    throw new Error("千问编辑器未回读到完整问题")
}

function loginDialogVisible(): boolean {
  return Array.from(
    document.querySelectorAll(
      'dialog[open], [role="dialog"], [aria-modal="true"]'
    )
  ).some(
    (element) =>
      visible(element) && /登录|扫码|验证码/.test(element.textContent ?? "")
  )
}

function hasLoginButton(): boolean {
  return Array.from(document.querySelectorAll("button")).some(
    (button) =>
      visible(button) &&
      button.textContent?.replace(/\s+/g, "").trim() === "登录"
  )
}

createContentScript({
  provider: "qianwen",
  inputSelectors: [inputSelector],
  requireVisibleInput: true,
  inputFilter: (element) =>
    element instanceof HTMLElement &&
    element.isContentEditable &&
    element.getAttribute("data-placeholder") === "向千问提问" &&
    visible(element),
  readInputText: readStructuredComposerText,
  inputMatchesPrompt: composerMatchesPrompt,
  injectInput: injectQianwenPrompt,
  sendButtonSelectors: [sendSelector],
  sendButtonFilter: (element) =>
    isUsableControl(element) && controlLabel(element).trim() === "发送消息",
  stopButtonSelectors: [stopSelector],
  stopButtonFilter: (element) =>
    isUsableControl(element) && controlLabel(element).trim() === "停止回答",
  userMessageSelectors: [userSelector],
  userMessageTracking: "semantic-count",
  userMessageFilter: visible,
  userMessageText: (element) =>
    readStructuredComposerText(
      element.querySelector(".question-text-card") ?? element
    ).replace(/\r\n?/g, "\n"),
  sendConfirmation: "single-activation",
  confirmTrackedSubmission: (user, input) => {
    const inputCleared = !input || !readStructuredComposerText(input).trim()
    const round = roundFor(user)
    return Boolean(
      inputCleared &&
      round &&
      (round.querySelector(".answer-common-card") || networkError(user))
    )
  },
  readTurnError: (user) =>
    networkError(user) ? "error.qianwen_send_network" : undefined,
  applyQianwenSettings,
  isResponseStopped: (user) => {
    const round = roundFor(user)
    return Boolean(round && manuallyStoppedRounds.has(round))
  },
  guestReady: () => Boolean(composer() && !loginDialogVisible()),
  loggedOutDetector: loginDialogVisible,
  loginDetector: () => {
    if (loginDialogVisible()) return false
    if (!composer()) return null
    // 千问访客可发送；登录按钮只用于区分访客与已登录，不阻断可用编辑器。
    return !hasLoginButton()
  },
  responseSelectors: [".chat-round " + answerSelector],
  responseFilter: (element) =>
    visible(element) && Boolean(element.closest(".chat-round")),
  responseTracking: "semantic-latest",
  requireMatchingUserMessageForGenerationSignals: true,
  anchorSemanticResponsesAfterMatchingUserMessage: true,
  readTurnResponse: (user) => {
    const root = answerRoot(user)
    return root ? extractResponseContent(root) : null
  },
  readTurnThinking: (user) => {
    const round = roundFor(user)
    const button = Array.from(round?.querySelectorAll("button") ?? []).find(
      (element) => element.textContent?.trim() === "已完成思考"
    )
    return (
      button?.parentElement?.textContent?.replace(/^已完成思考/, "").trim() ??
      ""
    )
  },
  readTurnDiagnostics: (user) => {
    const round = roundFor(user)
    return {
      userAnchorCount: 1,
      assistantRowCount:
        round?.querySelectorAll(".answer-common-card").length ?? 0,
      bodyRootCount: round?.querySelectorAll(answerSelector).length ?? 0
    }
  },
  readTurnStability: (user) => {
    const round = roundFor(user)
    const root = answerRoot(user)
    const stopVisible = Array.from(
      document.querySelectorAll(stopSelector)
    ).some(visible)
    return [
      round ?? user,
      root ?? "answer-not-mounted",
      root?.className ?? "",
      stopVisible ? "stop-visible" : "stop-hidden"
    ]
  },
  deferUnconfirmedCompletion: (user) => !user || !hasCompletion(user),
  isThinking: () =>
    Array.from(document.querySelectorAll(stopSelector)).some(visible),
  acknowledgeOnRequestStart: true,
  immediateSendAfterInsertion: true,
  sendConfirmationTimeoutMs: 30_000,
  streamWhileThinking: true,
  requireStableResponse: true,
  completeAfterIdle: true,
  doneDelay: 650,
  chunkDebounce: 300
})
