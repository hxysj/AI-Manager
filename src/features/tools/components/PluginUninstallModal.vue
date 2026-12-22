<template>
  <BaseModal class="plugin-uninstall-modal" @close="handleClose">
    <template #header>
      <div class="plugin-uninstall-header">
        <h2 class="plugin-uninstall-title">确认删除插件</h2>
        <button
          class="plugin-uninstall-close-btn"
          type="button"
          aria-label="关闭确认弹窗"
          :disabled="pending"
          @click="handleClose"
        >
          <X :size="18" aria-hidden="true" />
        </button>
      </div>
    </template>
    <div class="plugin-uninstall-body">
      <p class="plugin-uninstall-desc">
        确定要删除插件「{{
          pluginName
        }}」吗？删除后将一并移除该插件的本地安装包和私有存储数据，且无法恢复。
      </p>
    </div>
    <div class="plugin-uninstall-footer">
      <button
        class="plugin-uninstall-btn"
        type="button"
        :disabled="pending"
        @click="handleClose"
      >
        <span>取消</span>
      </button>
      <button
        class="plugin-uninstall-btn plugin-uninstall-btn-danger"
        type="button"
        :disabled="pending"
        @click="emit('confirm')"
      >
        <Trash2 :size="15" />
        <span>确认删除</span>
      </button>
    </div>
  </BaseModal>
</template>

<script setup>
import { Trash2, X } from "lucide-vue-next"
import BaseModal from "@/components/BaseModal.vue"

const props = defineProps({
  pluginName: {
    type: String,
    required: true
  },
  pending: {
    type: Boolean,
    default: false
  }
})

const emit = defineEmits(["close", "confirm"])

// 删除执行中禁止通过遮罩或关闭按钮中途关闭弹窗。
function handleClose() {
  if (props.pending) return
  emit("close")
}
</script>

<style scoped lang="less">
.plugin-uninstall-modal {
  :deep(.base-modal__panel) {
    width: min(440px, calc(100vw - 48px));
  }

  :deep(.base-modal__header) {
    padding: 16px 20px 12px;
    border-bottom: 1px solid var(--color-line);
  }

  :deep(.base-modal__content) {
    padding: 0;
  }

  .plugin-uninstall-header {
    display: flex;
    width: 100%;
    align-items: center;
    justify-content: space-between;
    gap: 12px;

    .plugin-uninstall-title {
      margin: 0;
      color: var(--color-text);
      font-size: var(--font-size-lg);
    }

    .plugin-uninstall-close-btn {
      display: inline-flex;
      width: 34px;
      height: 34px;
      flex: none;
      align-items: center;
      justify-content: center;
      padding: 0;
      border: 1px solid var(--color-line-strong);
      border-radius: 8px;
      background: var(--color-panel);
      color: var(--color-text-muted);
      cursor: pointer;
      transition:
        border-color 0.15s ease,
        background-color 0.15s ease,
        color 0.15s ease;

      &:hover:not(:disabled) {
        border-color: var(--color-primary);
        background: var(--color-primary-soft);
        color: var(--color-primary);
      }

      &:disabled {
        cursor: not-allowed;
        opacity: 0.5;
      }
    }
  }

  .plugin-uninstall-body {
    padding: 18px 20px;

    .plugin-uninstall-desc {
      margin: 0;
      color: var(--color-text-muted);
      font-size: var(--font-size-sm);
      line-height: 1.65;
    }
  }

  .plugin-uninstall-footer {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 8px;
    padding: 12px 20px 16px;
    border-top: 1px solid var(--color-line);
    background: var(--color-panel);

    .plugin-uninstall-btn {
      display: inline-flex;
      height: 34px;
      align-items: center;
      justify-content: center;
      gap: 6px;
      padding: 0 14px;
      border: 1px solid var(--color-line-strong);
      border-radius: 8px;
      background: var(--color-panel);
      color: var(--color-text);
      font-size: var(--font-size-sm);
      cursor: pointer;
      transition:
        border-color 0.15s ease,
        background-color 0.15s ease,
        color 0.15s ease,
        opacity 0.15s ease;

      &:hover:not(:disabled) {
        border-color: var(--color-primary);
        background: var(--color-primary-soft);
        color: var(--color-primary);
      }

      &:disabled {
        cursor: not-allowed;
        opacity: 0.5;
      }
    }

    .plugin-uninstall-btn-danger {
      border-color: var(--color-danger);
      background: var(--color-danger);
      color: #ffffff;

      &:hover:not(:disabled) {
        border-color: var(--color-danger);
        background: var(--color-danger);
        color: #ffffff;
        opacity: 0.92;
      }
    }
  }
}
</style>
