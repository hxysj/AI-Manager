<template>
  <button
    class="sumikko-page-chip"
    type="button"
    :title="`${current.label}：${current.motto}（点击换一位小伙伴）`"
    @click="nextCharacter"
  >
    <SumikkoCharacter :name="current.id" :size="22" />
    <span class="sumikko-page-chip-name">{{ current.label }}</span>
    <span class="sumikko-page-chip-note">{{ noteText }}</span>
  </button>
</template>

<script setup>
import { computed, ref, watch } from "vue"
import SumikkoCharacter, {
  SUMIKKO_CHARACTERS
} from "@/components/SumikkoCharacter.vue"

const props = defineProps({
  character: {
    type: String,
    default: "shirokuma"
  },
  note: {
    type: String,
    default: ""
  }
})

const activeIndex = ref(0)
const manuallySwitched = ref(false)

function syncFromProp(id) {
  const idx = SUMIKKO_CHARACTERS.findIndex((item) => item.id === id)
  activeIndex.value = idx >= 0 ? idx : 0
  manuallySwitched.value = false
}

watch(() => props.character, syncFromProp, { immediate: true })

const current = computed(
  () => SUMIKKO_CHARACTERS[activeIndex.value % SUMIKKO_CHARACTERS.length]
)

const noteText = computed(() =>
  !manuallySwitched.value && props.note ? props.note : current.value.motto
)

function nextCharacter() {
  activeIndex.value = (activeIndex.value + 1) % SUMIKKO_CHARACTERS.length
  manuallySwitched.value = true
}
</script>

<style scoped lang="less">
.sumikko-page-chip {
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

  .sumikko-page-chip-name,
  .sumikko-page-chip-note {
    // 全局字体以 Bahnschrift 打头，中文回退字形基线偏高；显式指定中文字体并裁剪行盒，与左侧图标同轴居中。
    font-family:
      "Microsoft YaHei UI", "Microsoft YaHei", "PingFang SC", "Noto Sans SC",
      sans-serif;
    line-height: 1.2;
    text-box: trim-both cap alphabetic;
  }

  .sumikko-page-chip-name {
    flex: none;
    color: var(--color-primary);
  }

  .sumikko-page-chip-note {
    min-width: 0;
    overflow: hidden;
    color: var(--color-text-muted);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
}
</style>
