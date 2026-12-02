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
          @click="openRewrite"
        >
          <Sparkles :size="14" aria-hidden="true" />AI 改写
        </button>
      </div>
    </div>

    <Teleport v-if="editor && reviewAnchor" :to="reviewAnchor">
      <form class="workspace-rewrite-review" @submit.prevent="generate">
        <label class="workspace-rewrite-label">
          <span>改写要求</span>
          <textarea
            ref="instructionInput"
            v-model="instruction"
            class="workspace-rewrite-input"
            rows="2"
            maxlength="2000"
            placeholder="例如，把这段话改得更简洁"
            :disabled="generating || saving || editor.start === undefined"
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
            editor.range.toString()
          }}</del>
          <span>改写结果</span>
          <MarkdownContent v-if="renderedMarkdown" :text="proposal" />
          <pre v-else class="workspace-proposal-code">{{ proposal }}</pre>
        </div>
        <div class="workspace-rewrite-actions">
          <button
            class="workspace-rewrite-button"
            type="button"
            :disabled="saving"
            @click="closeRewrite"
          >
            取消
          </button>
          <button
            class="workspace-rewrite-button"
            type="submit"
            :disabled="
              !instruction.trim() ||
              generating ||
              saving ||
              editor.start === undefined
            "
          >
            {{ generating ? "正在改写…" : proposal ? "重新生成" : "生成改写" }}
          </button>
          <button
            v-if="proposal"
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
  </div>
</template>

<script setup>
import {
  computed,
  nextTick,
  onBeforeUnmount,
  ref,
  shallowRef,
  watch,
  watchEffect
} from "vue"
import { Sparkles } from "lucide-vue-next"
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
const highlighted = shallowRef(null)
const instruction = ref("")
const proposal = ref("")
const error = ref("")
const generating = ref(false)
const saving = ref(false)
const supportsHighlight = Boolean(
  globalThis.CSS?.highlights && globalThis.Highlight
)
const highlightName = "assistant-workspace-rewrite"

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
    if (!obsolete && !selection.value && !editor.value)
      highlighted.value = monaco.tokenize(text, grammar)
  } catch {
    // 分词加载失败时，原始文本仍然可以预览及选中。
  }
})

function textOffset(container, node, offset) {
  const prefix = document.createRange()
  prefix.selectNodeContents(container)
  prefix.setEnd(node, offset)
  return prefix.toString().length
}

function markdownOffsets(range) {
  const marked = [...body.value.querySelectorAll("[data-source-start]")].filter(
    (element) => range.intersectsNode(element)
  )
  const fragments = []
  for (const element of marked) {
    const text = element.textContent
    const from = element.contains(range.startContainer)
      ? textOffset(element, range.startContainer, range.startOffset)
      : 0
    const to = element.contains(range.endContainer)
      ? textOffset(element, range.endContainer, range.endOffset)
      : text.length
    if (from === to) continue
    const start = Number(element.dataset.sourceStart)
    const end = Number(element.dataset.sourceEnd)
    if (
      (from || to !== text.length) &&
      props.file.content.slice(start, end) !== text
    )
      return null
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
        group.textContent.length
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
  if (!current?.rangeCount || current.isCollapsed || !current.toString().trim())
    return
  const range = current.getRangeAt(0).cloneRange()
  if (
    !body.value.contains(range.startContainer) ||
    !body.value.contains(range.endContainer)
  )
    return
  const rect = range.getBoundingClientRect()
  const bounds = viewport.value.getBoundingClientRect()
  if (!rect.width || !rect.height) return
  selection.value = {
    range,
    left: Math.max(8, Math.min(rect.left - bounds.left, bounds.width - 106)),
    top:
      Math.max(2, Math.min(rect.bottom - bounds.top, bounds.height - 38)) +
      viewport.value.scrollTop
  }
}

async function openRewrite() {
  if (!selection.value) return
  const { range } = selection.value
  const plain = body.value.firstElementChild
  const point =
    range.endContainer.nodeType === Node.TEXT_NODE
      ? range.endContainer.parentElement
      : range.endContainer
  const source = renderedMarkdown.value
    ? markdownOffsets(range)
    : {
        start: textOffset(plain, range.startContainer, range.startOffset),
        end: textOffset(plain, range.endContainer, range.endOffset),
        element: point.closest(".workspace-code-line") || plain
      }
  const anchor = document.createElement("div")
  anchor.className = "workspace-rewrite-anchor"
  let block = source?.element || point
  if (renderedMarkdown.value) {
    while (block.parentElement !== plain && block !== plain)
      block = block.parentElement
  }
  block.after(anchor)
  reviewAnchor.value = anchor
  editor.value = { ...source, range }
  selection.value = null
  instruction.value = ""
  proposal.value = ""
  error.value = source
    ? ""
    : "这个选区跨越了部分 Markdown 格式。请在源码中重新选择，或选中完整的格式内容。"
  window.getSelection()?.removeAllRanges()
  await nextTick()
  if (source) instructionInput.value?.focus()
  else instructionInput.value?.scrollIntoView({ block: "nearest" })
}

async function generate() {
  const edit = editor.value
  if (!edit || edit.start === undefined || generating.value || saving.value)
    return
  generating.value = true
  error.value = ""
  proposal.value = ""
  if (supportsHighlight) CSS.highlights.delete(highlightName)
  try {
    const result = await assistantApi.rewriteWorkspaceSelection({
      text: props.file.content.slice(edit.start, edit.end),
      instruction: instruction.value.trim(),
      format: language.value?.id || "text"
    })
    if (editor.value !== edit) return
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
  if (!edit || !proposal.value || generating.value || saving.value) return
  saving.value = true
  error.value = ""
  try {
    const result = await assistantApi.replaceWorkspaceSelection({
      workspaceId: props.workspaceId,
      path: props.file.path,
      revision: props.file.revision,
      start: edit.start,
      end: edit.end,
      replacement: proposal.value
    })
    if (editor.value !== edit) return
    closeRewrite()
    emit("saved", result)
  } catch (cause) {
    if (editor.value === edit) error.value = cause.message || String(cause)
  } finally {
    if (editor.value === edit) saving.value = false
  }
}

function closeRewrite() {
  const anchor = reviewAnchor.value
  editor.value = null
  reviewAnchor.value = null
  generating.value = false
  saving.value = false
  if (supportsHighlight) CSS.highlights.delete(highlightName)
  // 先卸载传送的表单，再清理文档中的定位节点。
  nextTick(() => anchor?.remove())
}

watch(sourceMode, () => {
  selection.value = null
})
onBeforeUnmount(closeRewrite)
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
}
</style>

<style lang="less">
.workspace-document-body::highlight(assistant-workspace-rewrite) {
  color: var(--color-danger);
  background-color: var(--color-danger-soft);
  text-decoration: line-through;
}
</style>
