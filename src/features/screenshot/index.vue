<template>
  <section class="screenshot-tool">
    <template v-if="!settingsOnly">
      <div class="screenshot-actions">
        <button
          class="screenshot-primary"
          type="button"
          :disabled="busy || !ready || !settings.enabled"
          @click="run('capture')"
        >
          <ScanLine :size="18" />区域截图
          <kbd v-if="settings.hotkeys" class="action-shortcut">{{
            captureShortcut
          }}</kbd>
        </button>
        <button
          class="screenshot-button"
          type="button"
          :disabled="busy || !ready || !settings.enabled"
          title="先框选区域，再手动向下滚动拼接，按 Esc 完成"
          @click="startLongCapture"
        >
          <ScanLine :size="17" />长截图
        </button>
        <button
          class="screenshot-button"
          type="button"
          :disabled="busy || !ready || !settings.enabled"
          @click="run('clipboard')"
        >
          <ClipboardPaste :size="17" />剪贴板贴图
        </button>
        <button
          class="screenshot-button"
          type="button"
          :disabled="busy || !ready || !settings.enabled"
          @click="importImage"
        >
          <ImagePlus :size="17" />打开图片
        </button>
        <span class="actions-spacer" />
        <button
          class="screenshot-button"
          type="button"
          :disabled="busy || !ready || !settings.enabled"
          @click="run('toggle')"
        >
          <Eye :size="17" />显示 / 隐藏
        </button>
        <button
          class="screenshot-icon"
          type="button"
          title="刷新历史"
          aria-label="刷新历史"
          :disabled="busy"
          @click="load"
        >
          <RefreshCw :size="17" />
        </button>
      </div>
      <div v-if="error" class="screenshot-error" role="alert">{{ error }}</div>
      <div
        v-if="ready && !settings.enabled"
        class="screenshot-warning"
        role="status"
      >
        截图贴图已关闭，可在功能扩展中启动。历史记录仍可查看、复制和保存。
      </div>
      <div
        v-for="message in warnings"
        :key="message"
        class="screenshot-warning"
        role="status"
      >
        {{ message }}
      </div>
    </template>
    <FeatureConfigModal
      v-if="showSettings"
      title="截图贴图配置"
      description="配置文字识别、全局快捷键及截图历史"
      @close="closeSettings"
    >
      <div v-if="!ready && !error" class="screenshot-warning" role="status">
        正在读取截图设置…
      </div>
      <form class="screenshot-settings" @submit.prevent="saveSettings">
        <section class="settings-section">
          <div class="settings-section-header">
            <h3>文字识别</h3>
            <label class="setting-toggle">
              <input
                v-model="settingsDraft.ocr.useLargeModel"
                type="checkbox"
                :disabled="busy || !ready"
              />
              启用大模型 OCR
            </label>
          </div>
          <template v-if="settingsDraft.ocr.useLargeModel">
            <label class="setting-field">
              <span>模型来源</span>
              <el-select
                :model-value="settingsDraft.ocr.targetId"
                :placeholder="
                  serviceMode
                    ? '选择本地模型或共享服务商'
                    : '选择本地模型、服务商或账号'
                "
                filterable
                popper-class="feature-config-select-popper"
                :disabled="busy || !ready"
                @update:model-value="selectOcrTarget"
              >
                <el-option-group
                  v-for="group in ocrTargetGroups"
                  :key="group.label"
                  :label="group.label"
                >
                  <el-option
                    v-for="target in group.items"
                    :key="target.id"
                    :label="target.name"
                    :value="target.id"
                    :disabled="target.disabled"
                  />
                </el-option-group>
              </el-select>
            </label>
            <label class="setting-field">
              <span>OCR 模型</span>
              <el-select
                :model-value="settingsDraft.ocr.model"
                placeholder="选择支持图片识别的模型"
                filterable
                :allow-create="
                  settingsDraft.ocr.targetId !== 'local' && !serviceMode
                "
                default-first-option
                popper-class="feature-config-select-popper"
                :disabled="busy || !ready || !settingsDraft.ocr.targetId"
                @update:model-value="settingsDraft.ocr.model = $event.trim()"
              >
                <el-option
                  v-for="model in ocrModelOptions"
                  :key="model"
                  :label="
                    localModels.find((item) => item.id === model)?.name || model
                  "
                  :value="model"
                />
              </el-select>
            </label>
            <p v-if="invalidOcrTarget" class="settings-error" role="alert">
              已配置的 OCR 服务商不存在或已禁用，请重新选择。
            </p>
            <p
              v-else-if="invalidSharedModel"
              class="settings-error"
              role="alert"
            >
              所选模型已不在共享服务商目录中，请重新选择。
            </p>
            <p
              v-if="
                settingsDraft.ocr.targetId === 'local' &&
                (localModelsError || invalidLocalModel)
              "
              class="settings-error"
              role="alert"
            >
              {{ localModelsError || "请选择已下载的本地 OCR 模型。" }}
            </p>
            <p v-else-if="settingsDraft.ocr.targetId" class="setting-hint">
              {{
                settingsDraft.ocr.targetId === "local"
                  ? "本地 OCR 模型可在“本地大模型”中下载。"
                  : "截图将发送至所选服务商，请选择支持图片识别的模型。"
              }}
            </p>
          </template>
          <p v-else class="setting-hint">使用内置 OCR，在本地识别文字。</p>
        </section>

        <section class="settings-section">
          <div class="settings-section-header">
            <h3>全局快捷键</h3>
            <label class="setting-toggle">
              <input
                v-model="settingsDraft.hotkeys"
                type="checkbox"
                :disabled="busy || !ready"
              />
              启用全局快捷键
            </label>
          </div>
          <div class="settings-grid">
            <label
              v-for="shortcut in shortcutFields"
              :key="shortcut.id"
              class="setting-field"
            >
              <span>{{ shortcut.label }}</span>
              <input
                class="setting-input"
                :value="settingsDraft.shortcuts[shortcut.id]"
                placeholder="点击后按下快捷键"
                readonly
                :disabled="busy || !ready || !settingsDraft.hotkeys"
                @keydown="recordShortcut($event, shortcut.id)"
                @keyup="
                  $event.key === 'PrintScreen' &&
                  recordShortcut($event, shortcut.id)
                "
              />
            </label>
          </div>
        </section>

        <section class="settings-section">
          <div class="settings-section-header"><h3>历史与贴图</h3></div>
          <label class="setting-field history-limit">
            <span>历史记录上限（1–500 张）</span>
            <input
              v-model.number="settingsDraft.historyLimit"
              class="setting-input"
              type="number"
              min="1"
              max="500"
              step="1"
              required
              :disabled="busy || !ready"
            />
          </label>
          <p class="setting-hint">
            降低上限会删除最旧的截图文件并关闭对应贴图，无法撤销。
          </p>
          <label class="setting-toggle">
            <input
              v-model="settingsDraft.restorePins"
              type="checkbox"
              :disabled="busy || !ready"
            />
            启动时恢复打开的贴图
          </label>
          <div class="settings-section-header">
            <span class="setting-path" :title="dataPath"
              >数据目录：{{ dataPath }}</span
            >
            <button
              class="screenshot-button"
              type="button"
              :disabled="busy || !ready || !settings.enabled"
              @click="run('reset-input')"
            >
              取消全部鼠标穿透
            </button>
          </div>
        </section>

        <p v-if="error" class="settings-error" role="alert">{{ error }}</p>
        <footer class="settings-actions">
          <button
            class="screenshot-button"
            type="button"
            :disabled="busy || !ready"
            @click="settingsDraft = defaultSettings()"
          >
            恢复默认
          </button>
          <span class="actions-spacer" />
          <button
            class="screenshot-button"
            type="button"
            :disabled="busy"
            @click="closeSettings"
          >
            取消
          </button>
          <button
            class="screenshot-primary"
            type="submit"
            :disabled="busy || !ready"
          >
            保存设置
          </button>
        </footer>
      </form>
    </FeatureConfigModal>
    <template v-if="!settingsOnly">
      <div class="screenshot-history-head">
        <span class="history-title">截图与贴图</span>
        <span class="history-count"
          >{{ entries.length }} 张图片 · {{ openCount }} 张打开</span
        >
        <span class="actions-spacer" />
        <span class="history-hint"
          >最多 {{ settings.historyLimit }} 张，超出自动删除最旧图片及贴图</span
        >
      </div>
      <div v-if="!entries.length" class="screenshot-empty">
        <div class="empty-icon">
          <ScanLine :size="36" :stroke-width="1.3" />
        </div>
        <span class="empty-title">截取灵感，贴在眼前</span>
        <span class="empty-description"
          >选择桌面区域，添加标注，再复制、保存或贴到桌面。</span
        >
        <span class="empty-shortcut"
          >{{
            settings.hotkeys
              ? `${captureShortcut} 开始截图`
              : "点击“区域截图”开始"
          }}
          · Esc 取消</span
        >
      </div>
      <div v-else class="screenshot-history">
        <article
          v-for="entry in entries"
          :key="entry.id"
          class="screenshot-card"
        >
          <button
            class="card-preview"
            type="button"
            title="贴到桌面"
            :disabled="busy"
            @click="run('pin', { id: entry.id })"
          >
            <img
              v-if="entry.thumbnail"
              :src="entry.thumbnail"
              class="card-image"
              alt="截图缩略图"
            /><span v-else class="missing-image">图片缺失</span
            ><span v-if="entry.pin" class="card-state">{{
              pinLabel(entry.pin)
            }}</span>
          </button>
          <div class="card-info">
            <span class="card-size">{{ entry.width }} × {{ entry.height }}</span
            ><span class="card-time">{{ formatTime(entry.createdAt) }}</span>
          </div>
          <div class="card-actions">
            <button
              class="card-action"
              type="button"
              title="贴到桌面 / 恢复关闭的贴图"
              aria-label="贴到桌面"
              :disabled="busy || !settings.enabled"
              @click="run('pin', { id: entry.id })"
            >
              <Pin :size="15" />贴图
            </button>
            <button
              class="card-action"
              type="button"
              title="复制图片"
              aria-label="复制图片"
              :disabled="busy"
              @click="run('copy', { id: entry.id })"
            >
              <Copy :size="15" />
            </button>
            <button
              class="card-action"
              type="button"
              title="保存 PNG"
              aria-label="保存 PNG"
              :disabled="busy"
              @click="run('export', { id: entry.id })"
            >
              <Download :size="15" />
            </button>
            <button
              class="card-action card-delete"
              type="button"
              title="删除截图及其贴图"
              aria-label="删除截图及其贴图"
              :disabled="busy"
              @click="deleteEntry(entry)"
            >
              <Trash2 :size="15" />
            </button>
          </div>
        </article>
      </div>
      <div class="screenshot-footer">
        <MousePointer2 :size="14" /><span
          >贴图：拖动移动 · 滚轮缩放 · 右键编辑、透明度和关闭</span
        >
      </div>
    </template>
  </section>
</template>

<script setup>
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue"
import {
  ClipboardPaste,
  Copy,
  Download,
  Eye,
  ImagePlus,
  MousePointer2,
  Pin,
  RefreshCw,
  ScanLine,
  Trash2
} from "lucide-vue-next"
import { screenshotApi } from "@/api/modules/screenshot"
import { localModelsApi } from "@/api/modules/local-models"
import { systemApi } from "@/api/modules/system"
import { subscribeReady } from "@/api/request"
import { createMessage } from "@/utils/message"
import { ElOption, ElOptionGroup, ElSelect } from "element-plus"
import "element-plus/es/components/select/style/css"
import FeatureConfigModal from "@/features/settings/components/FeatureConfigModal.vue"
import { sharedModelSources } from "@/features/assistant/model-options"

const props = defineProps({
  settingsOnly: { type: Boolean, default: false },
  serviceMode: { type: Boolean, default: false },
  providers: { type: Array, default: () => [] },
  codexAccounts: { type: Array, default: () => [] },
  runtimeModels: { type: Array, default: () => [] }
})
const emit = defineEmits(["close"])
const entries = ref([])
function defaultSettings() {
  // 默认组合与后端一致，已保存的用户组合在读取设置时覆盖默认值。
  return {
    enabled: true,
    hotkeys: true,
    shortcutStyle: "alt",
    restorePins: true,
    historyLimit: 50,
    ocr: { useLargeModel: false, targetId: "", model: "" },
    shortcuts: {
      captureAutoCopy: "Ctrl+F1",
      capture: "Shift+F1",
      clipboard: "F3",
      toggle: "Shift+F3",
      switchGroup: "Ctrl+F3",
      resetInput: "Ctrl+Alt+R",
      captureLong: "Ctrl+Alt+F1"
    }
  }
}
const settings = ref(defaultSettings())
const settingsDraft = ref(defaultSettings())
const localModels = ref([])
const localModelsError = ref("")
const sharedSources = computed(() =>
  props.serviceMode ? sharedModelSources(props) : []
)
const legacyOcrGroups = computed(() => [
  {
    label: "Codex Provider",
    items: props.providers
      .filter(
        (provider) => provider.cli === "codex" && provider.enabled !== false
      )
      .map((provider) => ({ id: provider.id, name: provider.name }))
  },
  {
    label: "Codex 官方账号",
    items: props.codexAccounts
      .filter((account) => !account.disabled)
      .map((account) => ({
        id: `account:${account.id}`,
        name: account.email || account.accountId || account.id
      }))
  }
])
const ocrTargetGroups = computed(() =>
  [
    { label: "本地模型", items: [{ id: "local", name: "本地模型" }] },
    ...(props.serviceMode
      ? [{ label: "共享服务商", items: sharedSources.value }]
      : legacyOcrGroups.value)
  ].filter((group) => group.items.length)
)
const invalidOcrTarget = computed(
  () =>
    settingsDraft.value.ocr.targetId &&
    !ocrTargetGroups.value.some((group) =>
      group.items.some(
        (target) => target.id === settingsDraft.value.ocr.targetId && !target.disabled
      )
    )
)
const invalidLocalModel = computed(
  () =>
    settingsDraft.value.ocr.targetId === "local" &&
    !localModels.value.some(
      (model) => model.id === settingsDraft.value.ocr.model
    )
)
const ocrModelOptions = computed(() => {
  const targetId = settingsDraft.value.ocr.targetId
  if (targetId === "local") return localModels.value.map((model) => model.id)
  if (props.serviceMode)
    return sharedSources.value.find((item) => item.id === targetId)?.models || []
  const providers = props.providers.filter((provider) =>
    targetId.startsWith("account:")
      ? provider.cli === "codex" && provider.enabled !== false
      : provider.id === targetId
  )
  // 直接读取模型配置中的完整列表，兼容旧版文本格式和独立模型记录。
  const configuredModels = providers.flatMap((provider) => {
    const modelList = provider.runtimeConfig?.modelList || []
    return [
      provider.runtimeConfig?.mainModel,
      ...(Array.isArray(modelList) ? modelList : modelList.split(/[\r\n,;]+/))
    ]
  })
  return [
    ...new Set(
      [
        ...configuredModels,
        ...props.runtimeModels
          .filter((model) =>
            providers.some((provider) => provider.id === model.providerId)
          )
          .map((model) => model.name || model.id),
        settingsDraft.value.ocr.model
      ]
        .map((model) => String(model || "").trim())
        .filter(Boolean)
    )
  ]
})
const invalidSharedModel = computed(
  () =>
    props.serviceMode &&
    settingsDraft.value.ocr.targetId !== "local" &&
    settingsDraft.value.ocr.model &&
    !ocrModelOptions.value.includes(settingsDraft.value.ocr.model)
)

function selectOcrTarget(targetId) {
  // 切换服务商后重置模型，避免沿用另一个服务商的模型名称。
  settingsDraft.value.ocr.targetId = targetId
  settingsDraft.value.ocr.model = ""
  settingsDraft.value.ocr.model = ocrModelOptions.value[0] || ""
}

const shortcutFields = [
  { id: "captureAutoCopy", label: "截屏并自动复制" },
  { id: "capture", label: "自定义截屏" },
  { id: "clipboard", label: "贴图" },
  { id: "toggle", label: "隐藏 / 显示所有贴图" },
  { id: "switchGroup", label: "切换到另一贴图组" },
  { id: "resetInput", label: "取消鼠标穿透" },
  { id: "captureLong", label: "长截图" }
]
const warnings = ref([])
const dataPath = ref("")
const ready = ref(false)
const busy = ref(false)
const error = ref("")
const showSettings = ref(props.settingsOnly)
watch(
  showSettings,
  (paused) => {
    screenshotApi.call("pause-hotkeys", { paused }).catch((cause) => {
      error.value = String(cause)
    })
    if (paused && ready.value) loadLocalModels()
  },
  { immediate: props.settingsOnly }
)
const captureShortcut = computed(() => settings.value.shortcuts.capture)
const openCount = computed(
  () => entries.value.filter((entry) => entry.pin?.lifecycle === "open").length
)
let unlisten
let unlistenError
let unlistenLocalModels
let disposed = false
let loading = false
let localModelsSequence = 0

async function loadLocalModels() {
  const sequence = ++localModelsSequence
  try {
    const result = await localModelsApi.installed("ocr")
    if (disposed || sequence !== localModelsSequence) return
    localModels.value = result.models
    localModelsError.value = ""
  } catch (cause) {
    if (disposed || sequence !== localModelsSequence) return
    localModels.value = []
    localModelsError.value = `读取本地模型失败：${String(cause)}`
  }
}

function pinLabel(pin) {
  if (pin.lifecycle === "closed") return "已关闭 · 可恢复"
  if (pin.lifecycle === "destroyed") return "贴图已销毁"
  return pin.visible ? "桌面显示中" : "已隐藏"
}

function formatTime(value) {
  return new Date(value).toLocaleString("zh-CN", {
    month: "2-digit",
    day: "2-digit",
    hour: "2-digit",
    minute: "2-digit"
  })
}

async function load() {
  if (loading || disposed) return
  loading = true
  try {
    const result = await screenshotApi.call("list")
    if (disposed) return
    entries.value = result.entries
    settings.value = {
      ...defaultSettings(),
      ...result.settings,
      ocr: { ...defaultSettings().ocr, ...result.settings.ocr },
      shortcuts: {
        ...defaultSettings().shortcuts,
        ...result.settings.shortcuts
      }
    }
    warnings.value = [...result.errors, ...result.hotkeyErrors]
    dataPath.value = result.dataPath
    // 事件可能先于挂载流程开始读取，首次草稿必须在配置实际返回后初始化。
    if (props.settingsOnly && !ready.value) openSettings()
    ready.value = true
  } catch (cause) {
    error.value = `读取截图数据失败：${String(cause)}`
  } finally {
    loading = false
  }
}

async function run(action, payload) {
  if (busy.value) return
  busy.value = true
  error.value = ""
  try {
    const result = await screenshotApi.call(action, payload)
    if (action === "copy") createMessage.success("图片已复制")
    if (action === "export" && result.saved) createMessage.success("图片已保存")
    if (action === "reset-input")
      createMessage.success("已取消全部贴图鼠标穿透")
    await load()
  } catch (cause) {
    error.value = String(cause)
  } finally {
    busy.value = false
  }
}

async function startLongCapture() {
  // 通过后端传递模式，截图窗口和主窗口各自独立，不能依赖 sessionStorage。
  await run("capture-long")
}

async function importImage() {
  const path = await systemApi
    .selectFile({
      title: "打开图片并贴到桌面",
      filters: [{ name: "图片", extensions: ["png", "jpg", "jpeg", "webp"] }]
    })
    .catch((cause) => {
      error.value = String(cause)
      return ""
    })
  if (path) await run("import", { path })
}

function openSettings() {
  settingsDraft.value = JSON.parse(JSON.stringify(settings.value))
  error.value = ""
  showSettings.value = true
}

function closeSettings() {
  if (busy.value) return
  showSettings.value = false
  emit("close")
}

function recordShortcut(event, id) {
  if (event.key === "Tab") return
  event.preventDefault()
  if (["Control", "Alt", "Shift", "Meta"].includes(event.key)) return
  const key =
    event.code === "Space"
      ? "Space"
      : event.key.length === 1
        ? event.key.toUpperCase()
        : event.key
  if (!/^[A-Z0-9]$|^F([1-9]|1[0-9]|2[0-4])$|^(PrintScreen|Space)$/.test(key)) {
    error.value = "请使用字母、数字、F1–F24、PrintScreen 或空格"
    return
  }
  if (
    !event.ctrlKey &&
    !event.altKey &&
    !event.shiftKey &&
    !event.metaKey &&
    !/^F\d+$|^PrintScreen$/.test(key)
  ) {
    error.value = "请同时按下 Ctrl、Alt、Shift 或 Win 修饰键"
    return
  }
  settingsDraft.value.shortcuts[id] = [
    event.ctrlKey && "Ctrl",
    event.altKey && "Alt",
    event.shiftKey && "Shift",
    event.metaKey && "Win",
    key
  ]
    .filter(Boolean)
    .join("+")
  error.value = ""
}

async function saveSettings() {
  if (busy.value || !ready.value) return
  const draft = settingsDraft.value
  if (
    draft.ocr.useLargeModel &&
    draft.ocr.targetId === "local" &&
    (localModelsError.value || invalidLocalModel.value)
  ) {
    error.value = localModelsError.value || "请选择已下载的本地 OCR 模型"
    return
  }
  if (
    draft.ocr.useLargeModel &&
    (!draft.ocr.targetId ||
      !draft.ocr.model.trim() ||
      invalidOcrTarget.value ||
      invalidSharedModel.value)
  ) {
    error.value = "启用大模型 OCR 时请选择可用的模型来源和模型"
    return
  }
  if (
    !Number.isInteger(draft.historyLimit) ||
    draft.historyLimit < 1 ||
    draft.historyLimit > 500
  ) {
    error.value = "历史记录上限必须为 1 到 500 的整数"
    return
  }
  if (new Set(Object.values(draft.shortcuts)).size !== shortcutFields.length) {
    error.value = "截图快捷键不能重复"
    return
  }
  if (
    entries.value.length > draft.historyLimit &&
    !window.confirm(
      `保存后将删除最旧的 ${entries.value.length - draft.historyLimit} 张图片及其贴图，无法撤销。继续？`
    )
  )
    return
  busy.value = true
  error.value = ""
  try {
    await screenshotApi.call("settings", JSON.parse(JSON.stringify(draft)))
    await load()
    showSettings.value = false
    createMessage.success("截图设置已保存")
    emit("close")
  } catch (cause) {
    error.value = String(cause)
  } finally {
    busy.value = false
  }
}

async function deleteEntry(entry) {
  if (
    !window.confirm(
      "删除这张截图及其贴图？此操作会删除本地图片和标注，无法撤销。"
    )
  )
    return
  await run("delete", { id: entry.id })
}

onMounted(async () => {
  try {
    // 先订阅再读取，避免初始化期间新截图被遗漏。
    unlisten = await subscribeReady("screenshot:changed", load)
    unlistenError = await subscribeReady("screenshot:error", (value) => {
      error.value = value
    })
    // 模型下载和删除后刷新候选项，不改变正在编辑的模型选择。
    unlistenLocalModels = await subscribeReady(
      "local-models:changed",
      loadLocalModels
    )
    if (disposed) {
      unlisten()
      unlistenError()
      unlistenLocalModels()
      return
    }
    await Promise.all([load(), loadLocalModels()])
  } catch (cause) {
    error.value = String(cause)
  }
})
onBeforeUnmount(() => {
  if (props.settingsOnly || showSettings.value)
    screenshotApi.call("pause-hotkeys", { paused: false }).catch(() => {})
  disposed = true
  unlisten?.()
  unlistenError?.()
  unlistenLocalModels?.()
})
</script>

<style scoped lang="less">
.screenshot-tool {
  display: flex;
  flex: 1;
  min-height: 0;
  flex-direction: column;
  gap: 14px;
  overflow: hidden;
  color: var(--color-text);
  .screenshot-button,
  .screenshot-primary,
  .screenshot-icon {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 7px;
    padding: 8px 11px;
    border: 1px solid var(--color-line);
    border-radius: 7px;
    background: var(--color-panel);
    color: inherit;
    cursor: pointer;
    font-size: var(--font-size-sm);
    white-space: nowrap;
    &:hover {
      border-color: var(--color-primary);
    }
    &:disabled {
      opacity: 0.5;
      cursor: default;
    }
  }
  .screenshot-button,
  .screenshot-primary {
    // 上下内边距总量保持 16px，按钮高度不变；文字下移居中，图标反向补偿。
    padding: 10.5px 11px 5.5px;

    :deep(.lucide) {
      position: relative;
      top: -2.5px;
    }
  }
  .actions-spacer {
    flex: 1;
  }
  .screenshot-actions {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
    .screenshot-primary {
      background: var(--color-primary-solid);
      color: #fff;
      border-color: transparent;
      .action-shortcut {
        margin-left: 4px;
        opacity: 0.75;
        font: inherit;
        font-size: var(--font-size-xs);
      }
    }
    .screenshot-icon {
      padding: 8px;
    }
  }
  .screenshot-error,
  .screenshot-warning {
    padding: 9px 12px;
    border-radius: 6px;
    font-size: var(--font-size-sm);
  }
  .screenshot-error {
    color: var(--color-danger);
    background: var(--color-danger-soft);
  }
  .screenshot-warning {
    color: var(--color-warning);
    background: var(--color-warning-soft);
  }
  .screenshot-settings {
    display: flex;
    flex-direction: column;
    gap: 14px;

    .settings-section {
      display: flex;
      flex-direction: column;
      gap: 10px;

      & + .settings-section {
        padding-top: 14px;
        border-top: 1px solid var(--color-line);
      }

      .settings-section-header {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 12px;
        flex-wrap: wrap;

        h3 {
          margin: 0;
          font-size: var(--font-size-base);
          color: var(--color-text);
        }
      }

      .setting-toggle {
        display: flex;
        align-items: center;
        gap: 7px;
        font-size: var(--font-size-sm);

        input {
          margin: 0;
          accent-color: #2563eb;
        }
      }

      .settings-grid {
        display: grid;
        grid-template-columns: repeat(2, minmax(0, 1fr));
        gap: 10px 12px;

        @media (max-width: 520px) {
          grid-template-columns: 1fr;
        }
      }

      .setting-field {
        display: flex;
        flex-direction: column;
        gap: 5px;
        font-size: 13px;

        .setting-input {
          box-sizing: border-box;
          width: 100%;
          height: 36px;
          padding: 0 10px;
          border: 1px solid var(--color-line);
          border-radius: 7px;
          background: var(--color-panel);
          color: inherit;
          font: inherit;

          &:focus-visible {
            border-color: #2563eb;
            outline: 1px solid #2563eb;
          }

          &:disabled {
            opacity: 0.55;
          }
        }

        &.history-limit {
          max-width: 230px;
        }
      }

      .setting-hint,
      .setting-path {
        margin: 0;
        color: var(--color-text-muted);
        font-size: var(--font-size-xs);
        line-height: 1.5;
      }

      .setting-path {
        overflow-wrap: anywhere;
      }
    }

    .settings-error {
      margin: 0;
      color: var(--color-danger);
      font-size: var(--font-size-sm);
    }

    .settings-actions {
      display: flex;
      flex-wrap: wrap;
      align-items: center;
      gap: 8px;
      padding-top: 12px;
      border-top: 1px solid var(--color-line);

      .screenshot-primary {
        background: var(--color-primary-solid);
        color: #fff;
        border-color: transparent;
      }
    }
  }
  .screenshot-history-head {
    display: flex;
    align-items: center;
    gap: 12px;
    padding-top: 4px;
    .history-title {
      font-size: var(--font-size-base);
    }
    .history-count,
    .history-hint {
      color: var(--color-text-muted);
      font-size: var(--font-size-xs);
    }
  }
  .screenshot-empty {
    display: flex;
    flex: 1;
    min-height: 180px;
    align-items: center;
    justify-content: center;
    flex-direction: column;
    gap: 13px;
    border: 1px dashed var(--color-line-strong);
    border-radius: 12px;
    background: var(--color-panel-soft);
    .empty-icon {
      display: flex;
      padding: 17px;
      border: 1px solid var(--color-line);
      border-radius: 18px;
      background: var(--color-panel);
      color: var(--color-primary);
    }
    .empty-title {
      margin-top: 4px;
      font-size: var(--font-size-lg);
    }
    .empty-description {
      color: var(--color-text-muted);
      font-size: var(--font-size-sm);
    }
    .empty-shortcut {
      color: var(--color-text-soft);
      font-size: var(--font-size-xs);
    }
  }
  .screenshot-history {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 220px), 1fr));
    align-content: start;
    gap: 14px;
    overflow-y: auto;
    flex: 1;
    min-height: 0;
    padding: 2px 3px;
    .screenshot-card {
      display: flex;
      flex-direction: column;
      height: 225px;
      border: 1px solid var(--color-line);
      border-radius: 10px;
      overflow: hidden;
      background: var(--color-panel);
      .card-preview {
        position: relative;
        display: flex;
        align-items: center;
        justify-content: center;
        height: 148px;
        padding: 10px;
        border: 0;
        background: var(--color-panel-soft);
        cursor: pointer;
        .card-image {
          width: 100%;
          height: 100%;
          object-fit: contain;
        }
        .missing-image {
          color: var(--color-text-muted);
          font-size: var(--font-size-sm);
        }
        .card-state {
          position: absolute;
          right: 6px;
          bottom: 6px;
          padding: 2px 7px;
          border-radius: 4px;
          background: #17212bda;
          color: #d7efff;
          font-size: var(--font-size-xs);
        }
      }
      .card-info {
        display: flex;
        justify-content: space-between;
        gap: 8px;
        padding: 8px 10px;
        .card-size,
        .card-time {
          font-size: var(--font-size-xs);
          color: var(--color-text-muted);
        }
      }
      .card-actions {
        display: flex;
        align-items: center;
        gap: 4px;
        padding: 0 6px 6px;
        .card-action {
          display: inline-flex;
          align-items: center;
          gap: 5px;
          height: 29px;
          // 固定高度下只增加顶部内边距，将文字下移到视觉居中位置。
          padding: 6.5px 8px 4px;
          border: 0;
          border-radius: 5px;
          background: transparent;
          color: var(--color-text-muted);
          cursor: pointer;
          font-size: var(--font-size-xs);

          :deep(.lucide) {
            position: relative;
            top: -1.25px;
          }
          &:hover {
            background: var(--color-primary-soft);
            color: var(--color-primary);
          }
          &:disabled {
            opacity: 0.5;
          }
          &.card-delete {
            margin-left: auto;
            &:hover {
              background: var(--color-danger-soft);
              color: var(--color-danger);
            }
          }
        }
      }
    }
  }
  .screenshot-footer {
    display: flex;
    align-items: center;
    gap: 7px;
    flex: none;
    padding-top: 4px;
    color: var(--color-text-soft);
    font-size: var(--font-size-xs);
  }
}
</style>
