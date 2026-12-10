<template>
  <div
    class="deepseek-mode-switches"
    role="group"
    aria-label="DeepSeek 网页模式"
  >
    <button
      v-for="[key, label] in switches"
      :key="key"
      type="button"
      class="workspace-btn small mode-toggle"
      :role="typeof modes?.[key] === 'boolean' ? 'switch' : undefined"
      :aria-checked="modes?.[key]"
      :title="
        typeof modes?.[key] === 'boolean'
          ? undefined
          : label + '状态待检测，点击后读取并切换'
      "
      :disabled="disabled"
      @click="$emit('toggle', key)"
    >
      {{ label }}
    </button>
  </div>
</template>

<script setup>
defineProps({
  modes: { type: Object, default: null },
  disabled: Boolean
})
defineEmits(["toggle"])

// 两个入口共用开关名称和网页模式键。
const switches = [
  ["deepThinking", "深度思考"],
  ["smartSearch", "智能搜索"]
]
</script>

<style scoped lang="less">
.deepseek-mode-switches {
  display: flex;
  flex: none;
  align-items: center;
  gap: 5px;

  .mode-toggle.workspace-btn.small {
    height: var(--workspace-control-height);
    justify-content: center;
    padding-block: 0;
    font-size: 13px;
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
</style>
