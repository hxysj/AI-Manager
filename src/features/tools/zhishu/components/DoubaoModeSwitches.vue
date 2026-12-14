<template>
  <div class="doubao-mode-switches" role="radiogroup" aria-label="豆包网页模式">
    <ElDropdown
      class="doubao-mode-dropdown"
      trigger="click"
      placement="bottom-start"
      :teleported="true"
      :append-to="appendTo"
      :disabled="disabled"
      @command="$emit('select', $event)"
    >
      <button
        type="button"
        class="workspace-btn small mode-trigger"
        aria-label="豆包网页模式"
        :disabled="disabled"
      >
        <span>{{ modeLabel }}</span>
        <ChevronDown :size="12" aria-hidden="true" />
      </button>
      <template #dropdown>
        <ElDropdownMenu class="doubao-mode-menu">
          <ElDropdownItem
            v-for="[value, label] in modes"
            :key="value"
            :command="value"
            :class="{ 'mode-option-selected': mode === value }"
          >
            {{ label }}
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
  mode: { type: String, required: true },
  disabled: Boolean,
  appendTo: { type: [String, Object], default: undefined }
})
defineEmits(["select"])

const modes = [
  ["quick", "快速"],
  ["expert", "专家"]
]
const modeLabel = computed(
  () => modes.find(([value]) => value === props.mode)?.[1] || "快速"
)
</script>

<style scoped lang="less">
.doubao-mode-switches {
  display: flex;
  flex: none;
  align-items: center;

  .mode-trigger.workspace-btn.small {
    display: inline-flex;
    width: 58px;
    min-width: 0;
    height: var(--workspace-control-height);
    align-items: center;
    justify-content: center;
    gap: 4px;
    padding-block: 0;
    padding-inline: 5px;
    font-size: 11px;
    line-height: 1;

    span {
      overflow: hidden;
      text-overflow: ellipsis;
      white-space: nowrap;
    }
  }
}

:global(.doubao-mode-menu .el-dropdown-menu__item) {
  min-width: 72px;
  font-size: 12px;
}

:global(.doubao-mode-menu .mode-option-selected) {
  color: var(--blue);
  background: var(--blue-soft);
}
</style>
