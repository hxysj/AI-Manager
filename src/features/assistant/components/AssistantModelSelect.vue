<template>
  <div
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
import { Box } from "lucide-vue-next"
import { ElCascader } from "element-plus"
import "element-plus/es/components/cascader/style/css"
import { settingsApi } from "@/api"
import { useAssistantLocalModels } from "@/features/assistant/local-models"
const props = defineProps({
  settings: { type: Object, required: true },
  providers: { type: Array, default: () => [] },
  codexAccounts: { type: Array, default: () => [] },
  runtimeModels: { type: Array, default: () => [] },
  compact: Boolean,
  persist: { type: Boolean, default: true },
  disabled: Boolean
})
const emit = defineEmits(["change", "saving", "error", "menu-change"])
const settings = computed(() => props.settings)
const cascader = ref(null)
const modelSaving = ref(false)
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
    const children = [...new Set(names.filter(Boolean))].map((model) => ({
      value: model,
      label: model
    }))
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

// 只保存当前目录中存在的来源和模型，防止选项失效后仍被提交。
async function selectModel(path) {
  const [targetId, model] = path || []
  if (!model || modelSaving.value || props.disabled) return
  const group = modelGroups.value.find((item) => item.value === targetId)
  if (!group?.children.some((item) => item.value === model)) return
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
  const version = selectionVersion
  modelSaving.value = true
  emit("saving", true)
  emit("error", "")
  try {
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
