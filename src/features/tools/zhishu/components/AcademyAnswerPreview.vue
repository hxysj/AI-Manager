<template>
  <div class="answer-preview" :class="{ collapsed }">
    <div ref="preview" class="answer-preview-window">
      <MarkdownContent :text="text" disable-external-content />
    </div>
    <button
      v-if="collapsed"
      class="btn small"
      type="button"
      @click="$emit('open-details')"
    >
      查看本轮详情
    </button>
  </div>
</template>

<script setup>
import { ref, watch } from "vue"
import MarkdownContent from "@/components/MarkdownContent.vue"

defineProps({ text: { type: String, required: true } })
defineEmits(["open-details"])

const preview = ref(null)
const collapsed = ref(false)

watch(
  preview,
  (element, _, onCleanup) => {
    if (!element) return
    // 正文流式更新和列宽变化都可能改变预览区是否溢出。
    const measure = () => {
      collapsed.value = element.scrollHeight > element.clientHeight + 1
    }
    const observer = new ResizeObserver(measure)
    observer.observe(element)
    observer.observe(element.firstElementChild)
    measure()
    onCleanup(() => observer.disconnect())
  },
  { flush: "post" }
)
</script>

<style scoped lang="less">
.answer-preview {
  padding: 11px 13px;
  font-size: 15px;
  color: var(--ink);
  overflow-wrap: anywhere;
  .answer-preview-window {
    max-height: 230px;
    overflow: hidden;
    :deep(thead) {
      background: var(--surface-3);
    }
    :deep(tbody tr:nth-child(even)) {
      background: var(--color-panel-soft);
    }
    :deep(pre code) {
      font-family: Consolas, "Cascadia Code", monospace;
      line-height: 1.55;
    }
  }
  &.collapsed {
    .answer-preview-window {
      mask-image: linear-gradient(#000 calc(100% - 28px), transparent);
    }
    .btn {
      align-self: flex-start;
      margin-top: 6px;
    }
  }
}
</style>
