<template>
  <svg class="scholar-portrait" viewBox="0 0 100 106" aria-hidden="true">
    <image
      v-if="provider === 'kimi'"
      :href="kimiIcon"
      x="20"
      y="23"
      width="60"
      height="60"
    />
    <use v-else :href="`${portraits}#${provider}`" />
  </svg>
</template>

<script setup>
import portraits from "../scholar-art.svg"
import kimiIcon from "@/assets/ai-icons/kimi.svg"

defineProps({ provider: { type: String, required: true } })
</script>
