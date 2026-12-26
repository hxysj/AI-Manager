<template>
  <button
    :class="['theme-page-chip', variant ? `theme-page-chip-${variant}` : '']"
    type="button"
    :title="`${current.label}：${current.motto}（点击切换）`"
    @click="nextItem"
  >
    <ThemeSprite :name="current.id" :size="20" />
    <span class="theme-page-chip-name">{{ current.label }}</span>
    <span class="theme-page-chip-note">{{ noteText }}</span>
  </button>
</template>

<script setup>
import { computed, ref, watch } from "vue"
import ThemeSprite from "@/components/ThemeSprite.vue"

const props = defineProps({
  items: {
    type: Array,
    required: true
  },
  initialId: {
    type: String,
    default: ""
  },
  note: {
    type: String,
    default: ""
  },
  variant: {
    type: String,
    default: ""
  }
})

const activeIndex = ref(0)
const manuallySwitched = ref(false)

function syncFromProp(id) {
  const idx = props.items.findIndex((item) => item.id === id)
  activeIndex.value = idx >= 0 ? idx : 0
  manuallySwitched.value = false
}

watch(() => props.initialId, syncFromProp, { immediate: true })

const current = computed(
  () => props.items[activeIndex.value % props.items.length] || props.items[0]
)

const noteText = computed(() =>
  !manuallySwitched.value && props.note ? props.note : current.value.motto
)

function nextItem() {
  if (!props.items.length) return
  activeIndex.value = (activeIndex.value + 1) % props.items.length
  manuallySwitched.value = true
}
</script>

<style scoped lang="less">
.theme-page-chip {
  display: inline-flex;
  max-width: 260px;
  flex: none;
  align-items: center;
  gap: 6px;
  height: 30px;
  padding: 0 10px 0 6px;
  border: 1px dashed var(--color-line-strong);
  border-radius: 999px;
  background: var(--color-panel-soft);
  color: var(--color-text-muted);
  cursor: pointer;
  font-size: var(--font-size-xs);
  line-height: 1;
  transition:
    border-color 0.16s ease,
    background-color 0.16s ease,
    transform 0.16s ease;

  &:hover {
    border-color: var(--color-primary);
    background: var(--color-panel);
    transform: translateY(-1px);
  }

  .theme-page-chip-name,
  .theme-page-chip-note {
    font-family:
      "Microsoft YaHei UI", "Microsoft YaHei", "PingFang SC", "Noto Sans SC",
      sans-serif;
    line-height: 1.2;
    text-box: trim-both cap alphabetic;
  }

  .theme-page-chip-name {
    flex: none;
    color: var(--color-primary);
  }

  .theme-page-chip-note {
    min-width: 0;
    overflow: hidden;
    color: var(--color-text-muted);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
}

.theme-page-chip-pixel {
  border-style: solid;
  border-width: 2px;
  border-radius: 4px;
  box-shadow: 2px 2px 0 rgba(7, 8, 18, 0.55);
}

.theme-page-chip-ink {
  border-style: solid;
  border-radius: 6px;
}
</style>
