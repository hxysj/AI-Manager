<template>
  <section class="screenshot-tool">
    <template v-if="!settingsOnly">
      <header class="screenshot-toolbar">
        <div class="toolbar-primary-group">
          <button
            class="tool-button primary-button"
            type="button"
            :disabled="busy || !ready || !settings.enabled"
            @click="run('capture')"
          >
            <ScanLine :size="15" />
            <span class="btn-label">区域截图</span>
            <kbd v-if="settings.hotkeys" class="action-shortcut">{{
              captureShortcut
            }}</kbd>
          </button>
          <button
            class="tool-button"
            type="button"
            :disabled="busy || !ready || !settings.enabled"
            title="先框选区域，再手动向下滚动拼接，按 Esc 完成"
            @click="startLongCapture"
          >
            <ScrollText :size="15" />
            <span class="btn-label">长截图</span>
          </button>
          <button
            class="tool-button"
            type="button"
            :disabled="busy || !ready || !settings.enabled"
            @click="run('clipboard')"
          >
            <ClipboardPaste :size="15" />
            <span class="btn-label">剪贴板贴图</span>
          </button>
          <button
            class="tool-button"
            type="button"
            :disabled="busy || !ready || !settings.enabled"
            @click="importImage"
          >
            <ImagePlus :size="15" />
            <span class="btn-label">打开图片</span>
          </button>
        </div>

        <div class="toolbar-utility-group">
          <button
            class="tool-button"
            type="button"
            :disabled="busy || !ready || !settings.enabled"
            @click="run('toggle')"
          >
            <Eye :size="15" />
            <span class="btn-label">显示 / 隐藏</span>
          </button>
          <button
            class="tool-button icon-only-button"
            type="button"
            title="刷新历史"
            aria-label="刷新历史"
            :disabled="busy || refreshing"
            @click="load(true)"
          >
            <RefreshCw :size="15" :class="{ 'is-spinning': refreshing }" />
          </button>
        </div>
      </header>

      <div
        v-if="error || (ready && !settings.enabled) || warnings.length"
        class="notice-stack"
      >
        <div v-if="error" class="notice-banner is-error" role="alert">
          {{ error }}
        </div>
        <div
          v-if="ready && !settings.enabled"
          class="notice-banner is-warning"
          role="status"
        >
          截图贴图已关闭，可在功能扩展中启动。历史记录仍可查看、复制和保存。
        </div>
        <div
          v-for="message in warnings"
          :key="message"
          class="notice-banner is-warning"
          role="status"
        >
          {{ message }}
        </div>
      </div>

      <div class="filter-bar">
        <div class="filter-tabs" role="tablist" aria-label="截图状态筛选">
          <button
            v-for="tab in filterTabs"
            :key="tab.id"
            class="filter-tab"
            :class="{ 'is-active': activeFilter === tab.id }"
            type="button"
            role="tab"
            :aria-selected="activeFilter === tab.id"
            @click="selectFilter(tab.id)"
          >
            <span class="tab-label">{{ tab.label }}</span>
            <span class="tab-count">{{ tab.count }}</span>
          </button>
        </div>

        <div class="filter-stats">
          <span class="stat-pill">
            <HardDrive :size="13" />
            <span class="stat-text"
              >已存 {{ entries.length }} / {{ settings.historyLimit }} 张</span
            >
          </span>
          <span class="stat-pill accent-pill">
            <Pin :size="13" />
            <span class="stat-text">桌面 {{ openCount }} 张</span>
          </span>
        </div>
      </div>

      <div v-if="!entries.length" class="screenshot-empty">
        <div class="empty-icon">
          <ScanLine :size="32" :stroke-width="1.5" />
        </div>
        <span class="empty-title">截取灵感，贴在眼前</span>
        <span class="empty-description">
          选择桌面区域，添加标注，再复制、保存或贴到桌面。
        </span>
        <span class="empty-shortcut">
          {{
            settings.hotkeys
              ? `${captureShortcut} 开始截图`
              : "点击“区域截图”开始"
          }}
          · Esc 取消
        </span>
      </div>

      <div v-else class="screenshot-workspace">
        <div class="gallery-pane">
          <div v-if="filteredEntries.length" class="gallery-grid">
            <article
              v-for="entry in filteredEntries"
              :key="entry.id"
              class="gallery-card"
              :class="{ 'is-selected': activeEntry?.id === entry.id }"
              tabindex="0"
              @click="selectEntry(entry.id)"
              @dblclick="run('pin', { id: entry.id })"
              @keydown.enter="selectEntry(entry.id)"
            >
              <div class="card-thumb-wrap">
                <img
                  v-if="entry.thumbnail"
                  :src="entry.thumbnail"
                  class="card-image"
                  alt="截图缩略图"
                />
                <span v-else class="missing-image">图片缺失</span>
                <span
                  v-if="entry.pin"
                  class="card-state-pill"
                  :class="pinClass(entry.pin)"
                >
                  {{ pinLabel(entry.pin) }}
                </span>
                <div class="card-quick-bar" @click.stop>
                  <button
                    class="quick-btn"
                    type="button"
                    title="贴到桌面 / 恢复贴图"
                    :disabled="busy || !settings.enabled"
                    @click="run('pin', { id: entry.id })"
                  >
                    <Pin :size="13" />
                    <span class="quick-label">贴图</span>
                  </button>
                  <button
                    class="quick-btn icon-btn"
                    type="button"
                    title="复制图片"
                    aria-label="复制图片"
                    :disabled="busy"
                    @click="run('copy', { id: entry.id })"
                  >
                    <Copy :size="13" />
                  </button>
                  <button
                    class="quick-btn icon-btn"
                    type="button"
                    title="保存 PNG"
                    aria-label="保存 PNG"
                    :disabled="busy"
                    @click="run('export', { id: entry.id })"
                  >
                    <Download :size="13" />
                  </button>
                </div>
              </div>
              <div class="card-meta">
                <span class="card-size"
                  >{{ entry.width }} × {{ entry.height }}</span
                >
                <span class="card-time">{{ formatTime(entry.createdAt) }}</span>
              </div>
            </article>
          </div>
          <div v-else class="gallery-empty">当前筛选条件下暂无截图</div>
        </div>

        <aside v-if="activeEntry" class="inspector-pane">
          <div class="inspector-preview">
            <img
              v-if="activeEntry.thumbnail"
              :src="activeEntry.thumbnail"
              class="preview-image"
              alt="选中截图预览"
            />
            <span v-else class="missing-image">图片缺失</span>
            <span
              v-if="activeEntry.pin"
              class="preview-state-pill"
              :class="pinClass(activeEntry.pin)"
            >
              {{ pinLabel(activeEntry.pin) }}
            </span>
          </div>

          <div class="inspector-meta">
            <div class="meta-item">
              <span class="meta-label">分辨率</span>
              <span class="meta-value"
                >{{ activeEntry.width }} × {{ activeEntry.height }}</span
              >
            </div>
            <div class="meta-item">
              <span class="meta-label">创建时间</span>
              <span class="meta-value">{{
                formatTime(activeEntry.createdAt)
              }}</span>
            </div>
            <div class="meta-item">
              <span class="meta-label">贴图状态</span>
              <span class="meta-value">{{
                activeEntry.pin ? pinLabel(activeEntry.pin) : "未贴图"
              }}</span>
            </div>
          </div>

          <div class="inspector-actions">
            <button
              class="tool-button primary-button full-width"
              type="button"
              :disabled="busy || !settings.enabled"
              @click="run('pin', { id: activeEntry.id })"
            >
              <Pin :size="15" />
              <span class="btn-label">
                {{
                  activeEntry.pin?.lifecycle === "closed"
                    ? "恢复桌面贴图"
                    : "贴到桌面"
                }}
              </span>
            </button>

            <div class="action-row">
              <button
                class="tool-button flex-button"
                type="button"
                :disabled="busy"
                @click="run('copy', { id: activeEntry.id })"
              >
                <Copy :size="14" />
                <span class="btn-label">复制图片</span>
              </button>
              <button
                class="tool-button flex-button"
                type="button"
                :disabled="busy"
                @click="run('export', { id: activeEntry.id })"
              >
                <Download :size="14" />
                <span class="btn-label">保存 PNG</span>
              </button>
            </div>

            <button
              v-if="confirmDeleteId !== activeEntry.id"
              class="tool-button danger-button full-width"
              type="button"
              :disabled="busy"
              @click="confirmDeleteId = activeEntry.id"
            >
              <Trash2 :size="14" />
              <span class="btn-label">删除截图及贴图</span>
            </button>

            <div v-else class="delete-confirm-box" role="alert">
              <span class="confirm-text"
                >删除后将同时移除本地图片与标注，无法撤销。</span
              >
              <div class="confirm-buttons">
                <button
                  class="tool-button flex-button"
                  type="button"
                  :disabled="busy"
                  @click="confirmDeleteId = ''"
                >
                  <span class="btn-label">取消</span>
                </button>
                <button
                  class="tool-button danger-solid-button flex-button"
                  type="button"
                  :disabled="busy"
                  @click="confirmDeleteEntry(activeEntry)"
                >
                  <span class="btn-label">确认删除</span>
                </button>
              </div>
            </div>
          </div>
        </aside>
      </div>
    </template>

    <FeatureConfigModal
      v-if="showSettings"
      title="截图贴图配置"
      @close="closeSettings"
    >
      <div v-if="!ready && !error" class="config-loading" role="status">
        正在读取截图设置…
      </div>
      <form class="screenshot-settings" @submit.prevent="saveSettings">
        <section class="config-card">
          <div class="config-card-header">
            <div class="config-title-group">
              <Sparkles :size="15" />
              <h3 class="config-title">文字识别</h3>
            </div>
            <label class="config-switch-label">
              <span class="switch-text">启用大模型 OCR</span>
              <button
                class="config-switch"
                :class="{ 'is-checked': settingsDraft.ocr.useLargeModel }"
                type="button"
                role="switch"
                :aria-checked="settingsDraft.ocr.useLargeModel"
                :disabled="busy || !ready"
                @click="
                  settingsDraft.ocr.useLargeModel =
                    !settingsDraft.ocr.useLargeModel
                "
              >
                <span class="config-switch-thumb"></span>
              </button>
            </label>
          </div>

          <template v-if="settingsDraft.ocr.useLargeModel">
            <div class="ocr-fields-grid">
              <label class="config-field">
                <span class="field-label">模型来源</span>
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

              <label class="config-field">
                <span class="field-label">OCR 模型</span>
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
                      localModels.find((item) => item.id === model)?.name ||
                      model
                    "
                    :value="model"
                  />
                </el-select>
              </label>
            </div>

            <p v-if="invalidOcrTarget" class="config-error" role="alert">
              已配置的 OCR 服务商不存在或已禁用，请重新选择。
            </p>
            <p v-else-if="invalidSharedModel" class="config-error" role="alert">
              所选模型已不在共享服务商目录中，请重新选择。
            </p>
            <p
              v-if="
                settingsDraft.ocr.targetId === 'local' &&
                (localModelsError || invalidLocalModel)
              "
              class="config-error"
              role="alert"
            >
              {{ localModelsError || "请选择已下载的本地 OCR 模型。" }}
            </p>
            <p v-else-if="settingsDraft.ocr.targetId" class="config-hint">
              {{
                settingsDraft.ocr.targetId === "local"
                  ? "本地 OCR 模型可在“本地大模型”中按需下载。"
                  : "截图将发送至所选服务商，请选择支持图片识别的模型。"
              }}
            </p>
          </template>
          <p v-else class="config-hint">
            当前使用内置 OCR，在本地快速识别文字。
          </p>
        </section>

        <section class="config-card">
          <div class="config-card-header">
            <div class="config-title-group">
              <Keyboard :size="15" />
              <h3 class="config-title">全局快捷键</h3>
            </div>
            <label class="config-switch-label">
              <span class="switch-text">启用全局快捷键</span>
              <button
                class="config-switch"
                :class="{ 'is-checked': settingsDraft.hotkeys }"
                type="button"
                role="switch"
                :aria-checked="settingsDraft.hotkeys"
                :disabled="busy || !ready"
                @click="settingsDraft.hotkeys = !settingsDraft.hotkeys"
              >
                <span class="config-switch-thumb"></span>
              </button>
            </label>
          </div>

          <div class="shortcuts-grid">
            <label
              v-for="shortcut in shortcutFields"
              :key="shortcut.id"
              class="shortcut-item"
              :class="{ 'is-disabled': !settingsDraft.hotkeys }"
            >
              <span class="shortcut-label">{{ shortcut.label }}</span>
              <input
                class="shortcut-input"
                :class="{ 'is-recording': recordingShortcutId === shortcut.id }"
                :value="
                  recordingShortcutId === shortcut.id
                    ? '请按下组合键…'
                    : settingsDraft.shortcuts[shortcut.id]
                "
                placeholder="点击录制"
                readonly
                :disabled="busy || !ready || !settingsDraft.hotkeys"
                @focus="recordingShortcutId = shortcut.id"
                @blur="recordingShortcutId = ''"
                @keydown="recordShortcut($event, shortcut.id)"
                @keyup="
                  $event.key === 'PrintScreen' &&
                  recordShortcut($event, shortcut.id)
                "
              />
            </label>
          </div>
        </section>

        <section class="config-card">
          <div class="config-card-header">
            <div class="config-title-group">
              <HardDrive :size="15" />
              <h3 class="config-title">历史与贴图</h3>
            </div>
          </div>

          <div class="history-limit-row">
            <label class="config-field limit-input-field">
              <span class="field-label">历史记录上限（1–500 张）</span>
              <input
                v-model.number="settingsDraft.historyLimit"
                class="limit-input"
                type="number"
                min="1"
                max="500"
                step="1"
                required
                :disabled="busy || !ready"
              />
            </label>
            <div class="limit-presets">
              <button
                v-for="preset in historyPresets"
                :key="preset"
                class="preset-chip"
                :class="{ 'is-active': settingsDraft.historyLimit === preset }"
                type="button"
                :disabled="busy || !ready"
                @click="settingsDraft.historyLimit = preset"
              >
                {{ preset }} 张
              </button>
            </div>
          </div>

          <p class="config-hint">
            降低上限会删除最旧的截图文件并关闭对应贴图，无法撤销。
          </p>

          <div class="config-row-between">
            <span class="row-label">启动时自动恢复上次打开的桌面贴图</span>
            <button
              class="config-switch"
              :class="{ 'is-checked': settingsDraft.restorePins }"
              type="button"
              role="switch"
              :aria-checked="settingsDraft.restorePins"
              :disabled="busy || !ready"
              @click="settingsDraft.restorePins = !settingsDraft.restorePins"
            >
              <span class="config-switch-thumb"></span>
            </button>
          </div>

          <div class="config-row-between path-row">
            <div class="path-info" :title="dataPath">
              <FolderOpen :size="14" />
              <span class="path-text">{{ dataPath || "读取中…" }}</span>
            </div>
            <button
              class="tool-button"
              type="button"
              :disabled="busy || !ready || !settings.enabled"
              @click="run('reset-input')"
            >
              <span class="btn-label">取消全部鼠标穿透</span>
            </button>
          </div>
        </section>

        <div
          v-if="pendingTrimCount > 0"
          class="trim-confirm-banner"
          role="alert"
        >
          <span class="trim-text">
            保存后将删除最旧的
            {{ pendingTrimCount }} 张截图及其贴图，且无法撤销。
          </span>
          <div class="trim-actions">
            <button
              class="tool-button"
              type="button"
              :disabled="busy"
              @click="pendingTrimCount = 0"
            >
              <span class="btn-label">返回修改</span>
            </button>
            <button
              class="tool-button danger-solid-button"
              type="button"
              :disabled="busy"
              @click="commitSaveSettings"
            >
              <span class="btn-label">确认保存并清理</span>
            </button>
          </div>
        </div>

        <p v-if="error" class="config-error" role="alert">{{ error }}</p>

        <footer class="settings-footer">
          <button
            class="tool-button"
            type="button"
            :disabled="busy || !ready"
            @click="resetDraftToDefault"
          >
            <span class="btn-label">恢复默认</span>
          </button>
          <span class="footer-spacer"></span>
          <button
            class="tool-button"
            type="button"
            :disabled="busy"
            @click="closeSettings"
          >
            <span class="btn-label">取消</span>
          </button>
          <button
            class="tool-button primary-button"
            type="submit"
            :disabled="busy || !ready"
          >
            <span class="btn-label">保存设置</span>
          </button>
        </footer>
      </form>
    </FeatureConfigModal>
  </section>
</template>

<script setup>
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue"
import {
  ClipboardPaste,
  Copy,
  Download,
  Eye,
  FolderOpen,
  HardDrive,
  ImagePlus,
  Keyboard,
  MousePointer2,
  Pin,
  RefreshCw,
  ScanLine,
  ScrollText,
  Sparkles,
  Trash2
} from "lucide-vue-next"
import { ElOption, ElOptionGroup, ElSelect } from "element-plus"
import "element-plus/es/components/select/style/css"
import { screenshotApi } from "@/api/modules/screenshot"
import { localModelsApi } from "@/api/modules/local-models"
import { systemApi } from "@/api/modules/system"
import { subscribeReady } from "@/api/request"
import { createMessage } from "@/utils/message"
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
const selectedId = ref("")
const activeFilter = ref("all")
const confirmDeleteId = ref("")
const recordingShortcutId = ref("")
const pendingTrimCount = ref(0)
const refreshing = ref(false)
const historyPresets = [20, 50, 100, 200]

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
        (target) =>
          target.id === settingsDraft.value.ocr.targetId && !target.disabled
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
  if (props.serviceMode) {
    return (
      sharedSources.value.find((item) => item.id === targetId)?.models || []
    )
  }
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

const filterTabs = computed(() => {
  const all = entries.value
  const visible = all.filter(
    (entry) => entry.pin?.lifecycle === "open" && entry.pin?.visible
  ).length
  const restorable = all.filter(
    (entry) =>
      entry.pin &&
      (entry.pin.lifecycle === "closed" ||
        (entry.pin.lifecycle === "open" && !entry.pin.visible))
  ).length
  return [
    { id: "all", label: "全部", count: all.length },
    { id: "visible", label: "桌面显示中", count: visible },
    { id: "restorable", label: "已隐藏 / 可恢复", count: restorable }
  ]
})

const filteredEntries = computed(() => {
  if (activeFilter.value === "visible") {
    return entries.value.filter(
      (entry) => entry.pin?.lifecycle === "open" && entry.pin?.visible
    )
  }
  if (activeFilter.value === "restorable") {
    return entries.value.filter(
      (entry) =>
        entry.pin &&
        (entry.pin.lifecycle === "closed" ||
          (entry.pin.lifecycle === "open" && !entry.pin.visible))
    )
  }
  return entries.value
})

const activeEntry = computed(() => {
  const list = filteredEntries.value
  return list.find((entry) => entry.id === selectedId.value) || list[0] || null
})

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

function pinClass(pin) {
  if (pin.lifecycle === "open" && pin.visible) return "is-visible"
  if (pin.lifecycle === "open" && !pin.visible) return "is-hidden"
  return "is-closed"
}

function selectEntry(id) {
  selectedId.value = id
  confirmDeleteId.value = ""
}

function selectFilter(id) {
  activeFilter.value = id
  confirmDeleteId.value = ""
  const list = filteredEntries.value
  if (list.length && !list.some((entry) => entry.id === selectedId.value)) {
    selectedId.value = list[0].id
  }
}

function formatTime(value) {
  return new Date(value).toLocaleString("zh-CN", {
    month: "2-digit",
    day: "2-digit",
    hour: "2-digit",
    minute: "2-digit"
  })
}

async function load(manual = false) {
  if (loading || disposed) return
  loading = true
  if (manual) refreshing.value = true
  try {
    const result = await screenshotApi.call("list")
    if (disposed) return
    entries.value = result.entries
    if (!selectedId.value && result.entries.length) {
      selectedId.value = result.entries[0].id
    }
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
    if (manual) refreshing.value = false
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
    if (action === "reset-input") {
      createMessage.success("已取消全部贴图鼠标穿透")
    }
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
  const filePath = await systemApi
    .selectFile({
      title: "打开图片并贴到桌面",
      filters: [{ name: "图片", extensions: ["png", "jpg", "jpeg", "webp"] }]
    })
    .catch((cause) => {
      error.value = String(cause)
      return ""
    })
  if (filePath) await run("import", { path: filePath })
}

function openSettings() {
  settingsDraft.value = JSON.parse(JSON.stringify(settings.value))
  pendingTrimCount.value = 0
  error.value = ""
  showSettings.value = true
}

function closeSettings() {
  if (busy.value) return
  pendingTrimCount.value = 0
  showSettings.value = false
  emit("close")
}

function resetDraftToDefault() {
  settingsDraft.value = defaultSettings()
  pendingTrimCount.value = 0
  error.value = ""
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
  recordingShortcutId.value = ""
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
    pendingTrimCount.value === 0
  ) {
    pendingTrimCount.value = entries.value.length - draft.historyLimit
    return
  }
  await commitSaveSettings()
}

async function commitSaveSettings() {
  busy.value = true
  error.value = ""
  try {
    await screenshotApi.call(
      "settings",
      JSON.parse(JSON.stringify(settingsDraft.value))
    )
    pendingTrimCount.value = 0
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

async function confirmDeleteEntry(entry) {
  confirmDeleteId.value = ""
  await run("delete", { id: entry.id })
}

onMounted(async () => {
  try {
    // 先订阅再读取，避免初始化期间新截图被遗漏。
    unlisten = await subscribeReady("screenshot:changed", () => load())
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
  if (props.settingsOnly || showSettings.value) {
    screenshotApi.call("pause-hotkeys", { paused: false }).catch(() => {})
  }
  disposed = true
  unlisten?.()
  unlistenError?.()
  unlistenLocalModels?.()
})
</script>

<style scoped lang="less">
.screenshot-tool {
  --ss-accent: #2563eb;
  --ss-accent-hover: #1d4ed8;
  --ss-accent-soft: rgba(37, 99, 235, 0.1);
  --ss-accent-border: rgba(37, 99, 235, 0.28);
  --ss-teal: #0d9488;
  --ss-teal-soft: rgba(13, 148, 136, 0.12);
  --ss-amber: #d97706;
  --ss-amber-soft: rgba(217, 119, 6, 0.12);
  --ss-amber-border: rgba(217, 119, 6, 0.3);
  --ss-rose: #e11d48;
  --ss-rose-hover: #be123c;
  --ss-rose-soft: rgba(225, 29, 72, 0.09);
  --ss-rose-border: rgba(225, 29, 72, 0.28);

  display: flex;
  min-height: 0;
  flex: 1;
  flex-direction: column;
  overflow: hidden;
  color: var(--color-text);

  .tool-button {
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    gap: 6px;
    padding: 8px 12px;
    border: 1px solid var(--color-line);
    border-radius: 8px;
    background: var(--color-panel);
    color: var(--color-text);
    font-size: 13px;
    white-space: nowrap;
    cursor: pointer;
    transition:
      background-color 0.15s ease,
      border-color 0.15s ease,
      color 0.15s ease;

    :deep(.lucide) {
      display: block;
      flex: none;
      transform: translateY(-1px);
    }

    .is-spinning {
      animation: ss-spin 0.9s linear infinite;
    }

    .btn-label {
      line-height: 1;
    }

    .action-shortcut {
      padding: 2px 6px;
      border-radius: 5px;
      background: rgba(255, 255, 255, 0.18);
      font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
      font-size: 11px;
      line-height: 1;
    }

    &:hover:not(:disabled) {
      border-color: var(--ss-accent-border);
      background: var(--color-panel-soft);
    }

    &:disabled {
      opacity: 0.5;
      cursor: not-allowed;
    }

    &.icon-only-button {
      width: 34px;
      height: 34px;
      padding: 0;
    }

    &.full-width {
      width: 100%;
    }

    &.flex-button {
      flex: 1;
    }

    &.primary-button {
      border-color: var(--ss-accent);
      background: var(--ss-accent);
      color: #fff;

      &:hover:not(:disabled) {
        border-color: var(--ss-accent-hover);
        background: var(--ss-accent-hover);
      }
    }

    &.danger-button {
      border-color: var(--ss-rose-border);
      background: var(--ss-rose-soft);
      color: var(--ss-rose);
    }

    &.danger-solid-button {
      border-color: var(--ss-rose);
      background: var(--ss-rose);
      color: #fff;

      &:hover:not(:disabled) {
        border-color: var(--ss-rose-hover);
        background: var(--ss-rose-hover);
      }
    }
  }

  .screenshot-toolbar {
    display: flex;
    flex: none;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding: 12px 20px;
    border-bottom: 1px solid var(--color-line);
    background: var(--color-panel);

    .toolbar-primary-group,
    .toolbar-utility-group {
      display: flex;
      flex-wrap: wrap;
      align-items: center;
      gap: 8px;
    }
  }

  .notice-stack {
    display: flex;
    flex: none;
    flex-direction: column;
    gap: 6px;
    padding: 10px 20px 0;

    .notice-banner {
      padding: 8px 12px;
      border-radius: 8px;
      font-size: 12px;
      line-height: 1.5;

      &.is-error {
        border: 1px solid var(--ss-rose-border);
        background: var(--ss-rose-soft);
        color: var(--ss-rose);
      }

      &.is-warning {
        border: 1px solid var(--ss-amber-border);
        background: var(--ss-amber-soft);
        color: var(--ss-amber);
      }
    }
  }

  .filter-bar {
    display: flex;
    flex: none;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 10px 20px;
    border-bottom: 1px solid var(--color-line);
    background: var(--color-panel-soft);

    .filter-tabs {
      display: flex;
      align-items: center;
      gap: 6px;

      .filter-tab {
        display: inline-flex;
        align-items: center;
        gap: 6px;
        padding: 6px 10px;
        border: 1px solid transparent;
        border-radius: 8px;
        background: transparent;
        color: var(--color-text-muted);
        font-size: 12px;
        cursor: pointer;
        transition:
          background-color 0.15s ease,
          color 0.15s ease,
          border-color 0.15s ease;

        .tab-label {
          line-height: 1;
        }

        .tab-count {
          padding: 2px 6px;
          border-radius: 999px;
          background: var(--color-line);
          color: var(--color-text-muted);
          font-size: 11px;
          line-height: 1;
        }

        &:hover {
          color: var(--color-text);
        }

        &.is-active {
          border-color: var(--ss-accent-border);
          background: var(--color-panel);
          color: var(--ss-accent);

          .tab-count {
            background: var(--ss-accent-soft);
            color: var(--ss-accent);
          }
        }
      }
    }

    .filter-stats {
      display: flex;
      align-items: center;
      gap: 8px;

      .stat-pill {
        display: inline-flex;
        align-items: center;
        gap: 6px;
        padding: 5px 10px;
        border: 1px solid var(--color-line);
        border-radius: 999px;
        background: var(--color-panel);
        color: var(--color-text-muted);
        font-size: 12px;

        :deep(.lucide) {
          display: block;
          flex: none;
          transform: translateY(-1px);
        }

        .stat-text {
          line-height: 1;
        }

        &.accent-pill {
          border-color: var(--ss-accent-border);
          background: var(--ss-accent-soft);
          color: var(--ss-accent);
        }
      }
    }
  }

  .screenshot-empty {
    display: flex;
    flex: 1;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 10px;
    padding: 40px 24px;
    text-align: center;

    .empty-icon {
      display: flex;
      width: 64px;
      height: 64px;
      align-items: center;
      justify-content: center;
      border-radius: 18px;
      background: var(--ss-accent-soft);
      color: var(--ss-accent);
    }

    .empty-title {
      font-size: 15px;
      color: var(--color-text);
    }

    .empty-description {
      color: var(--color-text-muted);
      font-size: 13px;
    }

    .empty-shortcut {
      padding: 5px 12px;
      border: 1px solid var(--color-line);
      border-radius: 999px;
      background: var(--color-panel-soft);
      color: var(--color-text-muted);
      font-size: 12px;
    }
  }

  .screenshot-workspace {
    display: flex;
    min-height: 0;
    flex: 1;
    overflow: hidden;

    .gallery-pane {
      min-width: 0;
      flex: 1;
      padding: 16px 20px;
      overflow-y: auto;
      background: var(--color-panel);

      .gallery-grid {
        display: grid;
        grid-template-columns: repeat(auto-fill, minmax(196px, 1fr));
        gap: 12px;

        .gallery-card {
          display: flex;
          flex-direction: column;
          border: 1px solid var(--color-line);
          border-radius: 12px;
          background: var(--color-panel-soft);
          overflow: hidden;
          cursor: pointer;
          transition:
            border-color 0.15s ease,
            box-shadow 0.15s ease,
            transform 0.15s ease;

          &:hover {
            border-color: var(--ss-accent-border);

            .card-thumb-wrap {
              .card-quick-bar {
                opacity: 1;
                transform: translateY(0);
              }
            }
          }

          &.is-selected {
            border-color: var(--ss-accent);
            box-shadow: 0 0 0 2px var(--ss-accent-soft);
          }

          .card-thumb-wrap {
            position: relative;
            display: flex;
            height: 132px;
            align-items: center;
            justify-content: center;
            background:
              linear-gradient(
                45deg,
                rgba(148, 163, 184, 0.1) 25%,
                transparent 25%
              ),
              linear-gradient(
                -45deg,
                rgba(148, 163, 184, 0.1) 25%,
                transparent 25%
              ),
              linear-gradient(
                45deg,
                transparent 75%,
                rgba(148, 163, 184, 0.1) 75%
              ),
              linear-gradient(
                -45deg,
                transparent 75%,
                rgba(148, 163, 184, 0.1) 75%
              );
            background-size: 14px 14px;
            background-position:
              0 0,
              0 7px,
              7px -7px,
              -7px 0;
            overflow: hidden;

            .card-image {
              max-width: 100%;
              max-height: 100%;
              object-fit: contain;
            }

            .missing-image {
              color: var(--color-text-muted);
              font-size: 12px;
            }

            .card-state-pill {
              position: absolute;
              top: 8px;
              right: 8px;
              padding: 3px 8px;
              border-radius: 999px;
              background: rgba(15, 23, 42, 0.72);
              color: #fff;
              font-size: 11px;
              line-height: 1;

              &.is-visible {
                background: var(--ss-teal);
              }

              &.is-hidden {
                background: var(--ss-amber);
              }
            }

            .card-quick-bar {
              position: absolute;
              right: 8px;
              bottom: 8px;
              left: 8px;
              display: flex;
              align-items: center;
              gap: 6px;
              opacity: 0;
              transform: translateY(4px);
              transition:
                opacity 0.15s ease,
                transform 0.15s ease;

              .quick-btn {
                display: inline-flex;
                flex: 1;
                align-items: center;
                justify-content: center;
                gap: 4px;
                height: 28px;
                padding: 0 8px;
                border: 1px solid rgba(255, 255, 255, 0.22);
                border-radius: 7px;
                background: rgba(15, 23, 42, 0.78);
                color: #fff;
                font-size: 12px;
                cursor: pointer;

                :deep(.lucide) {
                  display: block;
                  flex: none;
                  transform: translateY(-1px);
                }

                .quick-label {
                  line-height: 1;
                }

                &:hover:not(:disabled) {
                  background: var(--ss-accent);
                }

                &:disabled {
                  opacity: 0.5;
                  cursor: not-allowed;
                }

                &.icon-btn {
                  width: 28px;
                  flex: none;
                  padding: 0;
                }
              }
            }
          }

          .card-meta {
            display: flex;
            align-items: center;
            justify-content: space-between;
            gap: 8px;
            padding: 8px 10px;
            border-top: 1px solid var(--color-line);
            background: var(--color-panel);
            font-size: 12px;

            .card-size {
              color: var(--color-text);
            }

            .card-time {
              color: var(--color-text-muted);
            }
          }
        }
      }

      .gallery-empty {
        padding: 48px 16px;
        color: var(--color-text-muted);
        font-size: 13px;
        text-align: center;
      }
    }

    .inspector-pane {
      display: flex;
      width: 304px;
      flex: none;
      flex-direction: column;
      gap: 14px;
      padding: 16px 18px;
      border-left: 1px solid var(--color-line);
      background: var(--color-panel-soft);
      overflow-y: auto;

      .inspector-preview {
        position: relative;
        display: flex;
        height: 186px;
        flex: none;
        align-items: center;
        justify-content: center;
        padding: 8px;
        border: 1px solid var(--color-line);
        border-radius: 12px;
        background:
          linear-gradient(
            45deg,
            rgba(148, 163, 184, 0.12) 25%,
            transparent 25%
          ),
          linear-gradient(
            -45deg,
            rgba(148, 163, 184, 0.12) 25%,
            transparent 25%
          ),
          linear-gradient(
            45deg,
            transparent 75%,
            rgba(148, 163, 184, 0.12) 75%
          ),
          linear-gradient(
            -45deg,
            transparent 75%,
            rgba(148, 163, 184, 0.12) 75%
          );
        background-size: 16px 16px;
        background-position:
          0 0,
          0 8px,
          8px -8px,
          -8px 0;
        overflow: hidden;

        .preview-image {
          max-width: 100%;
          max-height: 100%;
          object-fit: contain;
        }

        .missing-image {
          color: var(--color-text-muted);
          font-size: 12px;
        }

        .preview-state-pill {
          position: absolute;
          top: 8px;
          right: 8px;
          padding: 4px 8px;
          border-radius: 999px;
          background: rgba(15, 23, 42, 0.72);
          color: #fff;
          font-size: 11px;
          line-height: 1;

          &.is-visible {
            background: var(--ss-teal);
          }

          &.is-hidden {
            background: var(--ss-amber);
          }
        }
      }

      .inspector-meta {
        display: flex;
        flex-direction: column;
        gap: 8px;
        padding: 12px;
        border: 1px solid var(--color-line);
        border-radius: 12px;
        background: var(--color-panel);

        .meta-item {
          display: flex;
          align-items: center;
          justify-content: space-between;
          gap: 10px;
          font-size: 12px;

          .meta-label {
            color: var(--color-text-muted);
          }

          .meta-value {
            color: var(--color-text);
          }
        }
      }

      .inspector-actions {
        display: flex;
        flex-direction: column;
        gap: 8px;

        .action-row {
          display: flex;
          gap: 8px;
        }

        .delete-confirm-box {
          display: flex;
          flex-direction: column;
          gap: 10px;
          padding: 10px 12px;
          border: 1px solid var(--ss-rose-border);
          border-radius: 10px;
          background: var(--ss-rose-soft);

          .confirm-text {
            color: var(--ss-rose);
            font-size: 12px;
            line-height: 1.45;
          }

          .confirm-buttons {
            display: flex;
            gap: 8px;
          }
        }
      }

      .inspector-tip {
        display: flex;
        align-items: flex-start;
        gap: 8px;
        margin-top: auto;
        padding: 10px 12px;
        border: 1px dashed var(--color-line);
        border-radius: 10px;
        background: var(--color-panel);
        color: var(--color-text-muted);
        font-size: 12px;
        line-height: 1.5;

        :deep(.lucide) {
          display: block;
          flex: none;
          margin-top: 2px;
          color: var(--ss-accent);
        }

        .tip-text {
          min-width: 0;
        }
      }
    }
  }

  .config-loading {
    padding: 10px 12px;
    border-radius: 8px;
    background: var(--ss-accent-soft);
    color: var(--ss-accent);
    font-size: 13px;
  }

  .screenshot-settings {
    display: flex;
    flex-direction: column;
    gap: 14px;

    .config-card {
      display: flex;
      flex-direction: column;
      gap: 12px;
      padding: 16px 18px;
      border: 1px solid var(--color-line);
      border-radius: 14px;
      background: var(--color-panel-soft);

      .config-card-header {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 12px;

        .config-title-group {
          display: inline-flex;
          align-items: center;
          gap: 7px;
          color: var(--ss-accent);

          :deep(.lucide) {
            display: block;
            flex: none;
            transform: translateY(-1px);
          }

          .config-title {
            margin: 0;
            color: var(--color-text);
            font-size: 14px;
            line-height: 1;
          }
        }

        .config-switch-label {
          display: inline-flex;
          align-items: center;
          gap: 8px;
          color: var(--color-text-muted);
          font-size: 12px;
          cursor: pointer;

          .switch-text {
            line-height: 1;
          }
        }
      }

      .config-switch {
        width: 40px;
        height: 22px;
        flex: none;
        padding: 2px;
        border: none;
        border-radius: 999px;
        background: #cbd5e1;
        cursor: pointer;
        transition: background-color 0.2s ease;

        .config-switch-thumb {
          display: block;
          width: 18px;
          height: 18px;
          border-radius: 50%;
          background: #fff;
          box-shadow: 0 1px 2px rgba(0, 0, 0, 0.2);
          transition: transform 0.2s ease;
        }

        &.is-checked {
          background: var(--ss-accent);

          .config-switch-thumb {
            transform: translateX(18px);
          }
        }

        &:disabled {
          opacity: 0.55;
          cursor: not-allowed;
        }
      }

      .ocr-fields-grid {
        display: grid;
        grid-template-columns: repeat(2, minmax(0, 1fr));
        gap: 12px;
      }

      .config-field {
        display: flex;
        flex-direction: column;
        gap: 6px;

        .field-label {
          color: var(--color-text-muted);
          font-size: 12px;
          line-height: 1;
        }
      }

      .shortcuts-grid {
        display: grid;
        grid-template-columns: repeat(2, minmax(0, 1fr));
        gap: 10px;

        .shortcut-item {
          display: flex;
          align-items: center;
          justify-content: space-between;
          gap: 10px;
          padding: 8px 10px;
          border: 1px solid var(--color-line);
          border-radius: 10px;
          background: var(--color-panel);

          &.is-disabled {
            opacity: 0.55;
          }

          .shortcut-label {
            color: var(--color-text);
            font-size: 12px;
          }

          .shortcut-input {
            width: 118px;
            flex: none;
            padding: 5px 8px;
            border: 1px solid var(--color-line);
            border-radius: 7px;
            background: var(--color-panel-soft);
            color: var(--color-text);
            font-family:
              ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
            font-size: 12px;
            text-align: center;
            cursor: pointer;

            &.is-recording {
              border-color: var(--ss-accent);
              background: var(--ss-accent-soft);
              color: var(--ss-accent);
            }

            &:disabled {
              cursor: not-allowed;
            }
          }
        }
      }

      .history-limit-row {
        display: flex;
        flex-wrap: wrap;
        align-items: flex-end;
        justify-content: space-between;
        gap: 12px;

        .limit-input-field {
          width: 180px;

          .limit-input {
            height: 34px;
            padding: 0 10px;
            border: 1px solid var(--color-line);
            border-radius: 8px;
            background: var(--color-panel);
            color: var(--color-text);
            font-size: 13px;
          }
        }

        .limit-presets {
          display: flex;
          align-items: center;
          gap: 6px;

          .preset-chip {
            height: 34px;
            padding: 0 10px;
            border: 1px solid var(--color-line);
            border-radius: 8px;
            background: var(--color-panel);
            color: var(--color-text-muted);
            font-size: 12px;
            cursor: pointer;

            &:hover:not(:disabled) {
              border-color: var(--ss-accent-border);
              color: var(--color-text);
            }

            &.is-active {
              border-color: var(--ss-accent);
              background: var(--ss-accent-soft);
              color: var(--ss-accent);
            }

            &:disabled {
              opacity: 0.55;
              cursor: not-allowed;
            }
          }
        }
      }

      .config-row-between {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 12px;
        padding-top: 10px;
        border-top: 1px solid var(--color-line);

        .row-label {
          color: var(--color-text);
          font-size: 13px;
        }

        &.path-row {
          .path-info {
            display: flex;
            min-width: 0;
            flex: 1;
            align-items: center;
            gap: 6px;
            color: var(--color-text-muted);
            font-size: 12px;

            :deep(.lucide) {
              display: block;
              flex: none;
              transform: translateY(-1px);
            }

            .path-text {
              min-width: 0;
              overflow: hidden;
              text-overflow: ellipsis;
              white-space: nowrap;
            }
          }
        }
      }

      .config-hint {
        margin: 0;
        color: var(--color-text-muted);
        font-size: 12px;
        line-height: 1.5;
      }
    }

    .trim-confirm-banner {
      display: flex;
      flex-wrap: wrap;
      align-items: center;
      justify-content: space-between;
      gap: 10px;
      padding: 12px 14px;
      border: 1px solid var(--ss-amber-border);
      border-radius: 12px;
      background: var(--ss-amber-soft);

      .trim-text {
        color: var(--ss-amber);
        font-size: 12px;
        line-height: 1.45;
      }

      .trim-actions {
        display: flex;
        align-items: center;
        gap: 8px;
      }
    }

    .config-error {
      margin: 0;
      padding: 8px 12px;
      border: 1px solid var(--ss-rose-border);
      border-radius: 8px;
      background: var(--ss-rose-soft);
      color: var(--ss-rose);
      font-size: 12px;
      line-height: 1.45;
    }

    .settings-footer {
      display: flex;
      align-items: center;
      gap: 8px;
      padding-top: 4px;

      .footer-spacer {
        flex: 1;
      }
    }
  }
}

@keyframes ss-spin {
  from {
    transform: translateY(-1px) rotate(0deg);
  }
  to {
    transform: translateY(-1px) rotate(360deg);
  }
}
</style>
