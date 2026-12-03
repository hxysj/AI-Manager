<template>
  <details
    v-if="chatMenu"
    ref="chatPicker"
    class="assistant-chat-picker"
    :class="{ 'assistant-chat-picker-compact': compact }"
    @focusout="closeChatPicker"
    @keydown.esc="closeChatPickerOnEscape"
    @toggle="$emit('menu-change', $event.currentTarget.open)"
  >
    <summary
      class="assistant-chat-trigger"
      :aria-disabled="disabled || modelSaving"
      @click="openChatPicker"
    >
      <Box :size="16" />
      <span class="assistant-chat-model" :title="settings.model">{{
        settings.model || "选择模型"
      }}</span>
      <span
        v-if="currentProvider"
        class="assistant-chat-provider-label"
        :title="currentProvider.label"
        >{{ currentProvider.label }}</span
      >
      <ChevronDown :size="13" />
    </summary>
    <div class="assistant-chat-menu">
      <div class="assistant-chat-sources" aria-label="服务商">
        <button
          v-for="group in modelGroups"
          :key="group.value"
          class="assistant-chat-option"
          type="button"
          :aria-pressed="group.value === activeProvider?.value"
          :title="group.label"
          @pointerenter="providerId = group.value"
          @click="providerId = group.value"
        >
          <span class="assistant-chat-option-label">{{ group.label }}</span
          ><ChevronRight :size="13" />
        </button>
      </div>
      <div class="assistant-chat-model-column" aria-label="模型">
        <input
          v-model="modelSearch"
          class="assistant-chat-search"
          aria-label="搜索模型"
          placeholder="搜索模型"
          @keydown.enter.stop.prevent="chooseSearchedModel"
        />
        <div class="assistant-chat-model-results">
          <button
            v-for="option in filteredModels"
            :key="option.value"
            class="assistant-chat-option"
            type="button"
            :disabled="option.disabled"
            :title="option.label"
            :aria-pressed="
              settings.targetId === activeProvider.value &&
              settings.model === option.value
            "
            @click="selectModel([activeProvider.value, option.value])"
          >
            <span class="assistant-chat-option-label">{{ option.label }}</span>
            <span
              v-for="tag in option.tags"
              :key="tag"
              class="assistant-chat-model-tag"
              >{{ tag }}</span
            >
            <Check
              v-if="
                settings.targetId === activeProvider.value &&
                settings.model === option.value
              "
              :size="15"
            />
          </button>
          <p v-if="!filteredModels.length" class="assistant-chat-empty">
            {{
              !compact &&
              activeProvider?.value !== "local" &&
              modelSearch.trim()
                ? "按 Enter 使用此模型名"
                : "没有匹配的模型"
            }}
          </p>
        </div>
      </div>
    </div>
  </details>
  <div
    v-else
    class="assistant-model-control"
    :class="{
      'assistant-model-compact': compact,
      'assistant-model-saved': settings.model && !selectedModel
    }"
    :title="settings.model || '选择模型'"
  >
    <Box :size="16" class="assistant-model-icon" />
    <el-cascader
      ref="cascader"
      :model-value="selectedModel"
      :options="modelGroups"
      class="assistant-model-field"
      aria-label="当前模型"
      :placeholder="settings.model || '选择模型'"
      :popper-class="
        compact
          ? 'assistant-model-menu assistant-model-compact-popper'
          : 'assistant-model-menu'
      "
      :placement="compact ? 'bottom-end' : 'top-end'"
      :fallback-placements="
        compact ? ['bottom-end'] : ['top-end', 'bottom-end']
      "
      :show-all-levels="false"
      :persistent="false"
      :disabled="disabled || modelSaving"
      @update:model-value="selectModel"
      @visible-change="$emit('menu-change', $event)"
    />
  </div>
</template>
<script setup>
import { computed, onBeforeUnmount, ref, watch } from "vue"
import { Box, Check, ChevronDown, ChevronRight } from "lucide-vue-next"
import { ElCascader } from "element-plus"
import "element-plus/es/components/cascader/style/css"
import { assistantApi, settingsApi } from "@/api"
import { useAssistantLocalModels } from "@/features/assistant/local-models"
const props = defineProps({
  settings: { type: Object, required: true },
  providers: { type: Array, default: () => [] },
  codexAccounts: { type: Array, default: () => [] },
  runtimeModels: { type: Array, default: () => [] },
  chatMenu: Boolean,
  compact: Boolean,
  persist: { type: Boolean, default: true },
  disabled: Boolean
})
const emit = defineEmits(["change", "saving", "error", "menu-change"])
const settings = computed(() => props.settings)
const cascader = ref(null)
const modelSaving = ref(false)
const customModels = ref({})
const { localModels, localModelsError } = useAssistantLocalModels()
watch(localModelsError, (error) => {
  if (error) emit("error", error)
})
let disposed = false
let selectionVersion = 0
watch(
  [
    () => settings.value.targetId,
    () => settings.value.model,
    () => settings.value.protocol
  ],
  () => {
    selectionVersion += 1
  },
  { flush: "sync" }
)
// 级联路径分别保存来源和模型，同名模型也能定位到对应的来源。
const modelGroups = computed(() =>
  [
    {
      value: "local",
      label: "本地模型",
      names: localModels.value.map((model) => model.id)
    },
    ...props.providers
      .filter((provider) => provider.enabled !== false)
      .map((provider) => ({
        value: provider.id,
        label: provider.serviceManaged
          ? provider.name
          : `${provider.name} · ${provider.cli === "claude" ? "Claude" : "Codex"} Provider`,
        names: [
          provider.runtimeConfig?.mainModel,
          ...props.runtimeModels
            .filter((model) => model.providerId === provider.id)
            .map((model) => model.name || model.id)
        ]
      })),
    ...props.codexAccounts
      .filter((account) => account.disabled !== true)
      .map((account) => ({
        value: `account:${account.id}`,
        label: `Codex 官方 · ${account.email || account.accountId || account.id}`,
        // 新账号只展示自身模型，旧账号沿用原有目录。
        names:
          account.modelNames ||
          props.runtimeModels
            .filter((model) =>
              props.providers.some(
                (provider) =>
                  provider.id === model.providerId && provider.cli === "codex"
              )
            )
            .map((model) => model.name || model.id)
      }))
  ].map(({ value, label, names }) => {
    const children = [
      ...new Set(
        [...names, ...(customModels.value[value] || [])].filter(Boolean)
      )
    ].map((model) => {
      const data = props.runtimeModels.find(
        (item) => item.providerId === value && (item.name || item.id) === model
      )
      return {
        value: model,
        label: model,
        ...(props.chatMenu
          ? {
              tags: [
                ...(value === "local" ? ["本地"] : []),
                ...(data?.catalog?.supportsVision ? ["图片"] : []),
                ...(data?.catalog?.supported_reasoning_levels?.length
                  ? ["推理"]
                  : [])
              ]
            }
          : {})
      }
    })
    if (!children.length)
      children.push({
        value: "",
        label: value === "local" ? "暂无已安装模型" : "暂无配置的模型",
        disabled: true
      })
    return { value, label, children }
  })
)
const selectedModel = computed(() => {
  const { targetId, model } = settings.value
  const group = modelGroups.value.find((item) => item.value === targetId)
  return model && group?.children.some((item) => item.value === model)
    ? [targetId, model]
    : undefined
})
const chatPicker = ref(null)
const providerId = ref("")
const modelSearch = ref("")
const currentProvider = computed(() =>
  modelGroups.value.find((group) => group.value === settings.value.targetId)
)
const activeProvider = computed(
  () =>
    modelGroups.value.find((group) => group.value === providerId.value) ||
    modelGroups.value[0]
)
const filteredModels = computed(() =>
  (activeProvider.value?.children || []).filter((model) =>
    model.label.toLowerCase().includes(modelSearch.value.trim().toLowerCase())
  )
)

// 标题只负责打开目录，搜索支持同名模型和当前服务商下的自定义名称。
function openChatPicker(event) {
  if (props.disabled || modelSaving.value) {
    event.preventDefault()
    return
  }
  if (!chatPicker.value.open) {
    providerId.value = settings.value.targetId
    modelSearch.value = ""
  }
}

function closeChatPicker(event) {
  if (!event.currentTarget.contains(event.relatedTarget))
    event.currentTarget.open = false
}

// 菜单打开时先收起菜单，菜单关闭时 Esc 交给快捷问答窗口。
function closeChatPickerOnEscape(event) {
  const picker = event.currentTarget
  if (!picker.open) return
  event.stopPropagation()
  event.preventDefault()
  picker.open = false
  picker.querySelector("summary")?.focus()
}

function chooseSearchedModel() {
  const query = modelSearch.value.trim()
  if (!activeProvider.value || !query) return
  const match = activeProvider.value.children.find(
    (model) => model.value.toLowerCase() === query.toLowerCase()
  )
  return selectModel(
    [activeProvider.value.value, match?.value || query],
    !match
  )
}

// 只保存当前目录中存在的来源和模型，防止选项失效后仍被提交。
async function selectModel(path, custom = false) {
  const [targetId, model] = path || []
  if (!model || modelSaving.value || props.disabled) return
  const group = modelGroups.value.find((item) => item.value === targetId)
  if (!group) return
  if (
    !group.children.some((item) => item.value === model) &&
    !(props.chatMenu && !props.compact && custom && targetId !== "local")
  )
    return
  if (model === settings.value.model && targetId === settings.value.targetId)
    return
  const patch =
    targetId === settings.value.targetId
      ? { model }
      : { targetId, model, protocol: "auto" }
  if (settings.value.reasoningEffort) patch.reasoningEffort = ""
  if (targetId === "local") {
    const installed = localModels.value.find((item) => item.id === model)
    if (!installed) return emit("error", "请先下载所选本地助手模型。")
    patch.protocol = "chat"
    patch.contextWindow = installed.contextWindow
  }
  // 先收起下拉，再锁定选择器，避免保存时下拉留在桌面浮窗上。
  cascader.value?.togglePopperVisible(false)
  if (chatPicker.value) chatPicker.value.open = false
  const version = selectionVersion
  modelSaving.value = true
  emit("saving", true)
  emit("error", "")
  try {
    if (custom) {
      await assistantApi.registerModel(targetId, model)
      if (disposed || version !== selectionVersion) return
      customModels.value = {
        ...customModels.value,
        [targetId]: [...(customModels.value[targetId] || []), model]
      }
    }
    if (props.persist)
      await settingsApi.saveSettings({
        agents: { assistant: patch }
      })
    // 保存期间其他窗口可能更新配置，只合并本次模型选择并保留较新的选择。
    if (!disposed && version === selectionVersion)
      emit("change", { ...settings.value, ...patch })
  } catch (error) {
    if (!disposed) emit("error", error.message || String(error))
  } finally {
    modelSaving.value = false
    if (!disposed) emit("saving", false)
  }
}
onBeforeUnmount(() => {
  disposed = true
})
</script>
<style scoped lang="less">
.assistant-chat-picker {
  position: relative;
  min-width: 0;
  .assistant-chat-trigger {
    display: flex;
    min-width: 0;
    height: 36px;
    align-items: center;
    gap: 7px;
    padding: 0 8px;
    border: 1px solid transparent;
    border-radius: 8px;
    color: var(--color-text);
    cursor: pointer;
    list-style: none;
    &::-webkit-details-marker {
      display: none;
    }
    &:hover {
      background: var(--color-panel-soft);
    }
    &[aria-disabled="true"] {
      opacity: 0.55;
      cursor: default;
    }
    .assistant-chat-model,
    .assistant-chat-provider-label {
      min-width: 0;
      overflow: hidden;
      text-overflow: ellipsis;
      white-space: nowrap;
    }
    .assistant-chat-provider-label {
      max-width: 120px;
      padding: 1px 7px;
      border-radius: 10px;
      background: var(--color-primary-soft);
      color: var(--color-text-muted);
      font-size: var(--font-size-xs);
    }
  }
  &[open] {
    .assistant-chat-trigger {
      border-color: var(--color-line-strong);
    }
  }
  .assistant-chat-menu {
    position: absolute;
    z-index: 12;
    top: calc(100% + 8px);
    left: 0;
    display: flex;
    width: min(520px, calc(100vw - var(--assistant-sidebar-width, 0px) - 34px));
    height: min(350px, calc(100vh - 100px));
    padding: 5px;
    border: 1px solid var(--color-line);
    border-radius: 12px;
    background: var(--color-panel);
    box-shadow: var(--shadow-panel);
    .assistant-chat-sources {
      width: 39%;
      flex: none;
      overflow: auto;
      padding: 0 5px 0 0;
      border-right: 1px solid var(--color-line);
    }
    .assistant-chat-model-column {
      display: flex;
      min-width: 0;
      flex: 1;
      flex-direction: column;
      gap: 4px;
      padding-left: 5px;
      .assistant-chat-search {
        width: 100%;
        padding: 6px 8px;
        border: 1px solid var(--color-line);
        border-radius: 6px;
        background: var(--color-panel-soft);
        color: var(--color-text);
        font: inherit;
        font-size: var(--font-size-sm);
      }
      .assistant-chat-model-results {
        flex: 1;
        overflow: auto;
        .assistant-chat-model-tag {
          flex: none;
          padding: 1px 5px;
          border-radius: 8px;
          background: var(--color-primary-soft);
          color: var(--color-text-muted);
          font-size: var(--font-size-xs);
        }
        .assistant-chat-empty {
          margin: 10px 8px;
          color: var(--color-text-muted);
          font-size: var(--font-size-xs);
        }
      }
    }
    .assistant-chat-option {
      display: flex;
      width: 100%;
      min-height: 33px;
      align-items: center;
      gap: 5px;
      padding: 4px 7px;
      border: 0;
      border-radius: 6px;
      background: transparent;
      color: var(--color-text);
      font: inherit;
      font-size: var(--font-size-sm);
      text-align: left;
      cursor: pointer;
      &:hover:not(:disabled),
      &[aria-pressed="true"] {
        background: var(--color-primary-soft);
      }
      &:disabled {
        opacity: 0.5;
        cursor: default;
      }
      .assistant-chat-option-label {
        min-width: 0;
        flex: 1;
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
      }
    }
  }
  &.assistant-chat-picker-compact {
    .assistant-chat-trigger {
      height: 28px;
      gap: 4px;
      padding: 0 6px;
      border-color: var(--color-line);
      font-size: var(--font-size-xs);
      .assistant-chat-provider-label {
        max-width: 48px;
        padding-inline: 4px;
      }
    }
    .assistant-chat-menu {
      top: calc(100% + 6px);
      right: 0;
      left: auto;
      width: min(352px, calc(100vw - 64px));
      height: 132px;
      .assistant-chat-model-column {
        .assistant-chat-search {
          padding: 3px 6px;
          font-size: var(--font-size-xs);
        }
      }
      .assistant-chat-option {
        min-height: 27px;
        font-size: var(--font-size-xs);
      }
    }
  }
}
.assistant-model-control {
  display: flex;
  align-items: center;
  min-width: 0;
  height: 36px;
  border: 1px solid var(--color-line);
  border-radius: 7px;
  background: var(--color-panel);
  .assistant-model-icon {
    flex: none;
    margin-left: 10px;
    color: var(--color-text-muted);
  }
  :deep(.assistant-model-field) {
    flex: 1;
    min-width: 0;
    .el-input {
      --el-input-height: 34px;
      --el-input-text-color: var(--color-text);
      font-size: var(--font-size-sm);
      .el-input__wrapper {
        padding-left: 8px;
        border: 0;
        border-radius: 7px;
        background: transparent;
        box-shadow: none;
        .el-input__inner {
          border: 0;
          outline: none;
          box-shadow: none;
        }
      }
    }
  }
  &.assistant-model-saved {
    :deep(.assistant-model-field) {
      .el-input {
        .el-input__wrapper {
          .el-input__inner::placeholder {
            color: var(--color-text);
          }
        }
      }
    }
  }
  &.assistant-model-compact {
    height: 28px;
    :deep(.assistant-model-field) {
      .el-input {
        --el-input-height: 26px;
        font-size: var(--font-size-xs);
        .el-input__wrapper {
          padding-right: 6px;
        }
      }
    }
    .assistant-model-icon {
      margin-left: 7px;
    }
  }
  &:focus-within {
    border-color: var(--color-primary);
  }
}
</style>

<style lang="less">
// 两列独立滚动，桌面浮窗的下拉高度跟随窗口预留空间。
.assistant-model-menu {
  --assistant-model-menu-height: 228px;
  --assistant-model-column-width: 196px;
  .el-cascader-panel {
    .el-cascader-menu {
      width: var(--assistant-model-column-width);
      min-width: 0;
      .el-cascader-menu__wrap {
        height: var(--assistant-model-menu-height);
      }
    }
  }
  &.assistant-model-compact-popper {
    --assistant-model-menu-height: 120px;
    --assistant-model-column-width: 176px;
    .el-cascader-panel {
      .el-cascader-menu {
        .el-cascader-menu__wrap {
          .el-cascader-node {
            height: 27px;
            line-height: 27px;
          }
        }
      }
    }
  }
}
</style>
