<template>
  <GoogleAccountModal
    v-if="request"
    :provider="resolvedProvider"
    service-mode
    :recovery-notice="request.message"
    @created="handleCreated"
    @close="handleClose"
  />
</template>

<script setup>
import { computed } from "vue"
import GoogleAccountModal from "./GoogleAccountModal.vue"

const props = defineProps({
  request: { type: Object, default: null },
  resolveProvider: { type: Function, default: null }
})

const resolvedProvider = computed(() => {
  if (!props.request) return null
  return (
    props.resolveProvider?.(props.request.providerId) ||
    props.request.provider || { id: props.request.providerId }
  )
})

function handleCreated(providerId) {
  if (!props.request) return
  const matched =
    !providerId ||
    !props.request.providerId ||
    providerId === props.request.providerId
  props.request.finish(matched)
}

function handleClose() {
  props.request?.finish(false)
}
</script>
