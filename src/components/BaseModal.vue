<template>
  <div class="base-modal">
    <div class="base-modal__backdrop" @click="$emit('close')"></div>
    <div class="base-modal-frame">
      <ThemeSlot name="edge.modal" />
      <section
        class="base-modal__panel"
        :style="width ? { width, maxWidth: '100%' } : undefined"
      >
        <header v-if="$slots.header || title" class="base-modal__header">
          <slot name="header">
            <div>
              <h2>{{ title }}</h2>
              <p v-if="description">{{ description }}</p>
            </div>
            <button
              class="base-modal__close"
              type="button"
              @click="$emit('close')"
            >
              ×
            </button>
          </slot>
        </header>
        <div class="base-modal__content">
          <slot></slot>
        </div>
      </section>
    </div>
  </div>
</template>

<script setup>
import ThemeSlot from "@/components/ThemeSlot.vue"
defineProps({
  title: {
    type: String,
    default: ""
  },
  description: {
    type: String,
    default: ""
  },
  width: {
    type: String,
    default: ""
  }
})

defineEmits(["close"])
</script>

<style scoped lang="less">
.base-modal {
  position: fixed;
  inset: 0;
  z-index: 40;
  display: grid;
  place-items: center;
  padding: 24px;

  &__backdrop {
    position: absolute;
    inset: 0;
    background: rgba(15, 23, 42, 0.24);
  }

  .base-modal-frame {
    position: relative;
    display: flex;
    justify-content: center;
    max-width: 100%;
    max-height: calc(100vh - 48px);
  }

  &__panel {
    position: relative;
    width: 1000px;
    max-height: calc(100vh - 48px);
    display: flex;
    flex-direction: column;
    overflow: hidden;
    border: 1px solid var(--color-line);
    border-radius: 8px;
    background: var(--color-panel);
    box-shadow: var(--shadow-panel);
  }

  &__header {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 16px;
    padding: 22px 24px 10px;
  }

  &__header h2 {
    margin: 0;
    font-size: var(--font-size-xl);
  }

  &__header p {
    margin: 6px 0 0;
    color: var(--color-text-muted);
    font-size: var(--font-size-base);
  }

  &__close {
    display: grid;
    width: 36px;
    height: 36px;
    place-items: center;
    border: 1px solid var(--color-line);
    border-radius: 8px;
    background: var(--color-panel);
    color: var(--color-text-muted);
    cursor: pointer;
    font-size: var(--font-size-xl);
    line-height: 1;
  }

  &__content {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-height: 0;
    overflow: hidden;
    padding: 0 24px 24px;
  }
}
</style>
