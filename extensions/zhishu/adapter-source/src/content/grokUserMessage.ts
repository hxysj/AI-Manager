import { serializeResponseText } from "./responseSerializer"

export function readGrokUserMessageText(message: Element): string {
  const body =
    message.querySelector(":scope > [data-bubble-text]") ??
    message.querySelector(".response-content-markdown")
  // 新版气泡的“你”和操作区属于外壳，不能参与提示词比较。
  const content = body ?? (message.cloneNode(true) as Element)
  if (!body) {
    for (const extra of content.querySelectorAll(
      'h2[data-no-copy], [data-testid="user-message-actions"]'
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
