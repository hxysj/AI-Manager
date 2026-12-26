<template>
  <g v-if="isVisible" :transform="nodeTransform">
    <!-- 放在当前骨骼之前的子节点（如位于头后的飘带或背饰） -->
    <PetBoneNode
      v-for="child in backChildren"
      :key="child.id"
      :bone="child"
      :transforms="transforms"
      :action="action"
      :is-blinking="isBlinking"
      :pointer-offset="pointerOffset"
    />

    <image
      v-if="resolvedSrc"
      class="pet-bone-image"
      :href="resolvedSrc"
      :x="bone.x"
      :y="bone.y"
      :width="bone.w"
      :height="bone.h"
      preserveAspectRatio="xMidYMid meet"
    />

    <!-- 放在当前骨骼之后的子节点（如手持道具、挂件） -->
    <PetBoneNode
      v-for="child in frontChildren"
      :key="child.id"
      :bone="child"
      :transforms="transforms"
      :action="action"
      :is-blinking="isBlinking"
      :pointer-offset="pointerOffset"
    />
  </g>
</template>

<script setup>
import { computed } from "vue"

defineOptions({ name: "PetBoneNode" })

const props = defineProps({
  bone: { type: Object, required: true },
  transforms: { type: Object, required: true },
  action: { type: Object, default: null },
  isBlinking: { type: Boolean, default: false },
  pointerOffset: { type: Object, default: () => ({ x: 0, y: 0 }) }
})

const isVisible = computed(() => {
  const actionId = props.action?.id || ""
  if (Array.isArray(props.bone.showIn) && props.bone.showIn.length) {
    return props.bone.showIn.includes(actionId)
  }
  if (Array.isArray(props.bone.hideIn) && props.bone.hideIn.length) {
    return !props.bone.hideIn.includes(actionId)
  }
  return true
})

// 按眨眼状态 -> 动作槽位覆写 -> 默认贴图的优先级解析当前骨骼贴图。
const resolvedSrc = computed(() => {
  const slots = props.bone.slots || {}
  if (props.isBlinking && slots.blink) {
    return slots.blink
  }
  const slotOverride = props.action?.slots?.[props.bone.id]
  if (slotOverride && slots[slotOverride]) {
    return slots[slotOverride]
  }
  return props.bone.src || ""
})

const backChildren = computed(() =>
  (props.bone.children || []).filter((item) => item.behindParent)
)
const frontChildren = computed(() =>
  (props.bone.children || []).filter((item) => !item.behindParent)
)

const nodeTransform = computed(() => {
  const tr = props.transforms[props.bone.id] || {
    x: 0,
    y: 0,
    rot: 0,
    scaleX: 1,
    scaleY: 1
  }
  const px = Number.isFinite(props.bone.px)
    ? props.bone.px
    : props.bone.x + props.bone.w / 2
  const py = Number.isFinite(props.bone.py)
    ? props.bone.py
    : props.bone.y + props.bone.h / 2

  const look = props.bone.lookAt
  const gx = look ? (props.pointerOffset?.x || 0) * (look.x || 0) : 0
  const gy = look ? (props.pointerOffset?.y || 0) * (look.y || 0) : 0
  const gRot = look ? (props.pointerOffset?.x || 0) * (look.rot || 0) : 0

  const tx = tr.x + gx
  const ty = tr.y + gy
  const rot = tr.rot + gRot
  const sx = tr.scaleX
  const sy = tr.scaleY

  if (sx !== 1 || sy !== 1) {
    return `translate(${(px + tx).toFixed(2)} ${(py + ty).toFixed(2)}) rotate(${rot.toFixed(2)}) scale(${sx.toFixed(3)} ${sy.toFixed(3)}) translate(${(-px).toFixed(2)} ${(-py).toFixed(2)})`
  }
  if (tx || ty) {
    return `translate(${tx.toFixed(2)} ${ty.toFixed(2)}) rotate(${rot.toFixed(2)} ${px} ${py})`
  }
  return `rotate(${rot.toFixed(2)} ${px} ${py})`
})
</script>

<style scoped lang="less">
.pet-bone-image {
  pointer-events: none;
}
</style>
