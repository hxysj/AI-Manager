<template>
  <svg
    class="official-costume"
    aria-hidden="true"
    focusable="false"
    viewBox="0 0 100 108"
  >
    <use :href="`${illustrations}#official-${role}`" />
  </svg>
</template>

<script setup>
import illustrations from "../council-art.svg"

defineProps({ role: { type: String, required: true } })
</script>

<style scoped lang="less">
.official-costume {
  display: block;
  width: 24px;
  height: 25px;
}
</style>
