<template>
  <svg class="scholar-portrait" viewBox="0 0 100 106" aria-hidden="true">
    <image
      v-if="provider === 'kimi'"
      :href="kimiIcon"
      x="10"
      y="13"
      width="80"
      height="80"
    />
    <image
      v-else-if="provider === 'qianwen'"
      :href="qianwenIcon"
      x="10"
      y="13"
      width="80"
      height="80"
    />
    <use v-else :href="`${portraits}#${provider}`" />
  </svg>
</template>

<script setup>
import kimiIcon from "@/assets/ai-icons/kimi.svg"
import qianwenIcon from "../assets/site-icons/qianwen.png"
import portraits from "@/assets/zhishu/scholar-art.svg"

defineProps({ provider: { type: String, required: true } })
</script>

<style scoped lang="less">
.scholar-portrait {
  &.academy-portrait {
    display: block;
    width: 25px;
    height: 25px;
    flex: none;
    overflow: hidden;
    border: 1px solid var(--paper-edge);
    border-radius: 50%;
    background: radial-gradient(var(--paper), var(--portrait));
    &.card-portrait {
      width: 34px;
      height: 36px;
      border-radius: 17px 17px 7px 7px;
    }
    &.stacked-portrait + .stacked-portrait {
      margin-left: -6px;
    }
  }
}
</style>
