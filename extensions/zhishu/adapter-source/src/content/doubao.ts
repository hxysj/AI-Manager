import { createContentScript } from "./base"
import { focusWithoutScroll } from "./focusWithoutScroll"
import { readStructuredComposerText as readStructuredText } from "./composerText"
import { controlLabel, isUsableControl, isVisible } from "./webChatDom"

const inputRoot = "#input-engine-container"
const inputSelector = `${inputRoot} .tiptap.ProseMirror[contenteditable="true"]`
const actionArea = '[data-testid="chat_input_action_mode"]'
const sendControls = 'button, [role="button"]'
const turns =
  '[data-testid="union_message"] [data-testid="message-block-container"]'
const user = '[data-testid="send_message"]'
const assistant = '[data-testid="receive_message"]'
const body = '[data-testid="message_text_content"]'

function usableEditor(element: Element): boolean {
  return (
    element instanceof HTMLElement &&
    element.isContentEditable &&
    isVisible(element) &&
    !element.closest('[role="dialog"], [role="search"], [aria-disabled="true"]')
  )
}

function composer() {
  return Array.from(document.querySelectorAll(inputSelector))
    .find(usableEditor)
    ?.closest(inputRoot)
}

function inActionArea(element: Element): boolean {
  return (
    Boolean(composer()?.contains(element)) &&
    (Boolean(element.closest(actionArea)) ||
      element.matches(
        '[data-testid="chat_input_send_button"], [data-testid="chat_input_stop_button"]'
      ))
  )
}

function isStop(element: Element): boolean {
  return (
    inActionArea(element) &&
    isUsableControl(element) &&
    (element.matches('[data-testid="chat_input_stop_button"]') ||
      /^(?:停止(?:生成|回答|回复)?|Stop(?: generating| generation)?)(?:\s|$)/i.test(
        controlLabel(element)
      ))
  )
}

function isSend(element: Element): boolean {
  return (
    inActionArea(element) &&
    isUsableControl(element) &&
    !isStop(element) &&
    (element.matches('[data-testid="chat_input_send_button"]') ||
      /^(?:发送(?:消息)?|Send(?: message| prompt)?)(?:\s|$)/i.test(
        controlLabel(element)
      ))
  )
}

function loggedOut(): boolean {
  const dialogs = document.querySelectorAll('[role="dialog"]')
  if (
    Array.from(dialogs).some(
      (element) =>
        isVisible(element) &&
        (element.querySelector('[data-testid="login_agreement_check"]') ||
          element.textContent?.includes("登录以解锁更多功能"))
    )
  )
    return true
  return Array.from(
    document.querySelectorAll(
      '[data-testid="login_button"], header button, aside button, nav button'
    )
  ).some(
    (element) =>
      isVisible(element) &&
      /^(?:登录|登录豆包|立即登录)$/.test(controlLabel(element))
  )
}

function injectPrompt(element: Element, text: string): void {
  if (!usableEditor(element)) throw new Error("豆包编辑器当前不可用")
  const editor = element as HTMLElement
  focusWithoutScroll(editor)
  if (
    document.activeElement !== editor &&
    !editor.contains(document.activeElement)
  ) {
    throw new Error("豆包编辑器未获得焦点")
  }
  // 选中整个输入框，让 ProseMirror 用一次纯文本粘贴替换原草稿。
  const selection = window.getSelection()
  if (!selection) throw new Error("豆包编辑器无法选中文本")
  const range = document.createRange()
  range.selectNodeContents(editor)
  selection.removeAllRanges()
  selection.addRange(range)
  const clipboard = new DataTransfer()
  clipboard.setData("text/plain", text)
  editor.dispatchEvent(
    new ClipboardEvent("paste", {
      clipboardData: clipboard,
      bubbles: true,
      cancelable: true
    })
  )
}

createContentScript({
  provider: "doubao",
  inputSelectors: [inputSelector],
  requireVisibleInput: true,
  inputFilter: usableEditor,
  readInputText: readStructuredText,
  injectInput: injectPrompt,
  sendConfirmation: "single-activation",
  requireMatchingUserMessageForGenerationSignals: true,
  anchorSemanticResponsesAfterMatchingUserMessage: true,
  userMessageTracking: "semantic-count",
  userMessageSelectors: [`${turns} ${user}`, `${turns}${user}`],
  userMessageText: (element) =>
    readStructuredText(element.querySelector(body) ?? element),
  sendButtonSelectors: [sendControls],
  sendButtonFilter: isSend,
  stopButtonSelectors: [sendControls],
  stopButtonFilter: isStop,
  responseSelectors: [`${turns} ${assistant}`, `${turns}${assistant}`],
  responseFilter: isVisible,
  responseTracking: "semantic-latest",
  responseContentRoot: (response) =>
    Array.from(response.querySelectorAll(body))
      .filter(
        (element) =>
          !element.closest(
            '.message-action-bar, .free-plan-cta, [data-testid="free_plan_cta"], [data-testid*="reasoning"], [data-testid*="thinking"], [data-testid*="source"]'
          )
      )
      .map((element) => {
        const copy = element.cloneNode(true) as Element
        for (const extra of copy.querySelectorAll(
          '.message-action-bar, [data-testid="free_plan_cta"], [data-testid*="reasoning"], [data-testid*="thinking"], [data-testid*="source"]'
        ))
          extra.remove()
        return copy
      }),
  loggedOutDetector: loggedOut,
  loginDetector: () => {
    if (loggedOut()) return false
    const account = Array.from(
      document.querySelectorAll(
        '[data-testid="user_avatar"], [data-testid="user_menu"], [data-testid="sidebar_user_info"], [aria-label="用户菜单"], [aria-label="账户设置"]'
      )
    ).some(isVisible)
    const existingChat = Boolean(
      document.querySelector(`${turns} ${user}, ${turns}${user}`) &&
      document.querySelector(`${turns} ${assistant}, ${turns}${assistant}`)
    )
    return composer() && (account || existingChat) ? true : null
  },
  isThinking: () => {
    const scope = composer()
    if (
      Array.from(scope?.querySelectorAll(sendControls) ?? []).some(isStop) ||
      Array.from(
        scope?.querySelectorAll(
          `${actionArea}[aria-busy="true"], ${actionArea} [aria-busy="true"]`
        ) ?? []
      ).some(isVisible)
    )
      return true
    const latest = Array.from(document.querySelectorAll(turns)).at(-1)
    return Boolean(
      latest &&
      Array.from(latest.querySelectorAll(".render-text-loading")).some(
        isVisible
      )
    )
  },
  acknowledgeOnRequestStart: true,
  immediateSendAfterInsertion: true,
  sendConfirmationTimeoutMs: 30_000,
  streamWhileThinking: true,
  doneDelay: 4000
})
