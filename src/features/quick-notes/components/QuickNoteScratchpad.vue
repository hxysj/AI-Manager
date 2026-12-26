<template>
  <div v-if="collapsed" class="scratchpad-orb-shell">
    <button
      class="scratchpad-orb"
      :class="{ 'has-content': Boolean(content.trim()) }"
      type="button"
      title="点击展开临时画板 · 按住拖动位置"
      aria-label="展开临时画板"
      @pointerdown="handleOrbPointerDown"
      @pointermove="handleOrbPointerMove"
      @pointerup="handleOrbPointerUp"
      @pointercancel="resetOrbPointer"
    >
      <span class="scratchpad-orb-top" aria-hidden="true"></span>
      <span class="scratchpad-orb-bottom" aria-hidden="true"></span>
      <span class="scratchpad-orb-band" aria-hidden="true"></span>
      <span class="scratchpad-orb-core" aria-hidden="true"></span>
    </button>
  </div>
  <div v-else class="scratchpad-window">
    <header class="scratchpad-head" @pointerdown="dragWindow">
      <div class="scratchpad-title-group">
        <StickyNote
          :size="15"
          class="scratchpad-brand-icon"
          aria-hidden="true"
        />
        <span class="scratchpad-title">临时画板</span>
        <span class="scratchpad-badge">临时 · 退出清空</span>
      </div>
      <div class="scratchpad-head-actions">
        <button
          class="scratchpad-icon-btn"
          :class="{ 'is-active': pinned }"
          type="button"
          :title="pinned ? '取消窗口置顶' : '窗口置顶'"
          :aria-label="pinned ? '取消窗口置顶' : '窗口置顶'"
          @click="togglePin"
        >
          <Pin :size="14" :fill="pinned ? 'currentColor' : 'none'" />
        </button>
        <button
          class="scratchpad-icon-btn"
          type="button"
          title="最小化"
          aria-label="最小化"
          @click="minimizeWindow"
        >
          <Minus :size="15" />
        </button>
        <button
          class="scratchpad-icon-btn"
          type="button"
          title="隐藏小窗（Esc，内容保留）"
          aria-label="隐藏小窗"
          @click="hideWindow"
        >
          <X :size="15" />
        </button>
      </div>
    </header>

    <main class="scratchpad-body">
      <textarea
        ref="editorRef"
        v-model="content"
        class="scratchpad-textarea"
        placeholder="随手粘贴文字、链接、代码或临时草稿…&#10;隐藏后内容仍保留在当前会话，退出软件后自动清空"
        spellcheck="false"
        @keydown="handleKeydown"
      ></textarea>
    </main>

    <footer class="scratchpad-footer">
      <div class="scratchpad-meta">
        <span class="scratchpad-count"
          >{{ charCount }} 字 · {{ lineCount }} 行</span
        >
        <span
          v-if="shortcut"
          class="scratchpad-shortcut"
          title="全局唤出/隐藏快捷键"
        >
          {{ shortcut }}
        </span>
        <span v-if="statusText" class="scratchpad-status">{{
          statusText
        }}</span>
      </div>
      <div class="scratchpad-actions">
        <button
          class="scratchpad-btn"
          type="button"
          :disabled="!content"
          @click="clearContent"
        >
          <Trash2 :size="13" />
          <span>清空</span>
        </button>
        <button
          class="scratchpad-btn"
          type="button"
          :disabled="!content"
          @click="copyContent"
        >
          <Check v-if="copied" :size="13" />
          <Copy v-else :size="13" />
          <span>{{ copied ? "已复制" : "复制" }}</span>
        </button>
        <button
          class="scratchpad-btn is-primary"
          type="button"
          :disabled="!content.trim() || saving"
          @click="saveAsNote"
        >
          <FilePlus2 :size="13" />
          <span>转为便签</span>
        </button>
      </div>
    </footer>
  </div>
</template>

<script setup>
import { computed, nextTick, onBeforeUnmount, onMounted, ref } from "vue"
import {
  Check,
  Copy,
  FilePlus2,
  Minus,
  Pin,
  StickyNote,
  Trash2,
  X
} from "lucide-vue-next"
import { quickNotesApi } from "@/api/modules/quick-notes"
import { normalizeTheme, THEME_STORAGE_KEY } from "@/constants/themes"

const editorRef = ref(null)
const content = ref("")
const pinned = ref(true)
const collapsed = ref(false)
const shortcut = ref("Alt+Shift+N")
const copied = ref(false)
const saving = ref(false)
const statusText = ref("")

let copyTimer = null
let statusTimer = null
let unsubscribeOpen = null
let orbPointer = null

const charCount = computed(() => content.value.length)
const lineCount = computed(() =>
  content.value ? content.value.split(/\r\n|\r|\n/).length : 0
)

function showStatus(text) {
  statusText.value = text
  clearTimeout(statusTimer)
  statusTimer = window.setTimeout(() => {
    statusText.value = ""
  }, 1800)
}

async function focusEditor() {
  await nextTick()
  editorRef.value?.focus()
}

async function togglePin() {
  const next = !pinned.value
  try {
    const state = await quickNotesApi.invoke("scratchpad-pin", { pinned: next })
    pinned.value = Boolean(state?.pinned ?? next)
    showStatus(pinned.value ? "已置顶" : "已取消置顶")
  } catch {
    showStatus("切换置顶失败")
  }
}

async function dragWindow(event) {
  if (event.button !== 0) return
  if (event.target?.closest?.("button, input, textarea, a")) return
  try {
    await quickNotesApi.invoke("scratchpad-drag", {})
  } catch {
    // 忽略拖拽异常
  }
}

async function setCollapsed(next) {
  try {
    const state = await quickNotesApi.invoke("scratchpad-collapse", {
      collapsed: next
    })
    collapsed.value = Boolean(state?.collapsed ?? next)
    if (!collapsed.value) focusEditor()
  } catch {
    showStatus(next ? "收起失败" : "展开失败")
  }
}

async function minimizeWindow() {
  await setCollapsed(true)
}

function handleOrbPointerDown(event) {
  if (event.button !== 0) return
  orbPointer = {
    x: event.clientX,
    y: event.clientY,
    dragged: false
  }
}

async function handleOrbPointerMove(event) {
  if (!orbPointer || orbPointer.dragged) return
  const dx = event.clientX - orbPointer.x
  const dy = event.clientY - orbPointer.y
  if (Math.hypot(dx, dy) < 4) return
  orbPointer.dragged = true
  try {
    await quickNotesApi.invoke("scratchpad-drag", {})
  } catch {
    // 忽略拖拽异常
  }
}

function handleOrbPointerUp(event) {
  if (event.button !== 0 || !orbPointer) return
  const wasDragged = orbPointer.dragged
  orbPointer = null
  if (!wasDragged) setCollapsed(false)
}

function resetOrbPointer() {
  orbPointer = null
}

async function hideWindow() {
  try {
    await quickNotesApi.invoke("scratchpad-hide", {})
  } catch {
    // 忽略隐藏异常
  }
}

function clearContent() {
  content.value = ""
  showStatus("已清空")
  focusEditor()
}

async function copyContent() {
  if (!content.value) return
  try {
    await navigator.clipboard.writeText(content.value)
    copied.value = true
    clearTimeout(copyTimer)
    copyTimer = window.setTimeout(() => {
      copied.value = false
    }, 1500)
  } catch {
    showStatus("复制失败")
  }
}

async function saveAsNote() {
  const text = content.value.trim()
  if (!text || saving.value) return
  saving.value = true
  try {
    await quickNotesApi.invoke("new", { content: content.value })
    showStatus("已带入新建便签")
  } catch {
    showStatus("转存失败")
  } finally {
    saving.value = false
  }
}

function handleKeydown(event) {
  if (event.key === "Escape") {
    event.preventDefault()
    hideWindow()
    return
  }
  // Tab 插入两个空格，方便在临时画板中粘贴或整理代码片段。
  if (event.key === "Tab") {
    event.preventDefault()
    const target = editorRef.value
    if (!target) return
    const start = target.selectionStart
    const end = target.selectionEnd
    content.value = `${content.value.slice(0, start)}  ${content.value.slice(end)}`
    nextTick(() => {
      target.selectionStart = start + 2
      target.selectionEnd = start + 2
    })
  }
}

function syncTheme(event) {
  if (event.key !== THEME_STORAGE_KEY) return
  document.documentElement.dataset.theme = normalizeTheme(event.newValue)
}

onMounted(async () => {
  window.addEventListener("storage", syncTheme)
  try {
    const state = await quickNotesApi.invoke("scratchpad-status", {})
    if (typeof state?.pinned === "boolean") pinned.value = state.pinned
    if (typeof state?.collapsed === "boolean") collapsed.value = state.collapsed
    if (state?.shortcut) shortcut.value = state.shortcut
  } catch {
    // 使用默认状态
  }
  try {
    unsubscribeOpen = await quickNotesApi.onScratchpadOpen((payload) => {
      if (typeof payload?.pinned === "boolean") pinned.value = payload.pinned
      if (typeof payload?.collapsed === "boolean") {
        collapsed.value = payload.collapsed
      }
      if (!collapsed.value) focusEditor()
    })
  } catch {
    // 忽略事件订阅失败
  }
  focusEditor()
})

onBeforeUnmount(() => {
  window.removeEventListener("storage", syncTheme)
  clearTimeout(copyTimer)
  clearTimeout(statusTimer)
  unsubscribeOpen?.()
})
</script>

<style scoped lang="less">
.scratchpad-orb-shell {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 100vw;
  height: 100vh;
  background: transparent;
  user-select: none;

  .scratchpad-orb {
    position: relative;
    display: flex;
    align-items: center;
    justify-content: center;
    width: 52px;
    height: 52px;
    padding: 0;
    overflow: hidden;
    border: 2.5px solid #1f2937;
    border-radius: 50%;
    background: #ffffff;
    box-shadow: 0 6px 16px rgba(15, 23, 42, 0.28);
    cursor: pointer;
    transition:
      transform 0.16s ease,
      box-shadow 0.16s ease;

    &:hover {
      transform: scale(1.06);
      box-shadow: 0 8px 20px rgba(15, 23, 42, 0.34);
    }

    &:active {
      transform: scale(0.96);
    }

    .scratchpad-orb-top {
      position: absolute;
      top: 0;
      left: 0;
      right: 0;
      height: 50%;
      background: linear-gradient(180deg, #ff5b5b 0%, #dc2626 100%);
    }

    .scratchpad-orb-bottom {
      position: absolute;
      bottom: 0;
      left: 0;
      right: 0;
      height: 50%;
      background: linear-gradient(180deg, #ffffff 0%, #e5e7eb 100%);
    }

    .scratchpad-orb-band {
      position: absolute;
      left: 0;
      right: 0;
      top: 50%;
      height: 5px;
      transform: translateY(-50%);
      background: #1f2937;
    }

    .scratchpad-orb-core {
      position: relative;
      z-index: 1;
      width: 16px;
      height: 16px;
      border: 3px solid #1f2937;
      border-radius: 50%;
      background: #ffffff;
      box-shadow: inset 0 0 0 2px rgba(15, 23, 42, 0.12);
    }

    &.has-content {
      .scratchpad-orb-core {
        background: var(--color-primary);
        box-shadow: 0 0 0 2px #ffffff inset;
      }
    }
  }
}

.scratchpad-window {
  display: flex;
  flex-direction: column;
  width: 100vw;
  height: 100vh;
  overflow: hidden;
  border: 1px solid var(--color-line);
  border-radius: 10px;
  background: var(--color-panel);
  color: var(--color-text);

  .scratchpad-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    height: 42px;
    padding: 0 10px 0 14px;
    flex: none;
    border-bottom: 1px solid var(--color-line);
    background: var(--color-panel-soft);
    cursor: move;
    user-select: none;

    .scratchpad-title-group {
      display: flex;
      align-items: center;
      gap: 8px;
      min-width: 0;
      flex: 1;

      .scratchpad-brand-icon {
        flex: none;
        color: var(--color-primary);
      }

      .scratchpad-title {
        font-size: var(--font-size-sm);
        line-height: 1;
        color: var(--color-text);
        white-space: nowrap;
      }

      .scratchpad-badge {
        display: inline-flex;
        align-items: center;
        justify-content: center;
        padding: 4px 8px;
        border: 1px solid var(--color-line);
        border-radius: 999px;
        background: var(--color-panel);
        color: var(--color-text-muted);
        font-size: 11px;
        line-height: 1;
        white-space: nowrap;
      }
    }

    .scratchpad-head-actions {
      display: flex;
      align-items: center;
      gap: 4px;
      flex: none;

      .scratchpad-icon-btn {
        display: inline-flex;
        align-items: center;
        justify-content: center;
        width: 28px;
        height: 28px;
        padding: 0;
        border: 1px solid transparent;
        border-radius: 6px;
        background: transparent;
        color: var(--color-text-secondary);
        cursor: pointer;

        :deep(.lucide) {
          display: block;
          flex: none;
        }

        &:hover {
          background: var(--color-panel);
          border-color: var(--color-line);
          color: var(--color-text);
        }

        &.is-active {
          background: var(--color-primary-soft);
          border-color: var(--color-info-line);
          color: var(--color-primary);
        }
      }
    }
  }

  .scratchpad-body {
    display: flex;
    flex: 1;
    min-height: 0;
    background: var(--color-panel);

    .scratchpad-textarea {
      width: 100%;
      height: 100%;
      padding: 14px 16px;
      border: 0;
      outline: none;
      resize: none;
      background: transparent;
      color: var(--color-text);
      font: inherit;
      font-size: var(--font-size-sm);
      line-height: 1.65;

      &::placeholder {
        color: var(--color-text-muted);
      }
    }
  }

  .scratchpad-footer {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding: 8px 12px;
    flex: none;
    border-top: 1px solid var(--color-line);
    background: var(--color-panel-soft);

    .scratchpad-meta {
      display: flex;
      align-items: center;
      gap: 8px;
      min-width: 0;
      font-size: var(--font-size-xs);
      color: var(--color-text-muted);

      .scratchpad-count {
        white-space: nowrap;
      }

      .scratchpad-shortcut {
        display: inline-flex;
        align-items: center;
        justify-content: center;
        padding: 4px 6px;
        border: 1px solid var(--color-line);
        border-radius: 4px;
        background: var(--color-panel);
        color: var(--color-text-secondary);
        font-size: 11px;
        line-height: 1;
        white-space: nowrap;
      }

      .scratchpad-status {
        color: var(--color-primary);
        white-space: nowrap;
        overflow: hidden;
        text-overflow: ellipsis;
      }
    }

    .scratchpad-actions {
      display: flex;
      align-items: center;
      gap: 6px;
      flex: none;

      .scratchpad-btn {
        display: inline-flex;
        align-items: center;
        justify-content: center;
        gap: 4px;
        height: 28px;
        padding: 0 10px;
        border: 1px solid var(--color-line);
        border-radius: 6px;
        background: var(--color-panel);
        color: var(--color-text-secondary);
        font: inherit;
        font-size: var(--font-size-xs);
        line-height: 1;
        white-space: nowrap;
        cursor: pointer;

        :deep(.lucide) {
          display: block;
          flex: none;
        }

        &:hover:not(:disabled) {
          border-color: var(--color-primary);
          color: var(--color-primary);
        }

        &:disabled {
          opacity: 0.45;
          cursor: not-allowed;
        }

        &.is-primary {
          border-color: var(--color-primary);
          background: var(--color-primary);
          color: #ffffff;

          &:hover:not(:disabled) {
            color: #ffffff;
            filter: brightness(0.95);
          }
        }
      }
    }
  }
}
</style>
