import type { QianwenSettings } from "../shared/types"
import { qianwenSupportsThinking } from "../shared/types"
import { createContentScript } from "./base"
import {
  readStructuredComposerText,
  composerMatchesPrompt
} from "./composerText"
import { extractResponseContent } from "./responseSerializer"
import { controlLabel, isUsableControl, isVisible } from "./webChatDom"

const inputSelector =
  '[role="textbox"][contenteditable="true"][data-slate-editor="true"], [role="textbox"][contenteditable="true"][data-placeholder="向千问提问"]'
const sendSelector = 'button[aria-label="发送消息"]'
const stopSelector = 'button[aria-label="停止回答"]'
const userSelector =
  ".message-list-container .chat-round .message-card-wrap.question"
const answerSelector = ".answer-common-card .qk-markdown"
const modelNames = ["Qwen-快速", "Qwen3.7-Max"] as const
// 实测（2026-12-14，Chrome 158）：千问的模型入口是
// <div type="button" aria-haspopup="dialog" aria-label="Qwen-快速">，不是 button；
// 点开后是 radix 弹层 [data-radix-popper-content-wrapper] > [role="dialog"]，
// 选项是没有 role 的可点击 div（class 含 cursor-pointer），文本为「名称+说明」。
// 因此不能按 listbox/menu 的 ARIA 语义实现，只能按 aria-haspopup + 文本前缀查找。
const modelTriggerSelector =
  '[aria-haspopup], [role="combobox"], button[aria-expanded]'
const modelPopupSelector =
  '[data-radix-popper-content-wrapper] [role="dialog"], [role="dialog"]'
const modelOptionSelector = [
  "button",
  '[role="option"]',
  '[role="menuitem"]',
  '[role="radio"]',
  '[role="button"]',
  '[type="button"]',
  '[class*="cursor-pointer"]'
].join(", ")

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

function normalizedControlLabels(element: Element): string[] {
  return [
    controlLabel(element),
    element.textContent ?? "",
    element.getAttribute("aria-label") ?? ""
  ]
    .map((value) => value.replace(/\s+/g, " ").trim())
    .filter(Boolean)
}

function matchesControlLabel(element: Element, label: string): boolean {
  const expected = label.replace(/\s+/g, " ").trim()
  return normalizedControlLabels(element).some(
    (value) =>
      value === expected ||
      value.startsWith(expected + " ") ||
      value.startsWith(expected + "模式") ||
      value.startsWith(expected + "（") ||
      value.startsWith(expected + "(")
  )
}

function findExactControl(
  selector: string,
  label: string
): HTMLElement | undefined {
  return Array.from(document.querySelectorAll<HTMLElement>(selector)).find(
    (element) => visible(element) && matchesControlLabel(element, label)
  )
}

function pressedState(control: Element | undefined): boolean | undefined {
  if (!control) return undefined
  const ancestors: Element[] = []
  let current: Element | null = control
  for (let depth = 0; current && depth < 5; depth++) {
    ancestors.push(current)
    current = current.parentElement
  }

  const states: boolean[] = []
  for (const element of ancestors) {
    for (const attribute of [
      "aria-pressed",
      "aria-selected",
      "aria-checked",
      "data-state",
      "data-active",
      "data-selected",
      "data-checked",
      "aria-current"
    ]) {
      const value = element.getAttribute(attribute)?.toLowerCase()
      if (
        value === "true" ||
        value === "active" ||
        value === "checked" ||
        value === "on" ||
        value === "page"
      )
        states.push(true)
      else if (
        value === "false" ||
        value === "inactive" ||
        value === "unchecked" ||
        value === "off"
      )
        states.push(false)
    }
    if (
      Array.from(element.classList).some((name) =>
        /(?:^|[-_])(active|selected|checked|current)(?:$|[-_])/i.test(name)
      )
    )
      states.push(true)
  }

  const selectedChild = control.querySelector(
    '[aria-pressed="true"], [aria-selected="true"], [aria-checked="true"], [data-state="active"], [data-state="checked"], .active, .selected, .is-active, .is-selected'
  )
  if (selectedChild) states.push(true)
  if (states.includes(true)) return true
  if (states.includes(false)) return false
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

function normalizedText(element: Element): string {
  return (element.textContent ?? "").replace(/\s+/g, " ").trim()
}

function findModelOption(
  model: string,
  trigger: HTMLElement
): HTMLElement | undefined {
  // 模型弹层内每个选项是「名称 + 说明」的可点击容器，文本以模型名开头；
  // 取文本最短的匹配节点，避免点到包含全部选项的弹层。
  const popup = Array.from(
    document.querySelectorAll<HTMLElement>(modelPopupSelector)
  ).find(
    (element) =>
      visible(element) &&
      normalizedText(element).includes("模型") &&
      normalizedText(element).includes(model)
  )
  const root: ParentNode = popup ?? document
  return Array.from(root.querySelectorAll<HTMLElement>(modelOptionSelector))
    .filter(
      (element) =>
        visible(element) &&
        element !== trigger &&
        !element.contains(trigger) &&
        normalizedText(element).startsWith(model)
    )
    .sort((a, b) => normalizedText(a).length - normalizedText(b).length)[0]
}

async function selectModel(
  model: QianwenSettings["model"],
  isActive: () => boolean
): Promise<boolean> {
  const findModelTrigger = () =>
    Array.from(
      document.querySelectorAll<HTMLElement>(modelTriggerSelector)
    ).find(
      (element) =>
        visible(element) &&
        modelNames.some((name) => matchesControlLabel(element, name))
    )
  const trigger = findModelTrigger()
  if (!trigger) return false
  if (matchesControlLabel(trigger, model)) return true
  if (!isUsableControl(trigger)) return false
  trigger.click()
  let option: HTMLElement | undefined
  const found = await waitFor(() => {
    option = findModelOption(model, trigger)
    return Boolean(option)
  }, isActive)
  if (!found || !option || !isUsableControl(option)) return false
  option.click()
  return waitFor(() => {
    const current = findModelTrigger()
    return current ? matchesControlLabel(current, model) : false
  }, isActive)
}

async function setPressedMode(
  selector: string,
  label: string,
  enabled: boolean,
  isActive: () => boolean
): Promise<boolean> {
  const control = findExactControl(selector, label)
  // 页面改版可能把开关收进菜单；要求关闭时视为已满足，要求开启时必须找到控件。
  if (!control) return !enabled
  const current = pressedState(control)
  if (current === enabled) return true

  if (current === undefined) {
    const group = control.parentElement
    const siblingSelected = Array.from(
      group?.querySelectorAll<HTMLElement>(
        'button, [role="button"], [role="tab"], [role="radio"]'
      ) ?? []
    ).some((item) => item !== control && pressedState(item) === true)
    if (!enabled && !siblingSelected) {
      // 无可读状态时不盲目点击关闭开关；保留网页默认关闭状态。
      return true
    }
  }
  if (!isUsableControl(control)) return false
  control.click()
  const verified = await waitFor(
    () => pressedState(findExactControl(selector, label)) === enabled,
    isActive
  )
  // 部分千问版本仅用视觉样式表示按钮状态，不暴露 ARIA/data-state。
  if (!verified && isActive()) {
    const latest = findExactControl(selector, label)
    return Boolean(latest && pressedState(latest) === undefined)
  }
  return verified
}
async function applyQianwenSettings(
  input: Element,
  settings: QianwenSettings,
  isActive: () => boolean
): Promise<boolean> {
  if (!isActive() || composer() !== input) return false
  if (!(await selectModel(settings.model, isActive))) return false
  if (!isActive() || composer() !== input) return false
  // Qwen3.7-Max 没有「思考研究」能力：按钮仍在 DOM 里、也不是 disabled，
  // 但点击后 aria-pressed 永远是 false（实测 2026-12-14）。
  // 此时不能按「必须切换成功」处理，否则每次 Max 请求都会报
  // error.qianwen_mode_unconfirmed；直接跳过该设置即可。
  if (!qianwenSupportsThinking(settings.model)) {
    return isActive() && composer() === input
  }
  if (
    !(await setPressedMode(
      'button, [role="button"]',
      "思考研究",
      settings.thinkingResearch,
      isActive
    ))
  )
    return false
  return isActive() && composer() === input
}

function selectEditorContents(editor: HTMLElement): void {
  const selection = window.getSelection()
  if (!selection) throw new Error("千问编辑器无法获得文本选区")
  const range = document.createRange()
  range.selectNodeContents(editor)
  selection.removeAllRanges()
  selection.addRange(range)
}

function slateAcceptedPrompt(editor: HTMLElement, text: string): boolean {
  // 必须同时满足两点，否则会把「只改了 DOM、没进 React」的写入当成成功：
  // 1. 结构化读取的文本与目标一致；
  // 2. Slate 真的渲染了 data-slate-string（纯 DOM 写入不会产生该节点）。
  // 不能只用 querySelector 判断存在性，否则编辑器里残留任意一个
  // data-slate-string 时，文本不匹配也会被误判为成功。
  if (!composerMatchesPrompt(editor, text)) return false
  const leaves = Array.from(
    editor.querySelectorAll<HTMLElement>('[data-slate-string="true"]')
  ).filter((element) => !element.closest('[data-slate-placeholder="true"]'))
  if (!leaves.length) return false
  // 按段落聚合再比对：空行在 Slate 里是 <br>，不会产生 data-slate-string，
  // 直接用 "\n" 拼接会少行，导致多行文本永远判失败。
  const rendered = Array.from(
    editor.querySelectorAll<HTMLElement>("[data-slate-node='element']")
  )
    .map((paragraph) =>
      Array.from(paragraph.querySelectorAll('[data-slate-string="true"]'))
        .map((leaf) => leaf.textContent ?? "")
        .join("")
    )
    .join("\n")
  const normalize = (value: string) =>
    value.replace(/\r\n?/g, "\n").replace(/\n+$/, "")
  if (normalize(rendered) === normalize(text)) return true
  // 结构异常时退回到「所有 string 叶子拼接」再比一次。
  const flattened = normalize(
    leaves.map((element) => element.textContent ?? "").join("\n")
  )
  return flattened === normalize(text)
}

async function injectQianwenPrompt(
  input: Element,
  text: string,
  isActive: () => boolean = () => true
): Promise<void> {
  const editor = input as HTMLElement
  if (!isActive() || composer() !== input) throw new Error("千问输入框已切换")
  editor.focus()
  // 重试/恢复可能再次进入这里；文本已经正确时直接复用，避免追加成两份。
  if (slateAcceptedPrompt(editor, text)) return
  selectEditorContents(editor)
  // 等 Slate 把 DOM 选区同步到自己的模型选区。同步前派发 beforeinput 会插到
  // 旧光标（通常是末尾），重试时就会出现「你好你好」这种追加。
  await new Promise((resolve) => setTimeout(resolve, 150))
  if (!isActive() || composer() !== input) throw new Error("千问输入框已切换")

  const accepted = () =>
    isActive() && composer() === input && slateAcceptedPrompt(editor, text)

  // 首选 Slate 的受控插入路径：beforeinput 会被 Slate 接管并写回模型。
  // 不能先 replaceChildren，否则会破坏 data-slate-node 结构，后续输入只改
  // DOM、不进 React 状态，发送按钮会一直保持 disabled。
  const beforeInput = new InputEvent("beforeinput", {
    bubbles: true,
    cancelable: true,
    inputType: "insertText",
    data: text
  })
  const notHandled = editor.dispatchEvent(beforeInput)
  // Slate 已接管（preventDefault）时不要再补发 input，部分版本会因此插入两次。
  if (notHandled)
    editor.dispatchEvent(
      new InputEvent("input", {
        bubbles: true,
        inputType: "insertText",
        data: text
      })
    )
  // Slate 的提交是异步的：beforeinput 派发后编辑器可能仍显示 placeholder，
  // 需要等它真正渲染出 data-slate-string，不能按 800ms 直接判失败。
  if (await waitFor(accepted, isActive, 3000)) return

  // 回退：Slate 的 paste 处理器同样会把纯文本写回编辑器模型。
  if (slateAcceptedPrompt(editor, text)) return
  try {
    selectEditorContents(editor)
    await new Promise((resolve) => setTimeout(resolve, 150))
    const data = new DataTransfer()
    data.setData("text/plain", text)
    editor.dispatchEvent(
      new ClipboardEvent("paste", {
        bubbles: true,
        cancelable: true,
        clipboardData: data
      })
    )
  } catch {
    // 环境不支持构造 ClipboardEvent 时直接报错。
  }
  if (await waitFor(accepted, isActive, 1500)) return

  throw new Error("千问编辑器未接收问题")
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

function hasGuestLoginEntry(): boolean {
  return Array.from(
    document.querySelectorAll<HTMLElement>("button, a, [role='button']")
  ).some((element) => {
    if (!visible(element)) return false
    const label = controlLabel(element).replace(/\s+/g, "").trim()
    return /登录|注册|sign\s?in|log\s?in/i.test(label)
  })
}
// 千问的风控验证由阿里 baxia 在请求链路上按需注入（实测 2026-12-14：
// 页面常驻 `window.baxiaCommon`、`__baxia__.options.renderNC=false`，
// 验证层是动态插入的容器/弹层，平时 DOM 里不存在）。
// 这里只做「识别」，识别到就停手并提示用户手动完成，不尝试任何自动通过。
const verificationSelectors = [
  "#baxia-dialog-content",
  "#nocaptcha",
  "#nc_1_wrapper",
  "#aliyunCaptcha",
  "#aliyunCaptcha-window-placeholder",
  "[id^='baxia-dialog']",
  "[class*='nc-container']",
  "[class*='baxia-dialog']",
  "[class*='baxia-punish']",
  "iframe[src*='punish']",
  "iframe[src*='captcha']",
  "iframe[src*='nocaptcha']"
].join(", ")

function humanVerificationVisible(): boolean {
  const container = Array.from(
    document.querySelectorAll(verificationSelectors)
  ).find(visible)
  if (container) return true
  // 兜底：baxia 的验证弹层也会以普通弹层形式出现，文案固定。
  return Array.from(
    document.querySelectorAll(
      '[role="dialog"], [role="alertdialog"], [aria-modal="true"], dialog[open]'
    )
  ).some(
    (element) =>
      visible(element) &&
      /人机验证|安全验证|拖动滑块|滑动验证|请完成.{0,6}验证|请按住滑块/.test(
        element.textContent ?? ""
      )
  )
}

function hasAccountIndicator(): boolean {
  const selectors = [
    'button[aria-haspopup="menu"] img',
    'button[aria-haspopup="menu"] [class*="avatar"]',
    '[data-testid*="user_avatar"]',
    '[data-testid*="user-avatar"]',
    '[aria-label*="用户菜单"]',
    '[aria-label*="账户"]',
    '[aria-label*="User menu" i]',
    '[aria-label*="Account" i]',
    'header img[alt*="头像"]',
    'header img[alt*="avatar" i]',
    'nav img[alt*="头像"]',
    'nav img[alt*="avatar" i]',
    'header [data-testid*="avatar"]',
    'nav [data-testid*="avatar"]',
    'header [class*="avatar"]',
    'nav [class*="avatar"]',
    'header [aria-label*="个人中心"]',
    'nav [aria-label*="个人中心"]'
  ]
  return Array.from(document.querySelectorAll(selectors.join(", "))).some(
    visible
  )
}
createContentScript({
  provider: "qianwen",
  inputSelectors: [inputSelector],
  requireVisibleInput: true,
  inputFilter: (element) =>
    element instanceof HTMLElement &&
    element.isContentEditable &&
    visible(element) &&
    (element.getAttribute("data-slate-editor") === "true" ||
      element.getAttribute("data-placeholder") === "向千问提问"),
  readInputText: readStructuredComposerText,
  inputMatchesPrompt: composerMatchesPrompt,
  injectInput: injectQianwenPrompt,
  sendButtonSelectors: [sendSelector],
  sendButtonFilter: (element) =>
    isUsableControl(element) && matchesControlLabel(element, "发送消息"),
  stopButtonSelectors: [stopSelector],
  stopButtonFilter: (element) =>
    isUsableControl(element) && matchesControlLabel(element, "停止回答"),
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
  humanVerificationDetector: humanVerificationVisible,
  isResponseStopped: (user) => {
    const round = roundFor(user)
    return Boolean(round && manuallyStoppedRounds.has(round))
  },
  guestReady: () => Boolean(composer() && !loginDialogVisible()),
  loggedOutDetector: loginDialogVisible,
  loginDetector: () => {
    if (loginDialogVisible()) return false
    if (composer()) {
      if (hasGuestLoginEntry()) return false
      return hasAccountIndicator()
    }
    // 发送后 SPA 会切到 /chat/<id>，编辑器可能短暂卸载；账户入口仍在
    // 说明登录态没有丢失，不要因此把连接卡片降级成「检查中」。
    return hasAccountIndicator() ? true : null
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
  // 千问的发送按钮在 Slate 提交输入后需要一段时间才解除 disabled，
  // 与豆包一样轮询等待按钮可用，不能按 800ms 默认窗口直接报错。
  sendButtonTimeoutMs: 5000,
  sendConfirmationTimeoutMs: 30_000,
  streamWhileThinking: true,
  requireStableResponse: true,
  completeAfterIdle: true,
  doneDelay: 650,
  chunkDebounce: 300
})
