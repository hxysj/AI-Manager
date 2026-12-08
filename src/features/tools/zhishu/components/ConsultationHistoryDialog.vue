<template>
  <ElDialog
    v-model="open"
    title="策问历史"
    class="zhishu-history-dialog"
    width="min(560px, calc(100vw - 24px))"
    append-to-body
    align-center
    destroy-on-close
  >
    <p v-if="error" class="history-error" role="alert">
      {{ error }}
    </p>
    <ConsultationHistory
      :records="records"
      :active-id="activeId"
      :disabled="disabled"
      @select="$emit('select', $event)"
      @delete="$emit('delete', $event)"
    />
  </ElDialog>
</template>

<script setup>
import { ElDialog } from "element-plus"
import "element-plus/es/components/dialog/style/css"
import ConsultationHistory from "./ConsultationHistory.vue"

const open = defineModel({ type: Boolean, required: true })
defineProps({
  records: { type: Array, required: true },
  activeId: { type: String, required: true },
  error: { type: String, default: "" },
  disabled: Boolean
})
defineEmits(["select", "delete"])
</script>

<style lang="less">
.zhishu-history-dialog.el-dialog {
  .el-dialog__body {
    max-height: 64dvh;
    overflow: auto;

    .history-error {
      margin: 0 0 8px;
      color: var(--color-danger);
    }
  }
}
</style>
