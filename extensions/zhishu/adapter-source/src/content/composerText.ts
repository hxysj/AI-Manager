const BLOCK_TAGS = new Set([
  "P",
  "DIV",
  "LI",
  "H1",
  "H2",
  "H3",
  "H4",
  "H5",
  "H6"
])

// 按编辑器的段落结构还原换行，保留空行和缩进。
export function readStructuredComposerText(input: Element): string {
  if (input instanceof HTMLTextAreaElement || input instanceof HTMLInputElement)
    return input.value
  const nodes = Array.from(input.childNodes ?? [])
  if (!nodes.length) return input.textContent ?? ""
  const blocks = nodes.filter((node): node is Element => node.nodeType === 1)
  if (
    blocks.length === nodes.length &&
    blocks.every((block) => BLOCK_TAGS.has(block.tagName))
  ) {
    return blocks
      .map((block) => {
        const text = readInline(block)
        // 段落里只有一个换行占位时，直接将该段视为空行。
        return text === "\n" ? "" : text
      })
      .join("\n")
  }
  return readInline(input)
}

function readInline(element: Element): string {
  let text = ""
  for (const child of Array.from(element.childNodes ?? [])) {
    if (child.nodeType === 3) text += child.textContent ?? ""
    else if (child.nodeType === 1) {
      const nested = child as Element
      // Slate 的空编辑器会把 placeholder 文本渲染进 DOM；它不是用户输入，
      // 否则清空后的编辑器会被误判为仍有内容。
      if (nested.getAttribute("data-slate-placeholder") === "true") continue
      text += nested.tagName === "BR" ? "\n" : readInline(nested)
    }
  }
  return text
}

/** Read visual paragraph boundaries rather than concatenating rich-editor blocks. */
export function readComposerText(input: Element): string {
  if (input.tagName === "TEXTAREA" || input.tagName === "INPUT")
    return (input as HTMLTextAreaElement).value
  const editor = input as HTMLElement
  return editor.innerText || editor.textContent || ""
}

export function composerMatchesPrompt(
  input: Element,
  expected: string
): boolean {
  return (
    normalizeComposerText(readComposerText(input)) ===
    normalizeComposerText(expected)
  )
}

// Rich editors add layout breaks between paragraphs. Collapse only formatting
// line breaks: preserve horizontal whitespace, word boundaries and quoted source.
function normalizeComposerText(value: string): string {
  const normalized = value.replace(/\r\n?/g, "\n")
  const literals =
    /"(?:\\.|[^"\\])*"|(?<![\p{L}\p{N}_])'(?:\\.|[^'\\])*'(?![\p{L}\p{N}_])/gu
  let result = ""
  let end = 0
  for (const match of normalized.matchAll(literals)) {
    result +=
      normalized.slice(end, match.index).replace(/\n+/g, "\n") + match[0]
    end = match.index + match[0].length
  }
  return (result + normalized.slice(end).replace(/\n+/g, "\n")).trim()
}
