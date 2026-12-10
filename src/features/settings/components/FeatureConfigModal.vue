<template>
  <BaseModal
    class="feature-config-modal"
    role="dialog"
    aria-modal="true"
    :aria-label="title"
    @close="$emit('close')"
  >
    <template #header>
      <div class="config-header">
        <div class="config-heading">
          <div class="config-icon"><Settings :size="18" /></div>
          <div>
            <h3>{{ title }}</h3>
            <p>{{ description }}</p>
          </div>
        </div>
        <button
          class="config-close"
          type="button"
          aria-label="关闭"
          @click="$emit('close')"
        >
          <X :size="18" />
        </button>
      </div>
    </template>
    <div class="config-body">
      <slot />
    </div>
  </BaseModal>
</template>

<script setup>
import { Settings, X } from "lucide-vue-next"
import BaseModal from "@/components/BaseModal.vue"

defineProps({
  title: { type: String, required: true },
  description: { type: String, required: true }
})
defineEmits(["close"])
</script>

<style scoped lang="less">
.feature-config-modal {
  :deep(.base-modal__panel) {
    width: 600px;
    max-width: calc(100vw - 32px);
    border-radius: 12px;
  }

  :deep(.base-modal__header) {
    padding: 0;
  }

  :deep(.base-modal__content) {
    padding: 0;
  }

  .config-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    width: 100%;
    padding: 16px 22px 14px;
    border-bottom: 1px solid var(--color-line);

    .config-heading {
      display: flex;
      align-items: center;
      gap: 12px;

      .config-icon {
        display: grid;
        place-items: center;
        flex: none;
        width: 36px;
        height: 36px;
        border-radius: 8px;
        background: #eff6ff;
        color: #2563eb;
      }

      h3 {
        margin: 0;
        font-size: 16px;
        color: var(--color-text);
      }

      p {
        margin: 2px 0 0;
        font-size: 12.5px;
        color: var(--color-text-muted);
      }
    }

    .config-close {
      display: grid;
      place-items: center;
      flex: none;
      width: 30px;
      height: 30px;
      border: none;
      border-radius: 6px;
      background: transparent;
      color: var(--color-text-muted);
      cursor: pointer;

      &:hover {
        background: var(--color-panel-soft);
        color: var(--color-text);
      }
    }
  }

  .config-body {
    min-height: 0;
    max-height: calc(88vh - 70px);
    overflow: auto;
    padding: 16px 22px 18px;
    scrollbar-width: thin;
    scrollbar-color: var(--color-line) transparent;

    :deep(.el-select) {
      width: 100%;
      --el-select-input-focus-border-color: #2563eb;
      --el-input-focus-border-color: #2563eb;

      .el-select__wrapper {
        min-height: 36px;
        border-radius: 7px;
        background: var(--color-panel);
        box-shadow: 0 0 0 1px var(--color-line) inset;

        &:hover {
          box-shadow: 0 0 0 1px var(--color-line-strong) inset;
        }

        &.is-focused {
          box-shadow: 0 0 0 1.5px #2563eb inset;
        }

        .el-select__placeholder {
          color: var(--color-text-muted);
          font-size: 13px;
        }

        .el-select__selected-item {
          color: var(--color-text);
          font-size: 13px;
        }
      }
    }
  }
}
</style>

<!-- 下拉弹出层挂载到 body，用专属类名限定美化样式 -->
<style lang="less">
.feature-config-select-popper.el-popper {
  border-radius: 10px !important;
  border: 1px solid var(--color-line) !important;
  background: var(--color-panel) !important;
  box-shadow:
    0 10px 25px -5px rgba(0, 0, 0, 0.15),
    0 8px 10px -6px rgba(0, 0, 0, 0.1) !important;
  --el-bg-color-overlay: var(--color-panel);
  --el-border-color-light: var(--color-line);
  --el-text-color-regular: var(--color-text);
  --el-text-color-primary: var(--color-text);
  --el-text-color-placeholder: var(--color-text-muted);

  .el-popper__arrow {
    display: none;
  }

  .el-select-dropdown {
    padding: 4px 0;
  }

  .el-select-group__wrap:not(:last-child) {
    border-bottom: 1px solid var(--color-line);
    padding-bottom: 4px;
    margin-bottom: 4px;
  }

  .el-select-group__title {
    padding: 8px 14px 4px;
    font-size: 11px;
    font-weight: 600;
    color: var(--color-text-muted);
    letter-spacing: 0.05em;
  }

  .el-select-dropdown__item {
    height: 34px;
    line-height: 34px;
    margin: 2px 6px;
    padding: 0 12px;
    border-radius: 6px;
    font-size: 13px;
    color: var(--color-text);
    transition:
      background-color 0.12s ease,
      color 0.12s ease;

    &.is-hovering:not(.is-disabled):not(.is-selected) {
      background: var(--color-panel-soft);
      color: var(--color-text);
    }

    &.is-selected {
      background: #eff6ff;
      color: #2563eb;
      font-weight: 600;
    }

    &.is-disabled {
      opacity: 0.45;
      cursor: not-allowed;
    }
  }

  .el-select-dropdown__empty {
    padding: 16px;
    color: var(--color-text-muted);
    font-size: 13px;
  }
}

html[data-theme="dark"] .feature-config-select-popper.el-popper {
  .el-select-dropdown__item.is-selected {
    background: rgba(37, 99, 235, 0.2);
    color: #60a5fa;
  }
}
</style>
