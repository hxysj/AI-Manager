<template>
  <button
    class="sumikko-tools-card"
    type="button"
    :title="`${current.label}：点击换一位角落小伙伴`"
    @click="nextCharacter"
  >
    <span class="sumikko-tools-card-avatar" aria-hidden="true">
      <SumikkoCharacter :name="current.id" :size="38" />
    </span>
    <span class="sumikko-tools-card-main">
      <span class="sumikko-tools-card-head">
        <span data-emphasis class="sumikko-tools-card-name">角落小站</span>
        <span class="sumikko-tools-card-meta">{{ current.label }}</span>
      </span>
      <span class="sumikko-tools-card-desc">{{ current.motto }}</span>
    </span>
  </button>
</template>

<script setup>
import { computed, ref } from "vue"
import SumikkoCharacter, {
  SUMIKKO_CHARACTERS
} from "@/components/SumikkoCharacter.vue"

const activeIndex = ref(0)

const current = computed(
  () => SUMIKKO_CHARACTERS[activeIndex.value % SUMIKKO_CHARACTERS.length]
)

function nextCharacter() {
  activeIndex.value = (activeIndex.value + 1) % SUMIKKO_CHARACTERS.length
}
</script>

<style scoped lang="less">
.sumikko-tools-card {
  display: flex;
  width: 100%;
  min-height: 112px;
  align-items: flex-start;
  gap: 18px;
  padding: 22px 24px;
  border: 1px dashed var(--color-line-strong);
  border-radius: 16px;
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

  .sumikko-tools-card-avatar {
    display: flex;
    width: 48px;
    height: 48px;
    flex: none;
    align-items: center;
    justify-content: center;
    border: 1px solid var(--color-line);
    border-radius: 14px;
    background: var(--color-panel);
  }

  .sumikko-tools-card-main {
    display: flex;
    min-width: 0;
    flex: 1;
    flex-direction: column;
    gap: 8px;

    .sumikko-tools-card-head {
      display: flex;
      align-items: center;
      justify-content: space-between;
      gap: 10px;

      .sumikko-tools-card-name {
        color: var(--color-text);
        font-size: var(--font-size-lg);
        line-height: 1.3;
      }

      .sumikko-tools-card-meta {
        flex: none;
        padding: 3px 10px;
        border-radius: 999px;
        background: var(--color-primary-soft);
        color: var(--color-primary);
        font-size: var(--font-size-xs);
        line-height: 1.3;
      }
    }

    .sumikko-tools-card-desc {
      color: var(--color-text-muted);
      font-size: var(--font-size-sm);
      line-height: 1.55;
    }
  }
}
</style>
