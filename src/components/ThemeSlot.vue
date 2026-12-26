<template>
  <template v-if="resolved">
    <slot v-if="!resolved.replace" />
    <span
      v-if="resolved.items"
      :class="[
        'theme-slot',
        'theme-slot-group',
        resolved.placement ? `theme-slot-${resolved.placement}` : ''
      ]"
      :aria-hidden="!resolved.title"
    >
      <component
        :is="item.component"
        v-for="(item, index) in resolved.items"
        :key="`${name}-${index}`"
        v-bind="item.props"
      />
    </span>
    <span
      v-else-if="resolved.component"
      :class="[
        'theme-slot',
        resolved.placement ? `theme-slot-${resolved.placement}` : '',
        resolved.animation ? `theme-slot-${resolved.animation}` : ''
      ]"
      :title="resolved.title || undefined"
      :aria-hidden="!resolved.title"
    >
      <component :is="resolved.component" v-bind="resolved.props" />
    </span>
  </template>
  <slot v-else />
</template>

<script setup>
import { computed } from "vue"
import { activeThemeId, resolveThemeSlot } from "@/themes"

const props = defineProps({
  name: {
    type: String,
    required: true
  },
  context: {
    type: Object,
    default: () => ({})
  },
  themeId: {
    type: String,
    default: ""
  }
})

const resolved = computed(() =>
  resolveThemeSlot(
    props.name,
    props.context,
    props.themeId || activeThemeId.value
  )
)
</script>

<style scoped lang="less">
.theme-slot {
  display: inline-flex;
  flex: none;
  align-items: center;
  justify-content: center;
  vertical-align: middle;
}

.theme-slot-group {
  gap: 3px;
}

.theme-slot-button {
  line-height: 1;
}

.theme-slot-hover-hop {
  transition: transform 0.18s ease;

  &:hover {
    transform: translateY(-2px) rotate(-4deg);
  }
}

.theme-slot-bob {
  animation: theme-slot-bob 1.2s ease-in-out infinite;
}

@keyframes theme-slot-bob {
  0%,
  100% {
    transform: translateY(0) rotate(-3deg);
  }
  50% {
    transform: translateY(-3px) rotate(3deg);
  }
}
</style>
