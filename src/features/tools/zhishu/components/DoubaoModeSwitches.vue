<template>
  <div class="doubao-mode-switches" role="radiogroup" aria-label="豆包网页模式">
    <button
      v-for="[value, label] in modes"
      :key="value"
      type="button"
      class="workspace-btn small mode-toggle"
      role="radio"
      :aria-checked="mode === value"
      :title="label + '，发送时应用到豆包网页'"
      :disabled="disabled"
      @click="$emit('select', value)"
    >
      {{ label }}
    </button>
  </div>
</template>

<script setup>
defineProps({
  mode: { type: String, required: true },
  disabled: Boolean
})
defineEmits(["select"])

const modes = [
  ["quick", "快速"],
  ["expert", "专家"]
]
</script>

<style scoped lang="less">
.doubao-mode-switches {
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
