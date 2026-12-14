<template>
  <div class="qianwen-mode-switches" role="group" aria-label="千问网页模式">
    <button
      v-if="thinkingSupported"
      type="button"
      class="workspace-btn small mode-toggle"
      role="switch"
      :aria-checked="Boolean(settings.thinkingResearch)"
      :disabled="disabled"
      title="发送时同步切换千问思考研究"
      @click="change('thinkingResearch', !settings.thinkingResearch)"
    >
      思考研究
    </button>
    <ElDropdown
      class="qianwen-model-dropdown"
      trigger="click"
      placement="bottom-start"
      :teleported="true"
      :append-to="appendTo"
      :disabled="disabled"
      @command="change('model', $event)"
    >
      <button
        type="button"
        class="workspace-btn small model-trigger"
        aria-label="千问模型"
        :disabled="disabled"
      >
        <span>{{ settings.model }}</span>
        <ChevronDown :size="12" aria-hidden="true" />
      </button>
      <template #dropdown>
        <ElDropdownMenu class="qianwen-model-menu">
          <ElDropdownItem
            v-for="model in models"
            :key="model"
            :command="model"
            :class="{ 'model-option-selected': settings.model === model }"
          >
            {{ model }}
          </ElDropdownItem>
        </ElDropdownMenu>
      </template>
    </ElDropdown>
  </div>
</template>

<script setup>
import { computed } from "vue"
import { ChevronDown } from "lucide-vue-next"
import { ElDropdown, ElDropdownItem, ElDropdownMenu } from "element-plus"
import "element-plus/es/components/dropdown/style/css"

const props = defineProps({
  settings: { type: Object, required: true },
  disabled: Boolean,
  appendTo: { type: [String, Object], default: undefined }
})
const emit = defineEmits(["change"])

const models = ["Qwen-快速", "Qwen3.7-Max"]
// 实测：Qwen3.7-Max 的「思考研究」按钮点击无效（aria-pressed 恒为 false），
// 即该模型不支持深度思考。此时直接隐藏开关，而不是给一个按不动的禁用按钮。
const thinkingModels = ["Qwen-快速"]
const thinkingSupported = computed(() =>
  thinkingModels.includes(props.settings.model)
)

function change(key, value) {
  emit("change", { key, value })
}
</script>

<style scoped lang="less">
.qianwen-mode-switches {
  display: flex;
  flex: none;
  flex-wrap: nowrap;
  align-items: center;
  gap: 3px;
  width: max-content;
  white-space: nowrap;

  .qianwen-setting {
    display: inline-flex;
    flex: none;
    align-items: center;
    gap: 3px;
    min-width: 0;
    color: var(--text-muted);
    font-size: 11px;
    white-space: nowrap;
  }

  .qianwen-model-dropdown {
    display: inline-flex;
    flex: none;
  }

  .model-trigger.workspace-btn.small {
    display: inline-flex;
    width: 96px;
    min-width: 0;
    max-width: 96px;
    height: var(--workspace-control-height);
    align-items: center;
    justify-content: space-between;
    gap: 4px;
    padding: 0 5px;
    color: var(--text);
    background: var(--surface);
    font-size: 11px;

    span {
      overflow: hidden;
      text-overflow: ellipsis;
      white-space: nowrap;
    }
  }

  .mode-toggle.workspace-btn.small {
    height: var(--workspace-control-height);
    justify-content: center;
    padding-inline: 5px;
    padding-block: 0;
    font-size: 11px;
    line-height: 1;
    cursor: pointer;
    transition:
      background-color 140ms ease,
      border-color 140ms ease,
      color 140ms ease,
      box-shadow 140ms ease,
      transform 100ms ease;

    &[aria-checked="true"] {
      border-color: var(--blue-border);
      background: var(--blue-soft);
      color: var(--blue);
    }

    &:hover:not(:disabled) {
      border-color: var(--blue);
      background: var(--blue-soft);
      color: var(--blue);
      box-shadow: 0 1px 3px color-mix(in srgb, var(--blue) 18%, transparent);
    }

    &[aria-checked="true"]:hover:not(:disabled) {
      background: color-mix(in srgb, var(--blue) 14%, var(--surface));
    }

    &:active:not(:disabled) {
      transform: translateY(1px) scale(0.96);
      box-shadow: none;
    }

    &:disabled {
      cursor: not-allowed;
    }

    @media (prefers-reduced-motion: reduce) {
      transition: none;

      &:active:not(:disabled) {
        transform: none;
      }
    }
  }
}

:global(.qianwen-model-menu .el-dropdown-menu__item) {
  min-width: 112px;
  font-size: 12px;
}

:global(.qianwen-model-menu .model-option-selected) {
  color: var(--blue);
  background: var(--blue-soft);
}
</style>
