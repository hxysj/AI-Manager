<template>
  <div class="workspace-document" data-translation-disabled>
    <div class="workspace-document-tools">
      <span v-if="language">{{ language.label }}</span>
      <button
        v-if="isMarkdown"
        class="workspace-rewrite-button"
        type="button"
        :disabled="Boolean(editor)"
        @click="sourceMode = !sourceMode"
      >
        {{ sourceMode ? "返回渲染预览" : "查看源码" }}
      </button>
    </div>
    <div
      ref="viewport"
      class="workspace-document-scroll"
      tabindex="0"
      aria-label="文件内容"
      @pointerdown="selection = null"
      @pointerup="captureSelection"
      @keyup="captureSelection"
    >
      <div ref="body" class="workspace-document-body">
        <MarkdownContent
          v-if="renderedMarkdown"
          :text="file.content"
          source-ranges
          document-html
          :resolve-image="resolveDocumentImage"
        />
        <pre v-else class="workspace-document-code"><span
          v-for="(line, index) in codeLines"
          :key="index"
          class="workspace-code-line"
        ><span v-for="(part, offset) in line" :key="offset" :class="part.className">{{ part.text }}</span></span></pre>
      </div>

      <div
        v-if="selection && !editor"
        class="workspace-selection-toolbar"
        role="toolbar"
        aria-label="文本选区操作"
        :style="{ left: `${selection.left}px`, top: `${selection.top}px` }"
        @pointerdown.stop.prevent
      >
        <button
          class="workspace-rewrite-button"
          type="button"
          @click="openSelectionAction('rewrite')"
        >
          <Sparkles :size="14" aria-hidden="true" />AI 改写
        </button>
        <button
          class="workspace-rewrite-button"
          type="button"
          @click="openSelectionAction('ask')"
        >
          <MessageCircle :size="14" aria-hidden="true" />问一问
        </button>
      </div>
    </div>

    <Teleport v-if="editor && reviewAnchor" :to="reviewAnchor">
      <form
        class="workspace-rewrite-review"
        :class="{ 'workspace-answering': answering }"
        @submit.prevent="submitSelectionAction"
      >
        <label class="workspace-rewrite-label">
          <span>{{ asking ? "你想问什么？" : "改写要求" }}</span>
          <textarea
            ref="instructionInput"
            v-model="instruction"
            class="workspace-rewrite-input"
            rows="2"
            maxlength="2000"
            :placeholder="
              asking
                ? '例如，这段内容与前文有什么关系？'
                : '例如，把这段话改得更简洁'
            "
            :disabled="generating || saving || !editor.source"
          />
        </label>
        <p v-if="error" class="workspace-rewrite-error" role="alert">
          {{ error }}
        </p>
        <div
          v-if="proposal"
          class="workspace-rewrite-result"
          aria-live="polite"
        >
          <del v-if="!supportsHighlight" class="workspace-original">{{
            documentText(editor.range)
          }}</del>
          <span>改写结果</span>
          <MarkdownContent v-if="renderedMarkdown" :text="proposal" />
          <pre v-else class="workspace-proposal-code">{{ proposal }}</pre>
        </div>
        <p v-if="answering" class="workspace-answering-status" role="status">
          正在回答…
        </p>
        <div v-else class="workspace-rewrite-actions">
          <button
            class="workspace-rewrite-button"
            type="button"
            :disabled="saving"
            @click="closeSelectionAction"
          >
            取消
          </button>
          <button
            class="workspace-rewrite-button"
            type="submit"
            :disabled="
              !instruction.trim() || generating || saving || !editor.source
            "
          >
            {{ submitLabel }}
          </button>
          <button
            v-if="proposal && !asking"
            class="workspace-rewrite-button workspace-rewrite-confirm"
            type="button"
            :disabled="generating || saving"
            @click="confirmRewrite"
          >
            {{ saving ? "正在保存…" : "确认替换" }}
          </button>
        </div>
      </form>
    </Teleport>

    <template v-for="answer in answers" :key="answer.id">
      <Teleport :to="answer.marker">
        <button
          class="workspace-answer-tag"
          type="button"
          :title="answer.question"
          aria-haspopup="dialog"
          @click.stop="showAnswer(answer)"
        >
          <MessageCircle :size="12" aria-hidden="true" />
          AI 回答
        </button>
      </Teleport>
    </template>
    <dialog
      ref="answerDialog"
      class="workspace-question-result"
      :aria-labelledby="`${answerIdPrefix}-title`"
      @close="activeAnswer = null"
    >
      <template v-if="activeAnswer">
        <header class="workspace-answer-header">
          <h2 :id="`${answerIdPrefix}-title`" class="workspace-answer-title">
            AI 回答
          </h2>
          <button
            class="workspace-rewrite-button"
            type="button"
            autofocus
            @click="answerDialog.close()"
          >
            关闭
          </button>
        </header>
        <p class="workspace-answer-question">{{ activeAnswer.question }}</p>
        <MarkdownContent :text="activeAnswer.text" />
      </template>
    </dialog>
  </div>
</template>

<script setup>
import {
  computed,
  nextTick,
  onBeforeUnmount,
  ref,
  shallowRef,
  useId,
  watch,
  watchEffect
} from "vue"
import { MessageCircle, Sparkles } from "lucide-vue-next"
import MarkdownContent from "@/components/MarkdownContent.vue"
import { assistantApi } from "@/api"

const props = defineProps({
  file: { type: Object, required: true },
  workspaceId: { type: String, required: true }
})
const emit = defineEmits(["saved"])
const extensions = {
  md: { id: "markdown", label: "Markdown" },
  markdown: { id: "markdown", label: "Markdown" },
  json: { id: "json", label: "JSON", grammar: "javascript" },
  jsonc: { id: "json", label: "JSONC", grammar: "javascript" },
  vue: { id: "vue", label: "Vue", grammar: "html" },
  js: { id: "javascript", label: "JavaScript", grammar: "javascript" },
  mjs: { id: "javascript", label: "JavaScript", grammar: "javascript" },
  cjs: { id: "javascript", label: "JavaScript", grammar: "javascript" },
  ts: { id: "typescript", label: "TypeScript", grammar: "typescript" },
  tsx: { id: "typescript", label: "TypeScript", grammar: "typescript" },
  mts: { id: "typescript", label: "TypeScript", grammar: "typescript" },
  cts: { id: "typescript", label: "TypeScript", grammar: "typescript" },
  py: { id: "python", label: "Python", grammar: "python" },
  html: { id: "html", label: "HTML", grammar: "html" },
  htm: { id: "html", label: "HTML", grammar: "html" }
}
const language = computed(
  () => extensions[props.file.path.split(".").at(-1).toLowerCase()]
)
const isMarkdown = computed(() => language.value?.id === "markdown")
const sourceMode = ref(false)
const renderedMarkdown = computed(() => isMarkdown.value && !sourceMode.value)
const viewport = ref(null)
const body = ref(null)
const instructionInput = ref(null)
const selection = shallowRef(null)
const editor = shallowRef(null)
const reviewAnchor = shallowRef(null)
const answers = shallowRef([])
const activeAnswer = shallowRef(null)
const answerDialog = ref(null)
const answerIdPrefix = useId()
let answerSequence = 0
const highlighted = shallowRef(null)
const instruction = ref("")
const proposal = ref("")
const error = ref("")
const generating = ref(false)
const saving = ref(false)
const asking = computed(() => editor.value?.mode === "ask")
const answering = computed(() => asking.value && generating.value)
const submitLabel = computed(() => {
  if (asking.value) return "提问"
  if (generating.value) return "正在改写…"
  return proposal.value ? "重新生成" : "生成改写"
})
const supportsHighlight = Boolean(
  globalThis.CSS?.highlights && globalThis.Highlight
)
const highlightName = "assistant-workspace-rewrite"
const questionHighlightName = "assistant-workspace-question"

// 对照 Monaco 的语法分词切割原文，保留空格、制表符和原始换行。
const codeLines = computed(() => {
  const parts = props.file.content.split(/(\r\n|\r|\n)/)
  const lines = []
  for (let index = 0; index < parts.length; index += 2) {
    const text = parts[index]
    const tokens = highlighted.value?.[index / 2]
    const line = tokens?.length
      ? tokens.map((token, offset) => ({
          text: text.slice(
            token.offset,
            tokens[offset + 1]?.offset ?? text.length
          ),
          className: `workspace-token-${token.type.split(".")[0]}`
        }))
      : [{ text }]
    if (parts[index + 1]) line.push({ text: parts[index + 1] })
    lines.push(line)
  }
  return lines
})

watchEffect(async (onCleanup) => {
  const grammar = language.value?.grammar
  const text = props.file.content
  highlighted.value = null
  if (!grammar) return
  let obsolete = false
  onCleanup(() => {
    obsolete = true
  })
  try {
    const { editor: monaco } =
      await import("monaco-editor/esm/vs/editor/editor.api.js")
    if (grammar === "python") {
      await import("monaco-editor/esm/vs/basic-languages/python/python.contribution.js")
    } else if (grammar === "typescript") {
      // 直接打开 TypeScript 时也要注册语法，不能依赖之前打开过 Vue 文件。
      await import("monaco-editor/esm/vs/basic-languages/typescript/typescript.contribution.js")
    } else {
      await import("monaco-editor/esm/vs/basic-languages/javascript/javascript.contribution.js")
      if (grammar === "html") {
        await Promise.all([
          import("monaco-editor/esm/vs/basic-languages/html/html.contribution.js"),
          import("monaco-editor/esm/vs/basic-languages/css/css.contribution.js"),
          import("monaco-editor/esm/vs/basic-languages/typescript/typescript.contribution.js")
        ])
        await Promise.all(
          ["javascript", "typescript", "css"].map((id) =>
            monaco.colorize("", id, {})
          )
        )
      }
    }
    await monaco.colorize("", grammar, {})
    if (!obsolete && !selection.value && !editor.value && !answers.value.length)
      highlighted.value = monaco.tokenize(text, grammar)
  } catch {
    // 分词加载失败时，原始文本仍然可以预览及选中。
  }
})

function documentText(range) {
  // 标签和回答是预览叠加内容，计算选区时只统计文件里的文字。
  if (!answers.value.some(({ marker }) => range.intersectsNode(marker)))
    return range.toString()
  const fragment = range.cloneContents()
  fragment
    .querySelectorAll("[data-workspace-decoration]")
    .forEach((node) => node.remove())
  return fragment.textContent
}

async function resolveDocumentImage(source) {
  // 以文档目录为基准解析图片，最终仍由工作区预览接口校验路径。
  let path
  try {
    path = decodeURIComponent(source.split(/[?#]/, 1)[0])
  } catch {
    return
  }
  if (
    !/\.(png|jpe?g|gif|webp|bmp)$/i.test(path) ||
    /[:\\\0]/.test(path) ||
    path.startsWith("//")
  )
    return
  const parts = path.startsWith("/")
    ? []
    : props.file.path.split("/").slice(0, -1)
  for (const part of path.split("/")) {
    if (!part || part === ".") continue
    if (part === "..") {
      if (!parts.length) return
      parts.pop()
    } else parts.push(part)
  }
  try {
    const file = await assistantApi.workspacePreview(
      parts.join("/"),
      props.workspaceId
    )
    if (file.kind === "image") return file.url
  } catch {
    // 单张图片不可用时保留替代文本和其余文档。
  }
}

function textOffset(container, node, offset) {
  const prefix = document.createRange()
  prefix.selectNodeContents(container)
  prefix.setEnd(node, offset)
  return documentText(prefix).length
}

function markdownOffsets(range, rewrite) {
  const marked = [...body.value.querySelectorAll("[data-source-start]")].filter(
    (element) => range.intersectsNode(element)
  )
  const fragments = []
  for (const element of marked) {
    const whole = document.createRange()
    whole.selectNodeContents(element)
    const text = documentText(whole)
    const from = element.contains(range.startContainer)
      ? textOffset(element, range.startContainer, range.startOffset)
      : 0
    const to = element.contains(range.endContainer)
      ? textOffset(element, range.endContainer, range.endOffset)
      : text.length
    if (from === to) continue
    if (rewrite && element.hasAttribute("data-source-html")) return null
    const start = Number(element.dataset.sourceStart)
    const end = Number(element.dataset.sourceEnd)
    if (
      (from || to !== text.length) &&
      props.file.content.slice(start, end) !== text
    ) {
      if (rewrite) return null
      fragments.push({ element, start, end })
      continue
    }
    fragments.push({
      element,
      start: from ? start + from : start,
      end: to === text.length ? end : start + to
    })
  }
  if (!fragments.length) return null
  const first = fragments[0]
  const last = fragments.at(-1)
  let { start } = first
  let { end } = last
  if (!rewrite) return { start, end, element: last.element }
  // 跨越格式边界时，只把完整选中的加粗、链接等语法并入选区。
  for (
    let group = first.element.parentElement.closest("[data-inline-start]");
    group && !group.contains(last.element);
    group = group.parentElement.closest("[data-inline-start]")
  ) {
    if (
      group.contains(range.startContainer) &&
      textOffset(group, range.startContainer, range.startOffset) !== 0
    )
      return null
    start = Number(group.dataset.inlineStart)
  }
  for (
    let group = last.element.parentElement.closest("[data-inline-end]");
    group && !group.contains(first.element);
    group = group.parentElement.closest("[data-inline-end]")
  ) {
    if (
      group.contains(range.endContainer) &&
      textOffset(group, range.endContainer, range.endOffset) !==
        textOffset(group, group, group.childNodes.length)
    )
      return null
    end = Number(group.dataset.inlineEnd)
  }
  return { start, end, element: last.element }
}

function captureSelection(event) {
  if (editor.value || event.target.closest(".workspace-selection-toolbar"))
    return
  selection.value = null
  const current = window.getSelection()
  if (!current?.rangeCount || current.isCollapsed) return
  const range = current.getRangeAt(0).cloneRange()
  if (
    !body.value.contains(range.startContainer) ||
    !body.value.contains(range.endContainer)
  )
    return
  for (const point of [range.startContainer, range.endContainer]) {
    const element =
      point.nodeType === Node.TEXT_NODE ? point.parentElement : point
    if (element.closest("[data-workspace-decoration]")) return
  }
  if (!documentText(range).trim()) return
  const rect = range.getBoundingClientRect()
  const bounds = viewport.value.getBoundingClientRect()
  if (!rect.width || !rect.height) return
  selection.value = {
    range,
    left: Math.max(8, Math.min(rect.left - bounds.left, bounds.width - 180)),
    top:
      Math.max(2, Math.min(rect.bottom - bounds.top, bounds.height - 38)) +
      viewport.value.scrollTop
  }
}

async function openSelectionAction(mode) {
  if (!selection.value) return
  const { range } = selection.value
  const plain = body.value.firstElementChild
  const point =
    range.endContainer.nodeType === Node.TEXT_NODE
      ? range.endContainer.parentElement
      : range.endContainer
  const source = renderedMarkdown.value
    ? markdownOffsets(range, mode === "rewrite")
    : {
        start: textOffset(plain, range.startContainer, range.startOffset),
        end: textOffset(plain, range.endContainer, range.endOffset),
        element: point.closest(".workspace-code-line") || plain
      }
  const anchor = document.createElement("div")
  anchor.className = "workspace-rewrite-anchor"
  anchor.dataset.workspaceDecoration = ""
  let block = source?.element || point
  if (renderedMarkdown.value) {
    if (!plain.contains(block)) block = plain
    while (block.parentElement !== plain && block !== plain)
      block = block.parentElement
  }
  block.after(anchor)
  reviewAnchor.value = anchor
  editor.value = { mode, source, range }
  selection.value = null
  instruction.value = ""
  proposal.value = ""
  error.value = ""
  if (!source) {
    error.value =
      mode === "ask"
        ? "未找到选区对应的行，请切换到源码后重新选择。"
        : "当前选区包含 HTML 或不完整的 Markdown 格式。请切换到源码后重新选择。"
  }
  if (mode === "ask" && source && supportsHighlight)
    CSS.highlights.set(questionHighlightName, new Highlight(range))
  window.getSelection()?.removeAllRanges()
  await nextTick()
  if (source) instructionInput.value?.focus()
  else instructionInput.value?.scrollIntoView({ block: "nearest" })
}

async function submitSelectionAction() {
  const edit = editor.value
  const input = instruction.value.trim()
  if (!edit?.source || !input || generating.value || saving.value) return
  generating.value = true
  error.value = ""
  proposal.value = ""
  if (supportsHighlight) CSS.highlights.delete(highlightName)
  try {
    const { start, end } = edit.source
    const content = props.file.content
    const text = content.slice(start, end)
    const format = language.value?.id || "text"
    let result
    if (edit.mode === "ask") {
      // 保留选中行未选的部分，并各取最多八行邻近内容。
      const lineBreak = /\r\n|\r|\n/
      const preceding = content.slice(0, start).split(lineBreak)
      const following = content.slice(end).split(lineBreak)
      const startLine = preceding.length
      const selectedLines = text.split(lineBreak)
      const endsWithLineBreak = selectedLines.at(-1) === ""
      const endLine =
        startLine + selectedLines.length - 1 - Number(endsWithLineBreak)
      result = await assistantApi.askWorkspaceSelection({
        text,
        format,
        question: input,
        startLine,
        endLine,
        before: Array.from(preceding.slice(-9).join("\n"))
          .slice(-2000)
          .join(""),
        after: Array.from(
          following.slice(0, endsWithLineBreak ? 8 : 9).join("\n")
        )
          .slice(0, 2000)
          .join("")
      })
    } else {
      result = await assistantApi.rewriteWorkspaceSelection({
        text,
        format,
        instruction: input
      })
    }
    if (editor.value !== edit) return
    if (edit.mode === "ask") {
      // 让标签跟随选区末尾，在弹框里展示回答。
      const end = edit.range.cloneRange()
      end.collapse(false)
      const node = end.startContainer
      const element =
        node.nodeType === Node.TEXT_NODE ? node.parentElement : node
      const link = element.closest("a")
      if (link) end.setStartAfter(link)
      else if (
        !renderedMarkdown.value &&
        node.nodeType === Node.TEXT_NODE &&
        /^[\r\n]+$/.test(node.data)
      )
        end.setStartBefore(element)
      const marker = document.createElement("span")
      marker.dataset.workspaceDecoration = ""
      end.insertNode(marker)
      const id = `${answerIdPrefix}-answer-${++answerSequence}`
      answers.value = [
        ...answers.value,
        {
          id,
          marker,
          question: input,
          text: result.text
        }
      ]
      closeSelectionAction()
      await nextTick()
      marker.querySelector("button")?.focus({ preventScroll: true })
      return
    }
    proposal.value = result.text
    if (supportsHighlight)
      CSS.highlights.set(highlightName, new Highlight(edit.range))
  } catch (cause) {
    if (editor.value === edit) error.value = cause.message || String(cause)
  } finally {
    if (editor.value === edit) generating.value = false
  }
}

async function confirmRewrite() {
  const edit = editor.value
  if (
    edit?.mode !== "rewrite" ||
    !edit.source ||
    !proposal.value ||
    generating.value ||
    saving.value
  )
    return
  saving.value = true
  error.value = ""
  try {
    const result = await assistantApi.replaceWorkspaceSelection({
      workspaceId: props.workspaceId,
      path: props.file.path,
      revision: props.file.revision,
      start: edit.source.start,
      end: edit.source.end,
      replacement: proposal.value
    })
    if (editor.value !== edit) return
    closeSelectionAction()
    emit("saved", result)
  } catch (cause) {
    if (editor.value === edit) error.value = cause.message || String(cause)
  } finally {
    if (editor.value === edit) saving.value = false
  }
}

function closeSelectionAction() {
  const anchor = reviewAnchor.value
  editor.value = null
  reviewAnchor.value = null
  generating.value = false
  saving.value = false
  if (supportsHighlight) {
    CSS.highlights.delete(highlightName)
    CSS.highlights.delete(questionHighlightName)
  }
  // 先卸载传送的表单，再清理文档中的定位节点。
  nextTick(() => anchor?.remove())
}

function clearAnswers() {
  const previous = answers.value
  answers.value = []
  if (answerDialog.value?.open) answerDialog.value.close()
  selection.value = null
  nextTick(() => {
    for (const { marker } of previous) {
      marker.remove()
    }
  })
}

async function showAnswer(answer) {
  activeAnswer.value = answer
  await nextTick()
  if (answerDialog.value && !answerDialog.value.open)
    answerDialog.value.showModal()
}

watch([sourceMode, () => props.file.content], clearAnswers)
onBeforeUnmount(() => {
  closeSelectionAction()
  clearAnswers()
})
</script>

<style scoped lang="less">
.workspace-document {
  display: flex;
  flex: 1;
  min-height: 0;
  flex-direction: column;

  .workspace-document-tools {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 5px 14px;
    color: var(--color-text-muted);
    font-size: var(--font-size-xs);

    &:empty {
      display: none;
    }
  }

  .workspace-document-scroll {
    position: relative;
    flex: 1;
    min-height: 0;
    overflow: auto;

    .workspace-document-body {
      padding: 14px 16px;
    }

    .workspace-selection-toolbar {
      position: absolute;
      z-index: 1;
      display: flex;
      max-width: calc(100% - 16px);
      flex-wrap: wrap;
      gap: 4px;
      padding: 3px;
      border: 1px solid var(--color-line);
      border-radius: 7px;
      background: var(--color-panel);
      box-shadow: 0 3px 12px #0002;
    }
  }

  .workspace-document-code {
    margin: 0;
    font-family: ui-monospace, Consolas, monospace;
    line-height: 1.65;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    tab-size: 4;

    .workspace-code-line {
      .workspace-token-keyword,
      .workspace-token-type,
      .workspace-token-tag,
      .workspace-token-attribute {
        color: var(--color-primary);
      }

      .workspace-token-string {
        color: var(--color-success);
      }

      .workspace-token-number {
        color: var(--color-warning);
      }

      .workspace-token-comment {
        color: var(--color-text-muted);
      }
    }
  }

  .workspace-rewrite-button {
    display: inline-flex;
    min-height: 28px;
    align-items: center;
    gap: 5px;
    padding: 3px 8px;
    border: 1px solid var(--color-line);
    border-radius: 6px;
    background: var(--color-panel);
    color: var(--color-text);
    font: inherit;
    font-size: var(--font-size-xs);
    white-space: nowrap;
    cursor: pointer;

    &:hover:not(:disabled) {
      border-color: var(--color-primary);
      color: var(--color-primary);
    }

    &:disabled {
      opacity: 0.5;
      cursor: default;
    }
  }

  .workspace-rewrite-review {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin: 8px 0 12px;
    padding: 10px 12px;
    border: 1px solid var(--color-line);
    border-radius: 8px;
    background: var(--color-panel-soft);
    font-family: system-ui, sans-serif;
    font-size: var(--font-size-sm);
    white-space: normal;

    &.workspace-answering {
      border-color: transparent;
      background:
        linear-gradient(var(--color-panel-soft), var(--color-panel-soft))
          padding-box,
        conic-gradient(
            from var(--workspace-answer-angle),
            #4285ef 0deg,
            #9463df 24deg,
            #29ab9d 48deg,
            var(--color-line) 76deg,
            var(--color-line) 358deg,
            #4285ef 360deg
          )
          border-box;
      animation: workspace-answer-border 1.9s linear infinite;

      .workspace-answering-status {
        align-self: flex-end;
        margin: 0;
        color: var(--color-text-muted);
        font-size: var(--font-size-xs);
      }
    }

    .workspace-rewrite-label {
      display: flex;
      flex-direction: column;
      gap: 5px;

      .workspace-rewrite-input {
        padding: 6px 8px;
        border: 1px solid var(--color-line);
        border-radius: 6px;
        background: var(--color-panel);
        color: var(--color-text);
        font: inherit;
        resize: vertical;
      }
    }

    .workspace-rewrite-error {
      margin: 0;
      color: var(--color-danger);
    }

    .workspace-rewrite-result {
      display: flex;
      flex-direction: column;
      gap: 4px;
      padding: 8px 10px;
      border-left: 2px solid var(--color-success);
      border-radius: 4px;
      background: var(--color-success-soft);

      .workspace-original {
        color: var(--color-danger);
        white-space: pre-wrap;
      }

      .workspace-proposal-code {
        margin: 0;
        white-space: pre-wrap;
        overflow-wrap: anywhere;
      }
    }

    .workspace-rewrite-actions {
      display: flex;
      justify-content: flex-end;
      gap: 6px;

      .workspace-rewrite-confirm {
        border-color: var(--color-primary);
        color: var(--color-primary);
      }
    }
  }

  .workspace-answer-tag {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    margin-inline: 5px;
    padding: 1px 6px;
    border: 1px solid var(--color-line);
    border-radius: 6px;
    background: var(--color-primary-soft);
    color: var(--color-primary);
    font-family: system-ui, sans-serif;
    font-size: var(--font-size-xs);
    line-height: 1.4;
    vertical-align: baseline;
    white-space: nowrap;
    cursor: pointer;
    user-select: none;

    &:hover,
    &[aria-expanded="true"] {
      border-color: var(--color-primary);
    }
  }

  .workspace-question-result {
    width: min(620px, calc(100vw - 32px));
    max-height: 72vh;
    padding: 16px 18px;
    border: 1px solid var(--color-line);
    border-radius: 10px;
    background: var(--color-panel);
    color: var(--color-text);
    box-shadow: 0 14px 44px #0003;
    font-family: system-ui, sans-serif;
    font-size: var(--font-size-sm);
    white-space: normal;

    &::backdrop {
      background: #0005;
    }

    .workspace-answer-header {
      display: flex;
      align-items: center;
      justify-content: space-between;
      gap: 8px;
      margin-bottom: 10px;

      .workspace-answer-title {
        margin: 0;
        font-size: var(--font-size-lg);
      }
    }

    .workspace-answer-question {
      margin: 0 0 12px;
      padding: 6px 9px;
      border-radius: 6px;
      background: var(--color-panel-soft);
      color: var(--color-text-muted);
      overflow-wrap: anywhere;
    }
  }
}

@keyframes workspace-answer-border {
  from {
    --workspace-answer-angle: -90deg;
  }
  to {
    --workspace-answer-angle: 270deg;
  }
}
</style>

<style lang="less">
@property --workspace-answer-angle {
  syntax: "<angle>";
  inherits: false;
  initial-value: -90deg;
}

.workspace-document-body::highlight(assistant-workspace-rewrite) {
  color: var(--color-danger);
  background-color: var(--color-danger-soft);
  text-decoration: line-through;
}

.workspace-document-body::highlight(assistant-workspace-question) {
  color: var(--color-primary);
  background-color: var(--color-primary-soft);
}
</style>
