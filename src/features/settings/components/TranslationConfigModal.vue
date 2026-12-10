<template>
  <FeatureConfigModal
    class="translation-config-modal"
    title="划词翻译配置"
    description="配置用于划词翻译的模型、账号、快捷键及目标语言"
    @close="$emit('close')"
  >
    <div class="translation-config-body">
      <div class="translation-section">
        <div class="translation-fields">
          <label class="translation-field">
            <span class="translation-field-label">模型来源</span>
            <el-select
              :model-value="modelValue.targetId"
              :placeholder="
                serviceMode
                  ? '选择本地模型或共享服务商'
                  : '选择本地模型、Provider 或账号'
              "
              filterable
              popper-class="feature-config-select-popper"
              @update:model-value="selectTarget"
            >
              <el-option-group
                v-for="group in targetGroups"
                :key="group.label"
                :label="group.label"
              >
                <el-option
                  v-for="item in group.items"
                  :key="item.id"
                  :label="item.name"
                  :value="item.id"
                  :disabled="item.disabled"
                />
              </el-option-group>
            </el-select>
          </label>

          <div class="translation-field-row">
            <label class="translation-field">
              <span class="translation-field-label">翻译模型</span>
              <el-select
                :model-value="modelValue.model"
                :placeholder="
                  local
                    ? '选择已下载的翻译模型'
                    : serviceMode
                      ? '选择翻译模型'
                      : '选择或输入模型名称'
                "
                filterable
                :allow-create="!local && !serviceMode"
                default-first-option
                popper-class="feature-config-select-popper"
                :disabled="!modelValue.targetId"
                @update:model-value="selectModel"
              >
                <el-option
                  v-for="model in modelOptions"
                  :key="model.id"
                  :label="model.name"
                  :value="model.id"
                />
              </el-select>
            </label>
            <label class="translation-field">
              <span class="translation-field-label">目标语言</span>
              <el-select
                :model-value="modelValue.targetLanguage"
                popper-class="feature-config-select-popper"
                @update:model-value="update({ targetLanguage: $event })"
              >
                <el-option
                  v-for="language in languages"
                  :key="language"
                  :label="language"
                  :value="language"
                />
              </el-select>
            </label>
          </div>
          <label v-if="local" class="translation-field">
            <span class="translation-field-label">源语言</span>
            <el-select
              :model-value="modelValue.sourceLanguage || 'auto'"
              filterable
              popper-class="feature-config-select-popper"
              @update:model-value="update({ sourceLanguage: $event })"
            >
              <el-option label="自动识别" value="auto" />
              <el-option
                v-for="language in localLanguages"
                :key="language.code"
                :label="language.label"
                :value="language.code"
              />
            </el-select>
          </label>
        </div>
      </div>

      <div class="translation-section">
        <div class="translation-section-header">
          <span class="translation-section-title">快捷键配置</span>
          <button
            class="translation-reset-btn"
            type="button"
            title="恢复默认快捷键"
            @click="resetShortcuts"
          >
            <RotateCcw :size="12" />
            <span>恢复默认</span>
          </button>
        </div>
        <div class="translation-field-row">
          <label class="translation-field">
            <span class="translation-field-label-wrap">
              <span>划词翻译快捷键</span>
              <span class="translation-field-sub">选中文本触发</span>
            </span>
            <div class="translation-shortcut-wrap">
              <input
                class="translation-shortcut-input"
                :value="modelValue.shortcut || 'Ctrl+Alt+T'"
                placeholder="点击后按下快捷键"
                readonly
                @keydown="recordShortcut($event, 'shortcut')"
                @keyup="
                  $event.key === 'PrintScreen' &&
                  recordShortcut($event, 'shortcut')
                "
              />
              <kbd class="translation-shortcut-kbd">{{
                modelValue.shortcut || "Ctrl+Alt+T"
              }}</kbd>
            </div>
          </label>
          <label class="translation-field">
            <span class="translation-field-label-wrap">
              <span>剪贴板翻译快捷键</span>
              <span class="translation-field-sub">复制后直接翻译</span>
            </span>
            <div class="translation-shortcut-wrap">
              <input
                class="translation-shortcut-input"
                :value="modelValue.clipboardShortcut || 'Ctrl+Alt+Shift+T'"
                placeholder="点击后按下快捷键"
                readonly
                @keydown="recordShortcut($event, 'clipboardShortcut')"
                @keyup="
                  $event.key === 'PrintScreen' &&
                  recordShortcut($event, 'clipboardShortcut')
                "
              />
              <kbd class="translation-shortcut-kbd">{{
                modelValue.clipboardShortcut || "Ctrl+Alt+Shift+T"
              }}</kbd>
            </div>
          </label>
        </div>
        <p v-if="shortcutError" class="translation-field-error">
          {{ shortcutError }}
        </p>
      </div>

      <div class="translation-notices">
        <p v-if="invalidTarget" class="translation-error">
          所选模型来源不可用，或本地模型已删除，请重新选择。
        </p>
        <p v-else-if="invalidSharedModel" class="translation-error">
          所选模型已不在共享服务商目录中，请重新选择。
        </p>
        <p v-if="localModelsError" class="translation-error">
          {{ localModelsError }}
        </p>
        <p v-if="desktopStatus.error" class="translation-error">
          {{ desktopStatus.error }}
        </p>
        <p class="translation-hint">
          本地翻译模型可在“本地大模型”中下载。按快捷键划词取词，或先复制再按
          <strong>{{
            modelValue.clipboardShortcut || "Ctrl+Alt+Shift+T"
          }}</strong>
          翻译剪贴板。
        </p>
      </div>

      <footer class="translation-config-footer">
        <button
          class="translation-cancel-btn"
          type="button"
          @click="$emit('close')"
        >
          关闭
        </button>
      </footer>
    </div>
  </FeatureConfigModal>
</template>

<script setup>
import { computed, onBeforeUnmount, onMounted, ref } from "vue"
import { RotateCcw } from "lucide-vue-next"
import { translationApi } from "@/api"
import { localModelsApi } from "@/api/modules/local-models"
import { subscribeReady } from "@/api/request"
import { shortcutFromEvent } from "@/utils/shortcuts"
import { ElOption, ElOptionGroup, ElSelect } from "element-plus"
import "element-plus/es/components/select/style/css"
import FeatureConfigModal from "./FeatureConfigModal.vue"
import { sharedModelSources } from "@/features/assistant/model-options"

const props = defineProps({
  modelValue: { type: Object, required: true },
  serviceMode: { type: Boolean, default: false },
  providers: { type: Array, default: () => [] },
  codexAccounts: { type: Array, default: () => [] },
  runtimeModels: { type: Array, default: () => [] }
})

const emit = defineEmits(["update:modelValue", "save", "close"])

const cloudLanguages = [
  "简体中文",
  "繁體中文",
  "English",
  "日本語",
  "한국어",
  "Français",
  "Deutsch",
  "Español"
]

const desktopStatus = ref({ error: "" })
const shortcutError = ref("")
const localModels = ref([])
const localModelsError = ref("")
const local = computed(() => props.modelValue.targetId === "local")
const localLanguages = computed(
  () =>
    localModels.value.find((model) => model.id === props.modelValue.model)
      ?.languages || []
)
const languages = computed(() =>
  local.value
    ? localLanguages.value.map((language) => language.label)
    : cloudLanguages
)
let unsubscribeDesktopStatus = null
let unsubscribeLocalModels = null
let disposed = false
let localSequence = 0

async function loadLocalModels() {
  const sequence = ++localSequence
  try {
    // 只列出已下载且具备翻译能力的模型，OCR 模型不会出现在这里。
    const result = await localModelsApi.installed("translation")
    if (disposed || sequence !== localSequence) return
    localModels.value = result.models
    localModelsError.value = ""
  } catch (error) {
    if (!disposed && sequence === localSequence) {
      localModels.value = []
      localModelsError.value = `本地翻译模型读取失败：${error.message || error}`
    }
  }
}

async function loadDesktopStatus() {
  try {
    desktopStatus.value = await translationApi.desktopStatus()
  } catch (error) {
    desktopStatus.value = { error: error.message || String(error) }
  }
}

const sharedSources = computed(() =>
  props.serviceMode ? sharedModelSources(props) : []
)

const legacyTargetGroups = computed(() => [
  {
    label: "Codex Provider",
    items: props.providers
      .filter((item) => item.cli === "codex" && item.enabled !== false)
      .map((item) => ({ id: item.id, name: item.name }))
  },
  {
    label: "Codex 官方账号",
    items: props.codexAccounts
      .filter((item) => item.disabled !== true)
      .map((item) => ({
        id: `account:${item.id}`,
        name: item.email || item.accountId || item.id
      }))
  }
])
const targetGroups = computed(() =>
  [
    {
      label: "本地模型",
      items: [
        {
          id: "local",
          name: "本地翻译模型",
          disabled: !localModels.value.length
        }
      ]
    },
    ...(props.serviceMode
      ? [{ label: "共享服务商", items: sharedSources.value }]
      : legacyTargetGroups.value)
  ].filter((group) => group.items.length > 0)
)

const official = computed(() =>
  Boolean(props.modelValue.targetId?.startsWith("account:"))
)

const selectedProvider = computed(() =>
  props.providers.find(
    (item) => item.id === props.modelValue.targetId && item.cli === "codex"
  )
)

const invalidTarget = computed(
  () =>
    props.modelValue.targetId &&
    (local.value
      ? !localModels.value.some((model) => model.id === props.modelValue.model)
      : !targetGroups.value.some((group) =>
          group.items.some(
            (item) => item.id === props.modelValue.targetId && !item.disabled
          )
        ))
)

const modelOptions = computed(() => {
  const { targetId, model } = props.modelValue
  if (local.value) return localModels.value
  if (props.serviceMode) {
    const models =
      sharedSources.value.find((item) => item.id === targetId)?.models || []
    return models.map((name) => ({ id: name, name }))
  }
  return [
    ...new Set(
      [
        selectedProvider.value?.runtimeConfig?.mainModel,
        ...props.runtimeModels
          .filter(
            (item) =>
              item.providerId === targetId ||
              (official.value &&
                props.providers.some(
                  (provider) =>
                    provider.id === item.providerId && provider.cli === "codex"
                ))
          )
          .map((item) => item.name || item.id),
        model
      ].filter(Boolean)
    )
  ].map((name) => ({ id: name, name }))
})
const invalidSharedModel = computed(
  () =>
    props.serviceMode &&
    !local.value &&
    props.modelValue.model &&
    !modelOptions.value.some((item) => item.id === props.modelValue.model)
)

function update(changes) {
  const next = { ...props.modelValue, ...changes }
  // 快捷键先校验再单独保存，普通配置修改不提交其他功能的草稿。
  if (
    ("shortcut" in changes || "clipboardShortcut" in changes) &&
    next.shortcut === next.clipboardShortcut
  ) {
    shortcutError.value = "划词翻译与剪贴板翻译快捷键不能相同"
    return
  }
  shortcutError.value = ""
  emit("update:modelValue", next)
  emit("save", changes)
}

function selectTarget(targetId) {
  if (targetId === "local") {
    const model =
      localModels.value.find((model) => model.id === props.modelValue.model) ||
      localModels.value[0]
    if (!model) return
    selectModel(model.id, targetId)
    return
  }
  if (props.serviceMode) {
    const model = sharedSources.value.find((item) => item.id === targetId)
      ?.models[0]
    if (model) update({ targetId, model })
    return
  }
  const provider = props.providers.find((item) => item.id === targetId)
  const model =
    provider?.runtimeConfig?.mainModel ||
    (local.value ? "" : props.modelValue.model)
  update({ targetId, model })
}

function selectModel(modelId, targetId = props.modelValue.targetId) {
  if (targetId !== "local") return update({ model: modelId })
  const model = localModels.value.find((model) => model.id === modelId)
  if (!model) return
  // 按选中模型自己的语言范围调整配置，刷新列表不替换用户已经选择的模型。
  const targetLanguage = model.languages.some(
    (language) => language.label === props.modelValue.targetLanguage
  )
    ? props.modelValue.targetLanguage
    : model.languages[0]?.label || ""
  const sourceLanguage = model.languages.some(
    (language) => language.code === props.modelValue.sourceLanguage
  )
    ? props.modelValue.sourceLanguage
    : "auto"
  update({ targetId, model: model.id, targetLanguage, sourceLanguage })
}

function recordShortcut(event, field) {
  try {
    const shortcut = shortcutFromEvent(event)
    if (!shortcut) return
    shortcutError.value = ""
    update({ [field]: shortcut })
  } catch (error) {
    shortcutError.value = error.message
  }
}

function resetShortcuts() {
  shortcutError.value = ""
  update({
    shortcut: "Ctrl+Alt+T",
    clipboardShortcut: "Ctrl+Alt+Shift+T"
  })
}

onMounted(async () => {
  loadDesktopStatus()
  unsubscribeDesktopStatus = translationApi.onDesktopStatus(loadDesktopStatus)
  try {
    const stop = await subscribeReady("local-models:changed", loadLocalModels)
    if (disposed) return stop()
    unsubscribeLocalModels = stop
    await loadLocalModels()
  } catch (error) {
    if (!disposed) localModelsError.value = String(error)
  }
})

onBeforeUnmount(() => {
  disposed = true
  localSequence++
  unsubscribeDesktopStatus?.()
  unsubscribeLocalModels?.()
})
</script>

<style scoped lang="less">
.translation-config-modal {
  .translation-config-body {
    display: flex;
    flex-direction: column;
    gap: 14px;

    .translation-section {
      display: flex;
      flex-direction: column;
      gap: 8px;

      .translation-section-header {
        display: flex;
        align-items: center;
        justify-content: space-between;

        .translation-section-title {
          font-size: 13px;
          font-weight: 600;
          color: var(--color-text);
        }

        .translation-reset-btn {
          display: inline-flex;
          align-items: center;
          gap: 4px;
          padding: 3px 8px;
          border: 1px solid var(--color-line);
          border-radius: 5px;
          background: transparent;
          color: var(--color-text-muted);
          font-size: 11.5px;
          cursor: pointer;
          transition: all 0.15s ease;

          &:hover {
            border-color: var(--color-line-strong);
            color: var(--color-text);
            background: var(--color-panel-soft);
          }
        }
      }
    }

    .translation-fields {
      display: flex;
      flex-direction: column;
      gap: 10px;
    }

    .translation-field-row {
      display: grid;
      grid-template-columns: 1fr 1fr;
      gap: 12px;

      @media (max-width: 520px) {
        grid-template-columns: 1fr;
      }
    }

    .translation-field {
      display: flex;
      flex-direction: column;
      gap: 5px;

      .translation-field-label,
      span {
        font-size: 13px;
        font-weight: 500;
        color: var(--color-text);
      }

      .translation-field-label-wrap {
        display: flex;
        align-items: baseline;
        justify-content: space-between;

        .translation-field-sub {
          font-size: 11px;
          font-weight: 400;
          color: var(--color-text-muted);
        }
      }

      .translation-shortcut-wrap {
        position: relative;
        display: flex;
        align-items: center;

        .translation-shortcut-input {
          width: 100%;
          height: 36px;
          padding: 0 10px;
          padding-right: 85px;
          border: 1px solid var(--color-line);
          border-radius: 7px;
          background: var(--color-panel);
          color: var(--color-text);
          font-size: 13px;
          cursor: pointer;
          transition:
            border-color 0.15s ease,
            box-shadow 0.15s ease;

          &:hover {
            border-color: var(--color-line-strong);
          }

          &:focus {
            outline: none;
            border-color: #2563eb;
            box-shadow: 0 0 0 2px rgba(37, 99, 235, 0.15);
          }
        }

        .translation-shortcut-kbd {
          position: absolute;
          right: 7px;
          display: inline-flex;
          align-items: center;
          padding: 2px 6px;
          border: 1px solid var(--color-line);
          border-radius: 4px;
          background: var(--color-panel-soft);
          color: var(--color-text-muted);
          font-family:
            ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace;
          font-size: 11px;
          font-weight: 500;
          pointer-events: none;
        }
      }
    }

    .translation-field-error {
      margin: 0;
      color: var(--color-danger);
      font-size: 12px;
    }

    .translation-notices {
      display: flex;
      flex-direction: column;
      gap: 6px;
      padding: 10px 12px;
      border-radius: 7px;
      background: var(--color-panel-soft);
      border: 1px solid var(--color-line);

      .translation-hint {
        margin: 0;
        color: var(--color-text-muted);
        font-size: 12px;
        line-height: 1.5;

        strong {
          color: var(--color-text);
        }
      }

      .translation-error {
        margin: 0;
        color: var(--color-danger);
        font-size: 12px;
        line-height: 1.5;
      }
    }

    .translation-config-footer {
      display: flex;
      justify-content: flex-end;
      align-items: center;
      gap: 10px;
      padding-top: 4px;

      .translation-cancel-btn,
      .translation-secondary-btn {
        display: inline-flex;
        align-items: center;
        justify-content: center;
        height: 34px;
        padding: 0 18px;
        border: 1px solid var(--color-line);
        border-radius: 6px;
        background: var(--color-panel);
        color: var(--color-text);
        font-size: 13px;
        cursor: pointer;
        transition: all 0.15s ease;

        &:hover {
          background: var(--color-panel-soft);
          border-color: var(--color-line-strong);
        }

        &:active {
          transform: translateY(1px);
        }
      }
    }
  }
}
</style>
