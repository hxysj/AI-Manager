import { serializeResponseText } from "./responseSerializer"

export function grokUserMessageKey(message: Element): string | null {
  const row = message.closest('[data-user-message-row][id^="response-"]')
  if (!row) return null
  const key = row.id.slice("response-".length)
  const headingId = `turn-heading-${key}`
  // 标题和消息行的 ID 后缀一致时，才把它作为当前会话的消息标识。
  return key &&
    message.getAttribute("aria-labelledby") === headingId &&
    Array.from(message.querySelectorAll("[id]")).some(
      (element) => element.id === headingId
    )
    ? row.id
    : null
}

export function readGrokUserMessageText(message: Element): string {
  const body =
    message.querySelector(":scope > [data-bubble-text]") ??
    message.querySelector(".response-content-markdown")
  // 新版气泡的“你”和操作区属于外壳，不能参与提示词比较。
  const content = body ?? (message.cloneNode(true) as Element)
  if (!body) {
    for (const extra of content.querySelectorAll(
      '[data-no-copy], [data-testid="user-message-actions"]'
    ))
      extra.remove()
  }
  // Rendered user bubbles lose list markers in innerText. Restore the Markdown
  // structure so a SPA remount can reacquire the accepted user turn.
  return serializeResponseText(content, {
    preserveTextWhitespace: true,
    codeBlockSelectors: ['[data-testid="code-block"]']
  })
}
