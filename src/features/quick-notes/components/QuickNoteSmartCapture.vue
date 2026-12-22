<template>
  <BaseModal
    v-show="open"
    class="smart-record-modal"
    :class="{ 'smart-record-drawer': drawer }"
    role="dialog"
    aria-modal="true"
    aria-label="智能记录"
    @close="$emit('close')"
    @keydown.esc.stop="$emit('close')"
  >
    <div class="smart-record">
      <header class="smart-head">
        <span class="smart-symbol" aria-hidden="true">
          <Sparkles :size="18" />
        </span>
        <div class="smart-heading">
          <div class="smart-title-row">
            <h2 class="smart-title">智能记录</h2>
            <span class="smart-status-pill" :class="`is-${stageState.tone}`">
              {{ stageState.label }}
            </span>
          </div>
        </div>
        <button
          class="smart-close-btn"
          type="button"
          title="关闭（Esc）"
          aria-label="关闭智能记录"
          @click="$emit('close')"
        >
          <X :size="16" />
        </button>
      </header>

      <div class="smart-body">
        <section class="smart-source-pane">
          <div class="smart-pane-head">
            <div class="smart-pane-title">
              <span>原始内容</span>
              <span class="smart-char-count">{{ text.length }} 字</span>
            </div>
            <div class="smart-pane-actions">
              <label class="smart-ghost-btn" :class="{ 'is-disabled': busy }">
                <Upload :size="13" />
                <span>导入文本</span>
                <input
                  type="file"
                  class="smart-file-input"
                  :disabled="busy"
                  accept=".txt,.md,text/plain,text/markdown"
                  @change="importText"
                />
              </label>
              <button
                class="smart-ghost-btn"
                type="button"
                :disabled="busy || !text"
                @click="clearSource"
              >
                <Trash2 :size="13" />
                <span>清空</span>
              </button>
            </div>
          </div>

          <textarea
            ref="input"
            v-model="text"
            class="smart-textarea"
            placeholder="输入想法、工作进展或待办事项，例如：明天下午三点提醒我提交发布检查，顺便修复登录页和预约页分值不同步的问题并补回归。（Ctrl + Enter 快速分析）"
            maxlength="100000"
            aria-label="智能记录原文"
            :disabled="busy"
            @keydown.ctrl.enter.prevent="analyze"
            @keydown.meta.enter.prevent="analyze"
          ></textarea>

          <div class="smart-model-bar">
            <div class="smart-model-row">
              <select
                v-model="customModel"
                class="smart-select"
                aria-label="智能记录模型模式"
                :disabled="busy"
              >
                <option :value="false">跟随助手模型</option>
                <option :value="true">单独选择模型</option>
              </select>
              <AssistantModelSelect
                v-if="customModel"
                :settings="model"
                :providers="providers"
                :codex-accounts="codexAccounts"
                :runtime-models="runtimeModels"
                :persist="false"
                @change="model = $event"
                @error="error = $event"
              />
            </div>

            <div class="smart-analyze-actions">
              <button
                v-if="busy"
                class="smart-btn"
                type="button"
                @click="cancel"
              >
                停止分析
              </button>
              <button
                v-else
                class="smart-btn is-accent"
                type="button"
                :disabled="!text.trim()"
                @click="analyze"
              >
                <Sparkles :size="14" />
                <span>{{ preview ? "重新分析" : "分析并优化" }}</span>
              </button>
            </div>
          </div>
        </section>

        <section v-if="!drawer || busy || preview" class="smart-result-pane">
          <div class="smart-pane-head">
            <div class="smart-pane-title">
              <Sparkles :size="15" class="smart-pane-icon" />
              <span>AI 优化预览</span>
            </div>
            <div v-if="preview" class="smart-pane-actions">
              <button
                class="smart-ghost-btn"
                :class="{ 'is-active': showOriginal }"
                type="button"
                @click="showOriginal = !showOriginal"
              >
                <ArrowLeftRight :size="13" />
                <span>{{ showOriginal ? "收起原文" : "对比原文" }}</span>
              </button>
            </div>
          </div>

          <div v-if="busy" class="smart-state-card" role="status">
            <LoaderCircle :size="24" class="smart-spin" />
            <span class="smart-state-title">正在理解原文并优化表达…</span>
            <p class="smart-state-desc">
              AI 正在润色正文、提炼标题与标签，并识别分类、待办与提醒时间。
            </p>
          </div>

          <div v-else-if="!preview" class="smart-state-card" role="status">
            <Sparkles :size="24" class="smart-empty-icon" />
            <span class="smart-state-title">等待分析原始内容</span>
            <p class="smart-state-desc">
              点击「分析并优化」后，可预览并微调优化后的正文、标题、分组、分类、标签与待办，确认后再保存。
            </p>
          </div>

          <div v-else class="smart-result-scroll">
            <div v-if="sourceChanged" class="smart-stale-banner" role="status">
              <span>左侧原文已修改，当前预览基于上次分析内容。</span>
              <button class="smart-inline-btn" type="button" @click="analyze">
                重新分析
              </button>
            </div>

            <div class="smart-card">
              <label class="smart-field">
                <span class="smart-field-label">
                  <FileText :size="13" />
                  建议标题
                </span>
                <input
                  v-model="preview.title"
                  class="smart-input"
                  maxlength="160"
                  placeholder="填写便签标题"
                />
              </label>

              <div class="smart-grid">
                <label class="smart-field">
                  <span class="smart-field-label">记录类型</span>
                  <select v-model="preview.type" class="smart-input">
                    <option
                      v-for="item in noteTypes"
                      :key="item.id"
                      :value="item.id"
                    >
                      {{ item.label }}
                    </option>
                  </select>
                </label>
                <label class="smart-field">
                  <span class="smart-field-label">事项日期</span>
                  <input
                    v-model="preview.occurredOn"
                    class="smart-input"
                    type="date"
                  />
                </label>
                <label class="smart-field">
                  <span class="smart-field-label">
                    <Folder :size="13" />
                    项目分组
                  </span>
                  <select
                    v-model="preview.groupId"
                    class="smart-input"
                    @change="preview.newGroup = null"
                  >
                    <option
                      v-for="folder in groups"
                      :key="folder.id"
                      :value="folder.id"
                    >
                      {{ folder.name }}
                    </option>
                  </select>
                </label>
                <label class="smart-field">
                  <span class="smart-field-label">
                    <Layers :size="13" />
                    分类
                  </span>
                  <select
                    v-model="preview.categoryId"
                    class="smart-input"
                    @change="preview.newCategory = null"
                  >
                    <option
                      v-for="folder in categories"
                      :key="folder.id"
                      :value="folder.id"
                    >
                      {{ folder.name }}
                    </option>
                  </select>
                </label>
              </div>

              <div
                v-if="preview.newGroup?.name || preview.newCategory?.name"
                class="smart-proposals"
              >
                <span v-if="preview.newGroup?.name" class="smart-proposal-pill">
                  将新建分组：{{ preview.newGroup.name }}
                </span>
                <span
                  v-if="preview.newCategory?.name"
                  class="smart-proposal-pill"
                >
                  将新建分类：{{ preview.newCategory.name }}
                </span>
              </div>

              <label class="smart-field">
                <span class="smart-field-label">
                  <Tags :size="13" />
                  标签（逗号分隔）
                </span>
                <input
                  v-model="tags"
                  class="smart-input"
                  placeholder="例如：登录页，分值同步，回归测试"
                />
              </label>
              <div v-if="parsedTags.length" class="smart-tag-pills">
                <span
                  v-for="tag in parsedTags"
                  :key="tag"
                  class="smart-tag-pill"
                >
                  #{{ tag }}
                </span>
              </div>
            </div>

            <div class="smart-card">
              <div class="smart-card-head">
                <span class="smart-field-label">
                  <NotebookPen :size="13" />
                  优化后正文（可直接编辑）
                </span>
                <span class="smart-char-count">
                  {{ (preview.content || "").length }} 字
                </span>
              </div>
              <div v-if="showOriginal" class="smart-diff-origin">
                <span class="smart-diff-label">分析前原文</span>
                <pre class="smart-diff-text">{{ snapshot }}</pre>
              </div>
              <textarea
                v-model="preview.content"
                class="smart-preview-textarea"
                aria-label="整理后正文"
                placeholder="整理后的正文内容"
              ></textarea>
            </div>

            <div v-if="preview.type === 'worklog'" class="smart-card">
              <div class="smart-card-head">
                <span class="smart-field-label">
                  <ListTodo :size="13" />
                  工作留痕信息
                </span>
              </div>
              <WorkTrackingFields
                v-if="!preserveWorkTracking"
                v-model="preview.workTracking"
                :disabled="saving"
              />
              <div class="smart-grid">
                <label
                  v-for="(label, field) in workFields"
                  :key="field"
                  class="smart-field"
                >
                  <span class="smart-field-label">{{ label }}</span>
                  <textarea
                    v-model="preview.worklog[field]"
                    class="smart-mini-textarea"
                    rows="2"
                    :placeholder="`${label}留空表示未提及`"
                  ></textarea>
                </label>
              </div>
            </div>

            <div class="smart-card">
              <div class="smart-card-head">
                <span class="smart-field-label">
                  <ListTodo :size="13" />
                  提取待办（{{ preview.tasks.length }}）
                </span>
                <button
                  class="smart-ghost-btn"
                  type="button"
                  @click="addTaskSuggestion"
                >
                  <Plus :size="13" />
                  <span>添加待办</span>
                </button>
              </div>
              <div v-if="preview.tasks.length" class="smart-list">
                <div
                  v-for="(task, index) in preview.tasks"
                  :key="task.id"
                  class="smart-list-row"
                >
                  <input
                    v-model="task.title"
                    class="smart-input"
                    placeholder="填写待办事项"
                  />
                  <input
                    v-model="task.dueDate"
                    class="smart-date-input"
                    type="date"
                    aria-label="待办截止日期"
                  />
                  <button
                    class="smart-icon-btn"
                    type="button"
                    aria-label="移除建议待办"
                    @click="removeTaskSuggestion(index)"
                  >
                    <X :size="13" />
                  </button>
                </div>
              </div>
              <p v-else class="smart-empty-inline">未提取到待办事项</p>

              <div class="smart-divider"></div>

              <div class="smart-card-head">
                <span class="smart-field-label">
                  <Bell :size="13" />
                  定时提醒（{{ preview.reminders.length }}）
                </span>
                <button
                  class="smart-ghost-btn"
                  type="button"
                  @click="addReminderSuggestion"
                >
                  <Plus :size="13" />
                  <span>添加提醒</span>
                </button>
              </div>
              <div v-if="preview.reminders.length" class="smart-list">
                <div
                  v-for="(plan, index) in preview.reminders"
                  :key="index"
                  class="smart-list-row"
                >
                  <input
                    v-model="plan.localAt"
                    class="smart-input"
                    type="datetime-local"
                    step="1"
                    :min="localInput(Date.now() + 1000, true)"
                  />
                  <button
                    class="smart-icon-btn"
                    type="button"
                    aria-label="移除建议提醒"
                    @click="preview.reminders.splice(index, 1)"
                  >
                    <X :size="13" />
                  </button>
                </div>
              </div>
              <p v-else class="smart-empty-inline">未设置定时提醒</p>
              <p v-if="preview.pendingTime" class="smart-warning-note">
                {{ preview.pendingTime }}
              </p>
            </div>
          </div>
        </section>
      </div>

      <p v-if="error" class="smart-banner is-error" role="alert">{{ error }}</p>
      <p v-else-if="feedback" class="smart-banner is-success" role="status">
        {{ feedback }}
      </p>

      <footer class="smart-footer">
        <span v-if="!drawer" class="smart-footer-tip">
          确认保存后写入优化结果，原始内容同步存档可随时回看。
        </span>
        <div class="smart-footer-actions">
          <button class="smart-btn" type="button" @click="$emit('close')">
            {{ preview ? "稍后确认" : "取消" }}
          </button>
          <button
            v-if="preview && task?.id"
            class="smart-btn"
            type="button"
            :disabled="busy || saving"
            @click="discardPreview"
          >
            废弃草稿
          </button>
          <button
            v-if="!applyOnly"
            class="smart-btn"
            type="button"
            :disabled="busy || saving || !text.trim()"
            title="跳过 AI 优化，直接把左侧原文存为普通便签"
            @click="saveOriginal"
          >
            仅保存原文
          </button>
          <button
            v-if="preview && !applyOnly"
            class="smart-btn"
            type="button"
            :disabled="busy || saving"
            @click="confirm(false, false)"
          >
            {{ saving ? "保存中…" : "确认并保存" }}
          </button>
          <button
            class="smart-btn is-primary"
            type="button"
            :disabled="busy || saving || !text.trim()"
            @click="preview ? confirm(false, !applyOnly) : analyze()"
          >
            <Sparkles :size="14" />
            <span>{{
              saving
                ? "保存中…"
                : preview
                  ? applyOnly
                    ? "应用到便签"
                    : "保存并查看详情"
                  : "分析并优化"
            }}</span>
          </button>
        </div>
      </footer>
    </div>
  </BaseModal>
</template>

<script setup>
import { computed, nextTick, onBeforeUnmount, ref, watch } from "vue"
import {
  ArrowLeftRight,
  Bell,
  FileText,
  Folder,
  Layers,
  ListTodo,
  LoaderCircle,
  NotebookPen,
  Plus,
  Sparkles,
  Tags,
  Trash2,
  Upload,
  X
} from "lucide-vue-next"
import BaseModal from "@/components/BaseModal.vue"
import AssistantModelSelect from "@/features/assistant/components/AssistantModelSelect.vue"
import WorkTrackingFields from "./WorkTrackingFields.vue"
import { quickNotesApi } from "@/api/modules/quick-notes"
import {
  localInput,
  noteTypes,
  reminderAt,
  workProgressError
} from "@/features/quick-notes/constant"

const props = defineProps({
  open: Boolean,
  drawer: Boolean, // 日历快捷入口使用右侧抽屉。
  applyOnly: Boolean,
  preserveWorkTracking: Boolean,
  editorNoteId: { type: String, default: "" },
  initialText: { type: String, default: "" },
  folders: { type: Array, default: () => [] },
  providers: { type: Array, default: () => [] },
  codexAccounts: { type: Array, default: () => [] },
  runtimeModels: { type: Array, default: () => [] }
})
const emit = defineEmits(["close", "saved", "apply"])

const text = ref("")
const input = ref(null)
const preview = ref(null)
const tags = ref("")
const model = ref({})
const customModel = ref(false)
const task = ref(null)
const busy = ref(false)
const saving = ref(false)
const error = ref("")
const feedback = ref("")
const showOriginal = ref(false)
const snapshot = ref("")
const workFields = {
  process: "处理过程",
  result: "实际结果",
  blockers: "问题与阻塞",
  next: "下一步计划"
}
const groups = computed(() =>
  props.folders.filter((folder) => folder.kind === "group" && !folder.archived)
)
const categories = computed(() =>
  props.folders.filter(
    (folder) => folder.kind === "category" && !folder.archived
  )
)
const parsedTags = computed(() => [
  ...new Set(
    tags.value
      .split(/[,，\n]+/)
      .map((value) => value.trim())
      .filter(Boolean)
  )
])
const sourceChanged = computed(
  () => Boolean(preview.value) && text.value !== snapshot.value
)
const stageState = computed(() => {
  if (busy.value) return { label: "AI 整理中", tone: "primary" }
  if (sourceChanged.value) return { label: "原文已变更", tone: "warning" }
  if (preview.value) return { label: "已生成预览", tone: "success" }
  return { label: "待分析", tone: "muted" }
})
let timer
let disposed = false
let generation = 0

function clearSource() {
  task.value = null
  text.value = ""
  preview.value = null
  snapshot.value = ""
  showOriginal.value = false
  error.value = ""
  feedback.value = ""
}

watch(
  () => props.open,
  async (open) => {
    if (!open) return
    error.value = ""
    feedback.value = ""
    if (props.applyOnly && !busy.value && !task.value) {
      text.value = props.initialText
      preview.value = null
      snapshot.value = ""
      showOriginal.value = false
    }
    await nextTick()
    input.value?.focus()
    if (!customModel.value) {
      try {
        const options = await quickNotesApi.invoke("options")
        model.value = options.model
      } catch (failure) {
        error.value = failure.message || String(failure)
      }
    }
  }
)

// 预览请求沿用后台捕获，关闭弹框仍可完成；正式便签在确认之前不会创建。
async function analyze() {
  if (busy.value || saving.value || !text.value.trim()) return
  const previous = task.value?.id
  const run = ++generation
  busy.value = true
  error.value = ""
  feedback.value = ""
  preview.value = null
  showOriginal.value = false
  snapshot.value = text.value
  try {
    const capture = await quickNotesApi.invoke("capture", {
      requestId: crypto.randomUUID(),
      text: snapshot.value,
      preview: true,
      model: customModel.value ? model.value : undefined,
      source: {
        type: "tool-preview",
        ...(props.applyOnly && props.editorNoteId
          ? { editorNoteId: props.editorNoteId }
          : {}),
        timeZone: Intl.DateTimeFormat().resolvedOptions().timeZone
      }
    })
    if (disposed || run !== generation) return
    task.value = capture
    await check(run, previous)
  } catch (failure) {
    if (!disposed && run === generation) {
      error.value = failure.message || String(failure)
      busy.value = false
    }
  }
}

function showPreview(result) {
  const next = JSON.parse(JSON.stringify(result.result))
  next.type = next.type || "note"
  next.groupId = next.groupId || "inbox"
  next.categoryId = next.categoryId || "uncategorized"
  next.occurredOn = next.occurredOn || ""
  next.worklog = {
    process: "",
    result: "",
    blockers: "",
    next: "",
    ...(next.worklog || {})
  }
  next.tasks = (next.tasks || []).map((item) => ({
    dueDate: "",
    status: "pending",
    priority: "normal",
    ...item
  }))
  next.reminders = (next.reminders || []).map((plan) => ({
    ...plan,
    localAt: localInput(plan.nextFireAt, true)
  }))
  preview.value = next
  tags.value = (next.tags || []).join("，")
}

// 通过持久化的捕获 ID 恢复同一份 AI 草稿，不重新请求模型。
async function resumeCapture(captureId) {
  clearTimeout(timer)
  const run = ++generation
  task.value = null
  preview.value = null
  text.value = ""
  snapshot.value = ""
  busy.value = true
  error.value = ""
  feedback.value = ""
  try {
    const result = await quickNotesApi.invoke("capture-state", {
      requestId: captureId
    })
    if (disposed || run !== generation) return
    if (
      !["preview", "failed", "cancelled", "interrupted"].includes(result.status)
    ) {
      throw new Error("该草稿已处理或尚未完成，请刷新记录。")
    }
    task.value = result
    text.value = result.sourceText
    snapshot.value = result.sourceText
    showOriginal.value = result.status === "preview"
    preview.value = null
    if (result.status === "preview") showPreview(result)
    else error.value = result.error || "请重新分析原始内容"
  } catch (failure) {
    if (!disposed && run === generation) {
      preview.value = null
      task.value = null
      error.value = failure.message || String(failure)
    }
  } finally {
    if (run === generation) busy.value = false
  }
}
defineExpose({ resumeCapture })

async function check(run, previous) {
  if (disposed || run !== generation) return
  try {
    const result = await quickNotesApi.invoke("capture-state", {
      requestId: task.value.requestId
    })
    if (disposed || run !== generation) return
    task.value = result
    if (result.status === "running") {
      timer = window.setTimeout(() => check(run, previous), 1000)
      return
    }
    busy.value = false
    if (result.status === "preview") {
      showPreview(result)
      if (previous && previous !== result.id) {
        await quickNotesApi.invoke("capture-discard", { id: previous })
      }
    } else {
      error.value = result.error || "分析未完成，原文已保留"
    }
  } catch (failure) {
    if (!disposed && run === generation) {
      error.value = failure.message || String(failure)
      busy.value = false
    }
  }
}

async function confirm(original = false, openDetail = false) {
  if (saving.value) return
  error.value = ""
  const note = original
    ? { content: text.value, tasks: [], reminders: [] }
    : {
        ...preview.value,
        occurredOn: preview.value.occurredOn || null,
        workTracking:
          preview.value.type === "worklog" ? preview.value.workTracking : null,
        tags: parsedTags.value,
        tasks: (preview.value.tasks || [])
          .filter((item) => item.title?.trim())
          .map((item) => ({
            ...item,
            dueDate: item.dueDate || null
          })),
        reminders: (preview.value.reminders || []).map((plan) => {
          const at = reminderAt(plan)
          const { localAt, ...value } = plan
          return {
            ...value,
            nextFireAt: at,
            schedule: { ...plan.schedule, at }
          }
        })
      }
  if (!props.preserveWorkTracking && note.type === "worklog") {
    error.value = workProgressError(note.workTracking)
    if (error.value) return
  }
  if (note.reminders.some((plan) => !(plan.nextFireAt > Date.now()))) {
    error.value = "提醒时间必须晚于当前时间，请重新选择"
    return
  }
  saving.value = true
  try {
    if (props.applyOnly) {
      emit("apply", note, task.value?.id)
      emit("close")
      preview.value = null
      task.value = null
      return
    }
    const saved =
      !original && task.value?.status === "preview"
        ? await quickNotesApi.invoke("capture-save", {
            id: task.value.id,
            note
          })
        : await quickNotesApi.invoke("save", {
            ...note,
            ...(original && task.value?.status === "preview"
              ? { appliedCaptureIds: [task.value.id] }
              : {})
          })
    if (text.value === snapshot.value || original) text.value = ""
    preview.value = null
    task.value = null
    snapshot.value = ""
    feedback.value = "便签已保存"
    emit("saved", saved, { openDetail })
    emit("close")
  } catch (failure) {
    error.value = failure.message || String(failure)
  } finally {
    saving.value = false
  }
}

// 任务与提醒复用同一 ID，移除建议任务时一起移除其关联提醒。
function addTaskSuggestion() {
  preview.value.tasks.push({
    id: crypto.randomUUID(),
    title: "",
    status: "pending",
    priority: "normal",
    dueDate: ""
  })
}

function removeTaskSuggestion(index) {
  const item = preview.value.tasks[index]
  preview.value.reminders = preview.value.reminders.filter(
    (plan) => plan.taskId !== item.id
  )
  preview.value.tasks.splice(index, 1)
}

function addReminderSuggestion() {
  const at = Date.now() + 600000
  preview.value.reminders.push({
    taskId: "",
    enabled: true,
    nextFireAt: at,
    localAt: localInput(at, true),
    schedule: {
      at,
      repeat: "once",
      sound: true,
      timeZone: Intl.DateTimeFormat().resolvedOptions().timeZone
    }
  })
}

function saveOriginal() {
  return confirm(true, false)
}

async function discardPreview() {
  if (!task.value?.id || saving.value) return
  saving.value = true
  try {
    await quickNotesApi.invoke("capture-discard", { id: task.value.id })
    clearSource()
    emit("close")
  } catch (failure) {
    error.value = failure.message || String(failure)
  } finally {
    saving.value = false
  }
}

async function cancel() {
  const requestId = task.value?.status === "running" && task.value.requestId
  const run = ++generation
  clearTimeout(timer)
  try {
    if (requestId) {
      const result = await quickNotesApi.invoke("capture-cancel", { requestId })
      if (!disposed && run === generation) task.value = result
    }
  } catch (failure) {
    if (!disposed && run === generation)
      error.value = failure.message || String(failure)
  } finally {
    if (run === generation) busy.value = false
  }
}

async function importText(event) {
  const file = event.target.files[0]
  if (file) {
    const value = await file.text()
    text.value = value.slice(0, 100000)
  }
  event.target.value = ""
}

onBeforeUnmount(() => {
  disposed = true
  clearTimeout(timer)
})
</script>

<style scoped lang="less">
.smart-record-modal {
  z-index: 50;
  :deep(.base-modal__panel) {
    width: min(1120px, calc(100vw - 48px));
    height: min(760px, calc(100vh - 48px));
    max-height: calc(100vh - 48px);
    border-radius: 14px;
  }
  :deep(.base-modal__content) {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-height: 0;
    padding: 0;
    overflow: hidden;
  }
  .smart-record {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-height: 0;
    background: var(--color-panel);
    color: var(--color-text);
    .smart-head {
      display: flex;
      flex: none;
      align-items: center;
      gap: 12px;
      padding: 16px 20px;
      border-bottom: 1px solid var(--color-line);
      .smart-symbol {
        display: inline-flex;
        width: 38px;
        height: 38px;
        flex: none;
        align-items: center;
        justify-content: center;
        border: 1px solid var(--color-info-line);
        border-radius: 10px;
        background: var(--color-primary-soft);
        color: var(--color-primary);
      }
      .smart-heading {
        display: flex;
        flex: 1;
        min-width: 0;
        flex-direction: column;
        gap: 3px;
        .smart-title-row {
          display: flex;
          align-items: center;
          gap: 8px;
          .smart-title {
            margin: 0;
            font-size: var(--font-size-lg);
            line-height: 1.25;
          }
          .smart-status-pill {
            display: inline-flex;
            align-items: center;
            height: 22px;
            padding: 0 8px;
            border: 1px solid var(--color-line);
            border-radius: 999px;
            background: var(--color-panel-soft);
            color: var(--color-text-muted);
            font-size: var(--font-size-xs);
            white-space: nowrap;
            &.is-primary {
              border-color: var(--color-info-line);
              background: var(--color-primary-soft);
              color: var(--color-primary);
            }
            &.is-success {
              border-color: var(--color-success-line);
              background: var(--color-success-soft);
              color: var(--color-success);
            }
            &.is-warning {
              border-color: var(--color-warning-line);
              background: var(--color-warning-soft);
              color: var(--color-warning);
            }
          }
        }
        .smart-subtitle {
          margin: 0;
          color: var(--color-text-muted);
          font-size: var(--font-size-sm);
          line-height: 1.45;
        }
      }
      .smart-close-btn {
        display: inline-grid;
        width: 34px;
        height: 34px;
        flex: none;
        place-items: center;
        padding: 0;
        border: 1px solid var(--color-line);
        border-radius: 8px;
        background: var(--color-panel);
        color: var(--color-text-muted);
        cursor: pointer;
        &:hover {
          border-color: var(--color-primary);
          background: var(--color-primary-soft);
          color: var(--color-primary);
        }
      }
    }
    .smart-body {
      display: flex;
      flex: 1;
      min-height: 0;
      overflow: hidden;
      .smart-source-pane {
        display: flex;
        flex: 0 0 46%;
        min-width: 0;
        flex-direction: column;
        gap: 12px;
        padding: 16px 20px;
        border-right: 1px solid var(--color-line);
        background: var(--color-panel-soft);
        .smart-textarea {
          flex: 1;
          width: 100%;
          min-height: 220px;
          padding: 12px 14px;
          border: 1px solid var(--color-line);
          border-radius: 10px;
          background: var(--color-panel);
          color: var(--color-text);
          font: inherit;
          font-size: var(--font-size-sm);
          line-height: 1.7;
          resize: none;
          transition: border-color 0.15s ease;
          &:hover:not(:disabled) {
            border-color: var(--color-line-strong);
          }
          &:focus {
            border-color: var(--color-primary);
            outline: none;
          }
          &::-webkit-scrollbar {
            width: 6px;
            height: 6px;
          }
          &::-webkit-scrollbar-track {
            background: transparent;
          }
          &::-webkit-scrollbar-thumb {
            border-radius: 999px;
            background: transparent;
          }
          &:hover::-webkit-scrollbar-thumb {
            background: color-mix(
              in srgb,
              var(--color-line-strong) 85%,
              transparent
            );
          }
          &::-webkit-scrollbar-thumb:hover {
            background: var(--color-text-soft);
          }
        }
        .smart-model-bar {
          display: flex;
          flex-wrap: nowrap;
          align-items: center;
          justify-content: space-between;
          gap: 8px;
          .smart-model-row {
            display: flex;
            flex: 1;
            min-width: 0;
            flex-wrap: nowrap;
            align-items: center;
            gap: 6px;
            .smart-select {
              flex: none;
              padding: 0 8px;
            }
            :deep(.assistant-model-control) {
              flex: 1;
              min-width: 0;
              height: 34px;
              border-radius: 8px;
              transition: border-color 0.15s ease;
              &:hover {
                border-color: var(--color-primary);
              }
            }
            :deep(.assistant-model-field) {
              width: 100%;
              min-width: 0;
            }
          }
          .smart-analyze-actions {
            display: flex;
            flex: none;
            align-items: center;
            gap: 8px;
          }
        }
      }
      .smart-result-pane {
        display: flex;
        flex: 1;
        min-width: 0;
        min-height: 0;
        flex-direction: column;
        gap: 12px;
        padding: 16px 20px;
        overflow: hidden;
        .smart-state-card {
          display: flex;
          flex: 1;
          flex-direction: column;
          align-items: center;
          justify-content: center;
          gap: 10px;
          padding: 32px 24px;
          border: 1px dashed var(--color-line-strong);
          border-radius: 12px;
          background: var(--color-panel-soft);
          color: var(--color-text-muted);
          text-align: center;
          .smart-empty-icon,
          .smart-spin {
            color: var(--color-primary);
          }
          .smart-spin {
            animation: smart-spin 1s linear infinite;
          }
          .smart-state-title {
            color: var(--color-text);
            font-size: var(--font-size-base);
          }
          .smart-state-desc {
            max-width: 360px;
            margin: 0;
            font-size: var(--font-size-sm);
            line-height: 1.6;
          }
        }
        .smart-result-scroll {
          display: flex;
          flex: 1;
          min-height: 0;
          flex-direction: column;
          gap: 12px;
          overflow-y: auto;
          padding-right: 4px;
          &::-webkit-scrollbar {
            width: 6px;
            height: 6px;
          }
          &::-webkit-scrollbar-track {
            background: transparent;
          }
          &::-webkit-scrollbar-thumb {
            border-radius: 999px;
            background: transparent;
          }
          &:hover::-webkit-scrollbar-thumb {
            background: color-mix(
              in srgb,
              var(--color-line-strong) 85%,
              transparent
            );
          }
          &::-webkit-scrollbar-thumb:hover {
            background: var(--color-text-soft);
          }
          .smart-stale-banner {
            display: flex;
            align-items: center;
            justify-content: space-between;
            gap: 10px;
            padding: 8px 12px;
            border: 1px solid var(--color-warning-line);
            border-radius: 8px;
            background: var(--color-warning-soft);
            color: var(--color-warning);
            font-size: var(--font-size-xs);
            .smart-inline-btn {
              flex: none;
              padding: 3px 10px;
              border: 1px solid var(--color-warning-line);
              border-radius: 6px;
              background: var(--color-panel);
              color: var(--color-warning);
              font: inherit;
              cursor: pointer;
              &:hover {
                border-color: var(--color-warning);
              }
            }
          }
          .smart-card {
            display: flex;
            flex-direction: column;
            gap: 10px;
            padding: 14px;
            border: 1px solid var(--color-line);
            border-radius: 10px;
            background: var(--color-panel-soft);
            .smart-card-head {
              display: flex;
              align-items: center;
              justify-content: space-between;
              gap: 8px;
            }
            .smart-grid {
              display: grid;
              grid-template-columns: repeat(2, minmax(0, 1fr));
              gap: 10px;
            }
            .smart-field {
              display: flex;
              min-width: 0;
              flex-direction: column;
              gap: 5px;
            }
            .smart-field-label {
              display: inline-flex;
              align-items: center;
              gap: 5px;
              color: var(--color-text-muted);
              font-size: var(--font-size-xs);
              line-height: 1;
              :deep(.lucide) {
                display: block;
                flex: none;
              }
            }
            .smart-input,
            .smart-date-input,
            .smart-mini-textarea,
            .smart-preview-textarea {
              width: 100%;
              min-width: 0;
              padding: 7px 10px;
              border: 1px solid var(--color-line);
              border-radius: 8px;
              background: var(--color-panel);
              color: var(--color-text);
              font: inherit;
              font-size: var(--font-size-sm);
              transition: border-color 0.15s ease;
              &:hover:not(:disabled) {
                border-color: var(--color-line-strong);
              }
              &:focus {
                border-color: var(--color-primary);
                outline: none;
              }
            }
            .smart-date-input {
              width: 142px;
              flex: none;
            }
            .smart-preview-textarea {
              min-height: 132px;
              line-height: 1.7;
              resize: vertical;
              &::-webkit-scrollbar {
                width: 6px;
                height: 6px;
              }
              &::-webkit-scrollbar-track {
                background: transparent;
              }
              &::-webkit-scrollbar-thumb {
                border-radius: 999px;
                background: transparent;
              }
              &:hover::-webkit-scrollbar-thumb {
                background: color-mix(
                  in srgb,
                  var(--color-line-strong) 85%,
                  transparent
                );
              }
              &::-webkit-scrollbar-thumb:hover {
                background: var(--color-text-soft);
              }
            }
            .smart-mini-textarea {
              line-height: 1.55;
              resize: vertical;
            }
            .smart-proposals {
              display: flex;
              flex-wrap: wrap;
              gap: 6px;
              .smart-proposal-pill {
                padding: 3px 8px;
                border: 1px solid var(--color-warning-line);
                border-radius: 6px;
                background: var(--color-warning-soft);
                color: var(--color-warning);
                font-size: var(--font-size-xs);
              }
            }
            .smart-tag-pills {
              display: flex;
              flex-wrap: wrap;
              gap: 6px;
              .smart-tag-pill {
                padding: 2px 8px;
                border: 1px solid var(--color-info-line);
                border-radius: 999px;
                background: var(--color-primary-soft);
                color: var(--color-primary);
                font-size: var(--font-size-xs);
              }
            }
            .smart-diff-origin {
              display: flex;
              flex-direction: column;
              gap: 4px;
              padding: 10px 12px;
              border: 1px dashed var(--color-line-strong);
              border-radius: 8px;
              background: var(--color-panel);
              .smart-diff-label {
                color: var(--color-text-soft);
                font-size: var(--font-size-xs);
              }
              .smart-diff-text {
                margin: 0;
                max-height: 110px;
                overflow: auto;
                color: var(--color-text-muted);
                font: inherit;
                font-size: var(--font-size-xs);
                line-height: 1.6;
                white-space: pre-wrap;
                word-break: break-word;
              }
            }
            .smart-list {
              display: flex;
              flex-direction: column;
              gap: 8px;
              .smart-list-row {
                display: flex;
                align-items: center;
                gap: 6px;
                .smart-input {
                  flex: 1;
                }
              }
            }
            .smart-divider {
              height: 1px;
              background: var(--color-line);
            }
            .smart-empty-inline {
              margin: 0;
              color: var(--color-text-soft);
              font-size: var(--font-size-xs);
            }
            .smart-warning-note {
              margin: 0;
              padding: 6px 10px;
              border-radius: 6px;
              background: var(--color-warning-soft);
              color: var(--color-warning);
              font-size: var(--font-size-xs);
            }
          }
        }
      }
      .smart-pane-head {
        display: flex;
        flex: none;
        align-items: center;
        justify-content: space-between;
        gap: 10px;
        .smart-pane-title {
          display: inline-flex;
          align-items: center;
          gap: 8px;
          font-size: var(--font-size-sm);
          line-height: 1;
          .smart-pane-icon {
            display: block;
            flex: none;
            color: var(--color-primary);
          }
        }
        .smart-pane-actions {
          display: flex;
          align-items: center;
          gap: 6px;
        }
      }
      .smart-char-count {
        color: var(--color-text-soft);
        font-size: var(--font-size-xs);
      }
    }
    .smart-banner {
      flex: none;
      margin: 0;
      padding: 8px 20px;
      border-top: 1px solid var(--color-line);
      font-size: var(--font-size-sm);
      &.is-error {
        background: var(--color-danger-soft);
        color: var(--color-danger);
      }
      &.is-success {
        background: var(--color-success-soft);
        color: var(--color-success);
      }
    }
    .smart-footer {
      display: flex;
      flex: none;
      align-items: center;
      justify-content: space-between;
      gap: 12px;
      padding: 12px 20px;
      border-top: 1px solid var(--color-line);
      background: var(--color-panel);
      .smart-footer-tip {
        color: var(--color-text-muted);
        font-size: var(--font-size-xs);
      }
      .smart-footer-actions {
        display: flex;
        align-items: center;
        gap: 8px;
        margin-left: auto;
      }
    }
    .smart-btn,
    .smart-ghost-btn,
    .smart-icon-btn,
    .smart-select {
      display: inline-flex;
      align-items: center;
      justify-content: center;
      gap: 6px;
      height: 34px;
      padding: 0 12px;
      border: 1px solid var(--color-line);
      border-radius: 8px;
      background: var(--color-panel);
      color: var(--color-text);
      font: inherit;
      font-size: var(--font-size-sm);
      line-height: 1;
      cursor: pointer;
      white-space: nowrap;
      transition:
        border-color 0.15s ease,
        background-color 0.15s ease,
        color 0.15s ease;
      :deep(.lucide) {
        display: block;
        flex: none;
      }
      &:hover:not(:disabled) {
        border-color: var(--color-primary);
        background: var(--color-primary-soft);
        color: var(--color-primary);
      }
      &:disabled {
        opacity: 0.5;
        cursor: not-allowed;
      }
    }
    .smart-ghost-btn {
      height: 28px;
      padding: 0 9px;
      font-size: var(--font-size-xs);
      color: var(--color-text-muted);
      &.is-active {
        border-color: var(--color-info-line);
        background: var(--color-primary-soft);
        color: var(--color-primary);
      }
      &.is-disabled {
        opacity: 0.5;
        pointer-events: none;
      }
      .smart-file-input {
        display: none;
      }
    }
    .smart-icon-btn {
      width: 30px;
      height: 30px;
      flex: none;
      padding: 0;
      color: var(--color-text-muted);
      &:hover:not(:disabled) {
        border-color: var(--color-danger-line);
        background: var(--color-danger-soft);
        color: var(--color-danger);
      }
    }
    .smart-btn {
      &.is-accent {
        border-color: var(--color-info-line);
        background: var(--color-primary-soft);
        color: var(--color-primary);
        &:hover:not(:disabled) {
          border-color: var(--color-primary);
        }
      }
      &.is-primary {
        border-color: var(--color-primary-solid);
        background: var(--color-primary-solid);
        color: #ffffff;
        &:hover:not(:disabled) {
          border-color: var(--color-primary);
          background: var(--color-primary);
          color: #ffffff;
        }
      }
    }
  }
  &.smart-record-drawer {
    display: flex;
    justify-content: flex-end;
    padding: 0;
    :deep(> .base-modal__panel) {
      width: min(500px, calc(100vw - 24px));
      height: 100%;
      max-height: 100%;
      border-radius: 0;
      border-top: 0;
      border-right: 0;
      border-bottom: 0;
    }
    .smart-record {
      .smart-body {
        flex-direction: column;
        overflow-y: auto;
        &::-webkit-scrollbar {
          width: 6px;
          height: 6px;
        }
        &::-webkit-scrollbar-track {
          background: transparent;
        }
        &::-webkit-scrollbar-thumb {
          border-radius: 999px;
          background: transparent;
        }
        &:hover::-webkit-scrollbar-thumb {
          background: color-mix(
            in srgb,
            var(--color-line-strong) 85%,
            transparent
          );
        }
        &::-webkit-scrollbar-thumb:hover {
          background: var(--color-text-soft);
        }
        .smart-source-pane {
          flex: none;
          border-right: 0;
          border-bottom: 1px solid var(--color-line);
          .smart-textarea {
            flex: none;
            height: 140px;
            min-height: 110px;
            resize: vertical;
          }
        }
        .smart-result-pane {
          flex: none;
          overflow: visible;
          .smart-result-scroll {
            overflow: visible;
            padding-right: 0;
            .smart-card {
              .smart-grid {
                grid-template-columns: 1fr;
              }
            }
          }
        }
      }
      .smart-footer {
        flex-wrap: wrap;
      }
    }
  }
}

@keyframes smart-spin {
  to {
    transform: rotate(360deg);
  }
}
</style>
