<template>
  <button
    :class="['theme-tools-card', variant ? `theme-tools-card-${variant}` : '']"
    type="button"
    :title="`${current.label}：点击切换`"
    @click="nextItem"
  >
    <span class="theme-tools-card-avatar" aria-hidden="true">
      <ThemeSprite :name="current.id" :size="36" />
    </span>
    <span class="theme-tools-card-main">
      <span class="theme-tools-card-head">
        <span data-emphasis class="theme-tools-card-name">{{ title }}</span>
        <span class="theme-tools-card-meta">{{ current.label }}</span>
      </span>
      <span class="theme-tools-card-desc">{{ current.motto }}</span>
    </span>
  </button>
</template>

<script setup>
import { computed, ref } from "vue"
import ThemeSprite from "@/components/ThemeSprite.vue"

const props = defineProps({
  title: {
    type: String,
    required: true
  },
  items: {
    type: Array,
    required: true
  },
  variant: {
    type: String,
    default: ""
  }
})

const activeIndex = ref(0)

const current = computed(
  () => props.items[activeIndex.value % props.items.length] || props.items[0]
)

function nextItem() {
  if (!props.items.length) return
  activeIndex.value = (activeIndex.value + 1) % props.items.length
}
</script>

<style scoped lang="less">
.theme-tools-card {
  display: flex;
  width: 100%;
  min-height: 112px;
  align-items: flex-start;
  gap: 18px;
  padding: 22px 24px;
  border: 1px dashed var(--color-line-strong);
  border-radius: 14px;
  background: linear-gradient(
    135deg,
    var(--color-panel) 0%,
    var(--color-panel-soft) 100%
  );
  color: var(--color-text);
  cursor: pointer;
  text-align: left;
  transition:
    border-color 0.2s ease,
    box-shadow 0.2s ease,
    transform 0.2s ease;

  &:hover {
    border-color: var(--color-primary);
    box-shadow: var(--shadow-panel);
    transform: translateY(-2px);
  }

  .theme-tools-card-avatar {
    display: flex;
    width: 48px;
    height: 48px;
    flex: none;
    align-items: center;
    justify-content: center;
    border: 1px solid var(--color-line);
    border-radius: 12px;
    background: var(--color-panel);
  }

  .theme-tools-card-main {
    display: flex;
    min-width: 0;
    flex: 1;
    flex-direction: column;
    gap: 8px;

    .theme-tools-card-head {
      display: flex;
      align-items: center;
      justify-content: space-between;
      gap: 10px;

      .theme-tools-card-name {
        color: var(--color-text);
        font-size: var(--font-size-lg);
        line-height: 1.3;
      }

      .theme-tools-card-meta {
        flex: none;
        padding: 3px 10px;
        border-radius: 999px;
        background: var(--color-primary-soft);
        color: var(--color-primary);
        font-size: var(--font-size-xs);
        line-height: 1.3;
      }
    }

    .theme-tools-card-desc {
      color: var(--color-text-muted);
      font-size: var(--font-size-sm);
      line-height: 1.55;
    }
  }
}

.theme-tools-card-pixel {
  border-style: solid;
  border-width: 2px;
  border-radius: 4px;
  box-shadow: 3px 3px 0 rgba(7, 8, 18, 0.55);

  .theme-tools-card-avatar {
    border-radius: 4px;
  }

  .theme-tools-card-main {
    .theme-tools-card-head {
      .theme-tools-card-meta {
        border-radius: 4px;
      }
    }
  }
}

.theme-tools-card-ink {
  border-style: solid;
  border-radius: 10px;
}
</style>
