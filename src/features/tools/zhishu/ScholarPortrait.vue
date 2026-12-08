<template>
  <svg class="scholar-portrait" viewBox="0 0 100 106" aria-hidden="true">
    <use :href="`${portraits}#${provider}`" />
  </svg>
</template>

<script setup>
import portraits from "./scholar-art.svg"

defineProps({ provider: { type: String, required: true } })
</script>
