<template>
  <section
    v-if="visible"
    ref="panel"
    class="desktop-assistant-input"
    aria-label="和 NOVA 说话"
    tabindex="-1"
    @keydown.esc.stop.prevent="close"
    @paste="pasteImages"
    @pointerdown="dragWindow"
  >
    <div
      class="desktop-assistant-composer"
      @pointerenter="handlePointerEnter"
      @pointerleave="handlePointerLeave"
    >
      <button
        class="desktop-assistant-close"
        type="button"
        aria-label="收起输入框"
        title="收起 · Esc"
        @click="close"
      >
        <X :size="14" />
      </button>
      <div
        v-if="showResponse"
        class="desktop-assistant-response"
        aria-live="polite"
      >
        <MarkdownContent
          :text="
            responseTask.text ||
            responseTask.error ||
            (noteSaving || busy ? '思考中…' : '已停止回复')
          "
        />
        <AssistantChoices
          v-if="responseTask.status === 'completed'"
          :tools="responseTask.tools"
          :disabled="busy || submitting || modelSaving"
          @choose="submitChat"
        />
      </div>
      <AssistantImages
        :images="images"
        editable
        @remove="images = images.filter((image) => image.id !== $event)"
      />
      <div class="desktop-assistant-entry">
        <img class="desktop-assistant-avatar" :src="novaAvatarUrl" alt="" />
        <textarea
          ref="input"
          v-model="draft"
          class="desktop-assistant-textarea"
          aria-label="给 NOVA 发消息"
          :placeholder="
            quickNoteMode
              ? '记下要做的事、工作进展或想法…'
              : '发消息给 NOVA，支持粘贴图片'
          "
          maxlength="30000"
          rows="2"
          @keydown="handleKeydown"
        ></textarea>
      </div>
      <p v-if="error" class="desktop-assistant-error" role="alert">
        {{ error }}
        <button
          class="desktop-assistant-settings"
          type="button"
          @click="openSettings"
        >
          设置模型
        </button>
      </p>
      <div class="desktop-assistant-actions">
        <span
          class="desktop-assistant-hint"
          :title="
            quickNoteMode
              ? 'Enter 记录 · Shift+Enter 换行'
              : 'Enter 发送 · Shift+Enter 换行'
          "
          >{{
            quickNoteMode
              ? noteSaving
                ? "整理中，可继续输入"
                : "Enter 记录 · Shift+Enter 换行"
              : busy
                ? "回复中，可先输入下一条"
                : "Enter 发送 · Shift+Enter 换行"
          }}</span
        >
        <QuickNoteCapture
          ref="noteCapture"
          v-model="quickNoteMode"
          mode-toggle
          :draft="draft"
          :model="settings"
          :messages="noteMessages"
          :thread-id="task.threadId || ''"
          surface="desktop"
          @busy="noteSaving = $event"
          @captured="clearNoteDraft"
        />
        <AssistantModelSelect
          class="desktop-assistant-model"
          compact
          chat-menu
          :settings="settings"
          :providers="catalog.providers || []"
          :codex-accounts="catalog.codexAccounts || []"
          :runtime-models="catalog.runtimeModels || []"
          :disabled="busy || submitting || noteSaving"
          @change="settings = $event"
          @saving="modelSaving = $event"
          @error="error = $event"
          @menu-change="modelMenuOpen = $event"
        />
        <button
          class="desktop-assistant-send"
          type="button"
          :aria-label="
            quickNoteMode ? '记录便签' : busy ? '停止回复' : '发送消息'
          "
          :title="quickNoteMode ? '记录便签' : busy ? '停止回复' : '发送消息'"
          :disabled="
            busy && !quickNoteMode ? task.status === 'cancelling' : !canSend
          "
          @click="busy && !quickNoteMode ? stop() : send()"
        >
          <Square v-if="busy && !quickNoteMode" :size="13" /><ArrowUp
            v-else
            :size="17"
          />
        </button>
      </div>
    </div>
  </section>
</template>

<script setup>
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue"
import { ArrowUp, Square, X } from "lucide-vue-next"
import { appApi, assistantApi } from "@/api"
import { quickNotesApi } from "@/api/modules/quick-notes"
import AssistantModelSelect from "@/features/assistant/components/AssistantModelSelect.vue"
import QuickNoteCapture from "@/features/quick-notes/components/QuickNoteCapture.vue"
import AssistantImages from "@/features/assistant/components/AssistantImages.vue"
import AssistantChoices from "@/features/assistant/components/AssistantChoices.vue"
import { readAssistantImages } from "@/features/assistant/attachments"
import MarkdownContent from "@/components/MarkdownContent.vue"
import novaAvatarUrl from "@/assets/nova-avatar.webp?url"

const visible = ref(false)
const draft = ref("")
const quickNoteMode = ref(false)
const noteSaving = ref(false)
const noteCapture = ref(null)
const error = ref("")
const panel = ref(null)
const input = ref(null)
const catalog = ref({})
const images = ref([])
const modelSaving = ref(false)
const modelMenuOpen = ref(false)
const settings = ref({})
const task = ref({})
const noteTask = ref({})
const responseTask = computed(() =>
  noteTask.value.runId ? noteTask.value : task.value
)
// 桌面速记只读取当前输入和已经完成的一轮，不抓取其他会话。
const noteMessages = computed(() =>
  task.value.status === "completed"
    ? [
        {
          id: `${task.value.runId}-user`,
          role: "user",
          text: task.value.message
        },
        { id: task.value.runId, role: "assistant", text: task.value.text }
      ]
    : []
)
function clearNoteDraft(snapshot) {
  if (snapshot && draft.value === snapshot) draft.value = ""
}
const submitting = ref(false)
const busy = computed(() =>
  ["thinking", "working", "replying", "cancelling"].includes(task.value.status)
)
const showResponse = computed(
  () =>
    responseTask.value.surface === "desktop" &&
    responseTask.value.replyAtPet === false &&
    Boolean(responseTask.value.runId)
)
const canSend = computed(() =>
  quickNoteMode.value
    ? Boolean(
        draft.value.trim() &&
        settings.value.targetId &&
        settings.value.model &&
        !noteSaving.value &&
        !modelSaving.value
      )
    : (draft.value.trim() || images.value.length) &&
      !modelSaving.value &&
      !submitting.value &&
      !busy.value &&
      settings.value.enabled !== false
)
let sequence = 0
let eventVersion = 0
let disposed = false
let unfocusedTimer = null
let inputHovered = false
let resizeQueue = Promise.resolve()
const listeners = []

// 串行调整原生窗口，防止模型列表快速开合时旧的高度覆盖新高度。
function resizeInput() {
  resizeQueue = resizeQueue.then(async () => {
    if (disposed || !visible.value || !panel.value) return
    try {
      await assistantApi.desktopResize(
        Math.ceil(panel.value.getBoundingClientRect().height),
        modelMenuOpen.value
      )
    } catch (failure) {
      if (!disposed && visible.value)
        error.value = failure.message || String(failure)
    }
  })
  return resizeQueue
}

watch(panel, (element, _, onCleanup) => {
  if (!element) return
  const observer = new ResizeObserver(resizeInput)
  observer.observe(element)
  onCleanup(() => observer.disconnect())
})
watch(modelMenuOpen, resizeInput, { flush: "post" })
watch(visible, (value) => {
  if (!value) modelMenuOpen.value = false
})

function applyTask(snapshot) {
  task.value = snapshot
}

// 未聚焦且未悬浮时计时收起，重新交互后取消；旧回调不能收起重新打开的窗口。
function clearUnfocusedTimer() {
  if (unfocusedTimer === null) return
  window.clearTimeout(unfocusedTimer)
  unfocusedTimer = null
}

function isWindowFocused() {
  return document.hasFocus()
}

function scheduleUnfocusedClose() {
  clearUnfocusedTimer()
  if (disposed || !visible.value || isWindowFocused() || inputHovered) return
  const timer = window.setTimeout(() => {
    if (unfocusedTimer !== timer) return
    unfocusedTimer = null
    if (!disposed && visible.value && !isWindowFocused() && !inputHovered)
      close()
  }, 30_000)
  unfocusedTimer = timer
}

function handlePointerEnter() {
  inputHovered = true
  clearUnfocusedTimer()
}

function handlePointerLeave() {
  inputHovered = false
  scheduleUnfocusedClose()
}

function handleWindowFocus() {
  clearUnfocusedTimer()
}

function handleWindowBlur() {
  if (visible.value) scheduleUnfocusedClose()
}

function handleFocusIn() {
  if (isWindowFocused()) clearUnfocusedTimer()
}

// 图片和未发送草稿一起保留，关闭输入框不会取消正在回复的任务。
async function pasteImages(event) {
  const files = Array.from(event.clipboardData?.files || [])
  if (!files.some((file) => file.type.startsWith("image/"))) return
  event.preventDefault()
  try {
    images.value = await readAssistantImages(files, images.value)
  } catch (failure) {
    error.value = failure.message || String(failure)
  }
}

async function open() {
  sequence += 1
  clearUnfocusedTimer()
  inputHovered = false
  submitting.value = false
  visible.value = true
  error.value = ""
  await nextTick()
  input.value?.focus()
  resizeInput()
  if (!isWindowFocused()) scheduleUnfocusedClose()
}

async function close() {
  sequence += 1
  clearUnfocusedTimer()
  inputHovered = false
  visible.value = false
  await assistantApi.desktopClose()
}

// 只让输入框的空白区域拖动原生窗口，避免影响文本选择和按钮操作。
async function dragWindow(event) {
  if (
    event.button !== 0 ||
    event.target?.closest?.(
      "button, textarea, input, select, a, [role='button'], [role='combobox'], .assistant-chat-picker"
    )
  )
    return
  try {
    await assistantApi.desktopDrag()
  } catch (failure) {
    error.value = failure.message || String(failure)
  }
}

async function send() {
  if (!canSend.value) return
  // 速记是显式选择的输入模式，关闭选择后沿用普通桌面聊天。
  if (quickNoteMode.value) {
    await noteCapture.value?.capture()
    return
  }
  await submitChat(draft.value.trim(), true)
}

// 点击澄清选项沿用当前桌面对话，保留未发出的草稿和附件。
async function submitChat(message, fromComposer = false) {
  if (
    submitting.value ||
    busy.value ||
    modelSaving.value ||
    settings.value.enabled === false
  )
    return
  if (!settings.value.targetId || !settings.value.model) {
    error.value = "请先在设置 → 功能扩展中选择助手模型。"
    return
  }
  const current = sequence
  noteTask.value = {}
  const version = eventVersion
  const sentDraft = draft.value
  error.value = ""
  submitting.value = true
  try {
    const sentImages = fromComposer ? images.value : []
    const snapshot = await assistantApi.desktopSend(message, sentImages)
    if (disposed || current !== sequence) return
    if (version === eventVersion) applyTask(snapshot)
    // 输入窗由用户手动关闭，发送期间新输入的草稿继续保留。
    if (fromComposer) {
      if (draft.value === sentDraft) draft.value = ""
      images.value = images.value.filter((image) => !sentImages.includes(image))
    }
    await nextTick()
    if (!disposed && current === sequence) input.value?.focus()
  } catch (failure) {
    if (!disposed && current === sequence)
      error.value = failure.message || String(failure)
  } finally {
    if (!disposed && current === sequence) submitting.value = false
  }
}

async function stop() {
  try {
    await assistantApi.cancel(task.value.runId)
  } catch (failure) {
    error.value = failure.message || String(failure)
  }
}

function handleKeydown(event) {
  if (event.key === "Enter" && !event.shiftKey && !event.isComposing) {
    event.preventDefault()
    send()
  }
}

async function openSettings() {
  try {
    await appApi.showMainPanel({ toolId: "assistant-settings" })
    await close()
  } catch (failure) {
    error.value = failure.message || String(failure)
  }
}

onMounted(async () => {
  try {
    for (const subscribe of [
      () =>
        quickNotesApi.onAssistant((snapshot) => {
          if (!disposed) noteTask.value = snapshot
        }),
      () => assistantApi.onDesktopOpen(open),
      () =>
        assistantApi.onEvent((event) => {
          if (disposed) return
          if (event.type === "state") {
            eventVersion += 1
            applyTask(event.state)
          } else if (
            event.type === "text-delta" &&
            event.runId === task.value.runId &&
            busy.value
          ) {
            eventVersion += 1
            task.value = {
              ...task.value,
              status: "replying",
              text: (task.value.text || "") + event.text
            }
          }
        }),
      () =>
        appApi.onStateChangedReady((state) => {
          settings.value = state.appSettings?.agents?.assistant || {}
          if (state.providers) catalog.value = state.assistantCatalog || state
          if (settings.value.enabled === false) {
            clearUnfocusedTimer()
            visible.value = false
          }
        })
    ]) {
      const unsubscribe = await subscribe()
      if (disposed) {
        unsubscribe()
        return
      }
      listeners.push(unsubscribe)
    }
    window.addEventListener("focus", handleWindowFocus)
    window.addEventListener("blur", handleWindowBlur)
    document.addEventListener("focusin", handleFocusIn)
    catalog.value = await assistantApi.catalog()
    const state = await appApi.bootstrapQuickSwitch()
    if (disposed) return
    settings.value = state.appSettings?.agents?.assistant || {}
    const version = eventVersion
    const snapshot = await assistantApi.getState()
    if (disposed) return
    if (version === eventVersion) applyTask(snapshot)
    visible.value = true
    await nextTick()
    await resizeInput()
    const result = await assistantApi.desktopReady()
    if (!disposed) {
      visible.value = result.visible
      if (result.visible) await open()
    }
  } catch (failure) {
    if (!disposed) {
      error.value = failure.message || String(failure)
      visible.value = true
      try {
        await nextTick()
        await resizeInput()
        const result = await assistantApi.desktopReady()
        if (!disposed) visible.value = result.visible
      } catch {
        // 初始化错误保留在输入框中，下次快捷键可重新唤出。
      }
      scheduleUnfocusedClose()
    }
  }
})

onBeforeUnmount(() => {
  disposed = true
  sequence += 1
  clearUnfocusedTimer()
  window.removeEventListener("focus", handleWindowFocus)
  window.removeEventListener("blur", handleWindowBlur)
  document.removeEventListener("focusin", handleFocusIn)
  listeners.forEach((unsubscribe) => unsubscribe())
})
</script>

<style scoped lang="less">
.desktop-assistant-input {
  padding: 4px;
  outline: none;
  .desktop-assistant-composer {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 12px;
    border: 1px solid var(--color-line);
    border-radius: 14px;
    background: var(--color-panel);
    box-shadow: 0 1px 4px rgba(29, 71, 129, 0.14);
    color: var(--color-text);
    cursor: move;
    font-size: var(--font-size-sm);
    &:focus-within {
      border-color: var(--color-primary);
    }
    .desktop-assistant-close {
      position: absolute;
      top: 8px;
      right: 8px;
      z-index: 1;
      display: flex;
      align-items: center;
      justify-content: center;
      width: 24px;
      height: 24px;
      padding: 0;
      border: 0;
      border-radius: 6px;
      background: var(--color-panel);
      color: var(--color-text-muted);
      cursor: pointer;
      &:hover {
        background: var(--color-panel-soft);
      }
    }
    .desktop-assistant-entry {
      display: flex;
      align-items: flex-start;
      gap: 6px;
      flex: none;
      .desktop-assistant-avatar {
        width: 22px;
        height: 22px;
        flex: none;
        margin-top: 2px;
        object-fit: contain;
      }
      .desktop-assistant-textarea {
        min-width: 0;
        min-height: 48px;
        flex: 1;
        padding: 4px 24px 4px 2px;
        resize: none;
        border: 0;
        outline: none;
        background: transparent;
        color: inherit;
        font: inherit;
        line-height: 1.6;
        &::placeholder {
          color: var(--color-text-muted);
        }
      }
    }
    .desktop-assistant-error,
    .desktop-assistant-response {
      min-height: 0;
      margin: 0;
      overflow: auto;
      overflow-wrap: anywhere;
      line-height: 1.6;
    }
    .desktop-assistant-error {
      max-height: 42px;
      color: var(--color-danger);
      .desktop-assistant-settings {
        padding: 0 4px;
        border: 0;
        background: transparent;
        color: var(--color-primary);
        cursor: pointer;
        font: inherit;
      }
    }
    .desktop-assistant-response {
      flex: 1;
      max-height: 64px;
      padding: 0 24px 6px 0;
      border-bottom: 1px solid var(--color-line);
    }
    .desktop-assistant-actions {
      display: flex;
      align-items: center;
      gap: 8px;
      flex: none;
      .desktop-assistant-model {
        width: 144px;
        min-width: 0;
        flex: none;
      }
      .desktop-assistant-hint {
        flex: 1;
        min-width: 0;
        color: var(--color-text-muted);
        font-size: var(--font-size-xs);
        white-space: nowrap;
        overflow: hidden;
        text-overflow: ellipsis;
      }
      .desktop-assistant-send {
        display: flex;
        width: 32px;
        height: 32px;
        align-items: center;
        justify-content: center;
        flex: none;
        padding: 0;
        border: 0;
        border-radius: 50%;
        background: var(--color-primary-solid);
        color: #fff;
        cursor: pointer;
        &:disabled {
          opacity: 0.4;
          cursor: default;
        }
      }
    }
  }
}
</style>
