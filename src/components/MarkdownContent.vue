<template>
  <div
    ref="content"
    class="markdown-content"
    @click="openLink"
    v-html="html"
  ></div>
</template>

<script setup>
import { computed, ref, watch } from "vue"
import { compile, micromark, parse, postprocess, preprocess } from "micromark"
import { gfm, gfmHtml } from "micromark-extension-gfm"
import { systemApi } from "@/api"
import { createMessage } from "@/utils/message"

const props = defineProps({
  text: { type: String, default: "" },
  sourceRanges: Boolean,
  documentHtml: Boolean,
  disableExternalContent: Boolean,
  resolveImage: Function
})
const content = ref(null)
const documentTags = new Set(
  "a abbr b blockquote br caption center code dd del details div dl dt em figure figcaption h1 h2 h3 h4 h5 h6 hr i img input kbd li mark ol p pre s samp section small span strong sub summary sup table tbody td tfoot th thead tr u ul".split(
    " "
  )
)

// 在惰性模板中解析文档，只重建允许显示的标签及属性。
function renderDocumentHtml(html, marker) {
  const template = document.createElement("template")
  template.innerHTML = html
  const result = document.createElement("template")
  const inertDocument = result.content.ownerDocument
  const blockMarker = `${marker}-html:`
  let rawBlock = null
  const clean = (source, target) => {
    for (const child of source.childNodes) {
      if (
        child.nodeType === Node.COMMENT_NODE &&
        marker &&
        child.data.startsWith(blockMarker)
      ) {
        const block = child.data.slice(blockMarker.length)
        rawBlock = block === "end" ? null : block.split(":")
        continue
      }
      if (child.nodeType === Node.TEXT_NODE) {
        if (!target) continue
        const text = inertDocument.createTextNode(child.data)
        if (rawBlock && child.data.trim()) {
          const span = inertDocument.createElement("span")
          span.dataset.sourceStart = rawBlock[0]
          span.dataset.sourceEnd = rawBlock[1]
          span.dataset.sourceHtml = ""
          span.append(text)
          target.append(span)
        } else {
          target.append(text)
        }
        continue
      }
      if (child.nodeType !== Node.ELEMENT_NODE) continue
      if (
        !target ||
        child.namespaceURI !== "http://www.w3.org/1999/xhtml" ||
        !documentTags.has(child.localName)
      ) {
        clean(child, null)
        continue
      }
      const tag = child.localName
      if (tag === "input" && (child.type !== "checkbox" || !child.disabled))
        continue
      const element = inertDocument.createElement(tag)
      for (const name of ["title", "alt"]) {
        if (child.hasAttribute(name))
          element.setAttribute(name, child.getAttribute(name))
      }
      const align = child.getAttribute("align")?.toLowerCase()
      if (["left", "center", "right"].includes(align))
        element.setAttribute("align", align)
      if (tag === "a") {
        const href = child.getAttribute("href")?.trim()
        if (/^https?:\/\//i.test(href || "")) element.setAttribute("href", href)
      }
      if (tag === "img") {
        const src = child.getAttribute("src")?.trim()
        if (/^https?:\/\//i.test(src || "")) {
          element.setAttribute("src", src)
          element.setAttribute("referrerpolicy", "no-referrer")
        } else if (src && props.resolveImage) {
          element.dataset.documentImage = src
        }
        element.setAttribute("loading", "lazy")
        for (const name of ["width", "height"]) {
          const size = child.getAttribute(name)
          if (/^[1-9]\d{0,3}$/.test(size || ""))
            element.setAttribute(name, size)
        }
      }
      if (tag === "details" && child.hasAttribute("open")) element.open = true
      if (tag === "input") {
        element.type = "checkbox"
        element.disabled = true
        if (child.checked) element.setAttribute("checked", "")
      }
      for (const name of ["start", "colspan", "rowspan"]) {
        const value = child.getAttribute(name)
        if (/^\d{1,4}$/.test(value || "")) element.setAttribute(name, value)
      }
      if (marker && child.dataset.markdownSource === marker) {
        for (const name of [
          "sourceStart",
          "sourceEnd",
          "inlineStart",
          "inlineEnd"
        ]) {
          if (child.dataset[name] !== undefined)
            element.dataset[name] = child.dataset[name]
        }
      }
      clean(child, element)
      target.append(element)
    }
  }
  clean(template.content, result.content)
  return result.innerHTML
}

// 工作区文档支持 HTML，选区定位仍使用编译时生成的源码偏移。
const markup = computed(() => {
  const options = {
    extensions: [gfm()],
    htmlExtensions: [gfmHtml()],
    allowDangerousHtml: props.documentHtml
  }
  if (!props.sourceRanges) {
    const rendered = micromark(props.text, options)
    return props.documentHtml ? renderDocumentHtml(rendered) : rendered
  }

  // 文件里写入的同名属性不能成为选区定位的来源。
  const marker = props.documentHtml ? crypto.randomUUID() : ""
  const sourceMarker = marker ? ` data-markdown-source="${marker}"` : ""
  // 只为实际显示的文本标记源码偏移，不进入链接地址、图片替代文本和代码围栏参数。
  const hidden = new Set([
    "definition",
    "resource",
    "reference",
    "image",
    "codeFencedFence",
    "gfmFootnoteCall"
  ])
  const textTokens = new Set([
    "data",
    "characterEscape",
    "characterReference",
    "codeTextData",
    "codeFlowValue",
    "autolink",
    "literalAutolinkEmail",
    "literalAutolinkHttp",
    "literalAutolinkWww"
  ])
  if (!props.documentHtml) {
    textTokens.add("htmlFlowData")
    textTokens.add("htmlTextData")
  }
  const inline = new Set([
    "emphasis",
    "strong",
    "strikethrough",
    "link",
    "codeText"
  ])
  const events = postprocess(
    parse(options)
      .document()
      .write(preprocess()(props.text, undefined, true))
  )
  const positioned = []
  let excluded = 0
  let inText = false
  for (const event of events) {
    const [phase, token, context] = event
    if (props.documentHtml && token.type === "htmlFlow") {
      const boundary = [phase, { ...token, type: "sourceHtmlBlock" }, context]
      if (phase === "enter") positioned.push(boundary, event)
      else positioned.push(event, boundary)
      continue
    }
    if (phase === "enter" && hidden.has(token.type)) excluded++
    if (!excluded && (inline.has(token.type) || textTokens.has(token.type))) {
      const isInline = inline.has(token.type)
      if (phase === "enter" && !inText) {
        positioned.push([
          "enter",
          { ...token, type: isInline ? "sourceInline" : "sourceText" },
          context
        ])
        if (!isInline) inText = token
      } else if (phase === "exit" && (isInline || inText === token)) {
        positioned.push(event, [
          "exit",
          { ...token, type: isInline ? "sourceInline" : "sourceText" },
          context
        ])
        if (!isInline) inText = false
        continue
      }
    }
    positioned.push(event)
    if (phase === "exit" && hidden.has(token.type)) excluded--
  }
  options.htmlExtensions.push({
    enter: {
      sourceText(token) {
        this.raw(
          `<span data-source-start="${token.start.offset}" data-source-end="${token.end.offset}"${sourceMarker}>`
        )
      },
      sourceInline(token) {
        this.raw(
          `<span data-inline-start="${token.start.offset}" data-inline-end="${token.end.offset}"${sourceMarker}>`
        )
      },
      sourceHtmlBlock(token) {
        // HTML 容器可以跨越多个 Markdown 块，注释记录位置且不影响嵌套。
        this.raw(
          `<!--${marker}-html:${token.start.offset}:${token.end.offset}-->`
        )
      }
    },
    exit: {
      sourceText() {
        this.raw("</span>")
      },
      sourceInline() {
        this.raw("</span>")
      },
      sourceHtmlBlock() {
        this.raw(`<!--${marker}-html:end-->`)
      }
    }
  })
  const rendered = compile(options)(positioned)
  return props.documentHtml ? renderDocumentHtml(rendered, marker) : rendered
})

const html = computed(() => {
  if (!props.disableExternalContent) return markup.value
  // 在惰性模板中移除外部资源，保留链接文字和图片说明。
  const template = document.createElement("template")
  template.innerHTML = markup.value
  for (const image of template.content.querySelectorAll("img"))
    image.replaceWith(image.alt)
  for (const link of template.content.querySelectorAll("a"))
    link.replaceWith(...link.childNodes)
  return template.innerHTML
})

watch(
  [content, html],
  async ([root], _, onCleanup) => {
    if (!root || !props.resolveImage) return
    let current = true
    onCleanup(() => {
      current = false
    })
    const requests = new Map()
    // 图片加载不重新渲染正文，保留已有的选区和回答标签。
    for (const image of root.querySelectorAll("img[data-document-image]")) {
      if (!current) return
      const path = image.dataset.documentImage
      if (!requests.has(path)) requests.set(path, props.resolveImage(path))
      const url = await requests.get(path)
      if (current && url) image.src = url
    }
  },
  { flush: "post" }
)
async function openLink(event) {
  const link = event.target.closest?.("a")
  if (!link) return
  event.preventDefault()
  const url = link.getAttribute("href")
  if (!/^https?:\/\//i.test(url || "")) return
  try {
    await systemApi.openExternal({ url })
  } catch (error) {
    createMessage.error(error.message || String(error))
  }
}
</script>

<style scoped lang="less">
.markdown-content {
  min-width: 0;
  overflow-wrap: anywhere;
  white-space: normal;
  line-height: 1.75;
  :deep(> :first-child) {
    margin-top: 0;
  }
  :deep(> :last-child) {
    margin-bottom: 0;
  }
  :deep(p) {
    margin: 0.65em 0;
    white-space: pre-wrap;
  }
  :deep(h1),
  :deep(h2),
  :deep(h3),
  :deep(h4) {
    margin: 1em 0 0.5em;
    line-height: 1.4;
  }
  :deep(h1) {
    font-size: 1.5em;
  }
  :deep(h2) {
    font-size: 1.3em;
  }
  :deep(h3),
  :deep(h4) {
    font-size: 1.1em;
  }
  :deep(ul),
  :deep(ol) {
    margin: 0.6em 0;
    padding-left: 1.6em;
  }
  :deep(li) {
    margin: 0.25em 0;
  }
  :deep(blockquote) {
    margin: 0.8em 0;
    padding: 0.1em 1em;
    border-left: 3px solid var(--color-primary);
    color: var(--color-text-muted);
    background: var(--color-panel-soft);
  }
  :deep(code) {
    padding: 0.1em 0.3em;
    border-radius: 4px;
    background: var(--color-panel-soft);
    font-size: 0.9em;
  }
  :deep(pre) {
    max-width: 100%;
    overflow: auto;
    margin: 0.8em 0;
    padding: 12px;
    border: 1px solid var(--color-line);
    border-radius: 8px;
    background: var(--color-panel-soft);
    white-space: pre;
  }
  :deep(pre code) {
    padding: 0;
    background: transparent;
  }
  :deep(table) {
    display: block;
    max-width: 100%;
    overflow: auto;
    border-collapse: collapse;
    font-size: 0.9em;
  }
  :deep(th),
  :deep(td) {
    padding: 6px 10px;
    border: 1px solid var(--color-line);
  }
  :deep(a) {
    color: var(--color-primary);
    text-underline-offset: 3px;
  }
  :deep(img) {
    max-width: 100%;
    height: auto;
  }
  :deep(hr) {
    border: 0;
    border-top: 1px solid var(--color-line);
  }
}
</style>
