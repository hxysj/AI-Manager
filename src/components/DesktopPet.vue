<template>
  <div class="desktop-pet">
    <img
      v-if="staticPreview && pet.previewUrl"
      :src="pet.previewUrl"
      :alt="pet.name"
      class="desktop-pet-preview-image"
    />
    <PetRiveRenderer
      v-else-if="pet.renderer === 'rive'"
      ref="riveRendererRef"
      :pet="pet"
      :action-id="currentActionId"
      :dragging="dragging"
      :drag-velocity="dragVelocity"
      :pointer-offset="pointerOffset"
      :land-impulse="landImpulse"
      :paused="paused"
      @poke="handlePoke"
    />
    <PetRigRenderer
      v-else-if="pet.renderer === 'pet-rig'"
      :pet="pet"
      :action-id="currentActionId"
      :dragging="dragging"
      :drag-velocity="dragVelocity"
      :pointer-offset="pointerOffset"
      :land-impulse="landImpulse"
      :paused="paused"
      @poke="handlePoke"
    />
    <img
      v-else-if="pet.previewUrl && (!animation || !animation.frames)"
      :src="pet.previewUrl"
      :alt="pet.name"
      class="desktop-pet-preview-image"
    />
    <svg
      v-else-if="animation && animation.frames"
      :key="`${pet.id}:${animation.id}`"
      class="desktop-pet-animation"
      :viewBox="`0 0 ${animation.frameWidth} ${animation.frameHeight}`"
      role="img"
      :aria-label="pet.name"
      @click="handlePoke"
    >
      <!-- 墙壁使用固定图层，逐帧只更新墙右侧的角色。 -->
      <svg
        v-if="animation.staticFrame"
        class="desktop-pet-static-frame"
        x="0"
        :y="animation.frameHeight - animation.staticFrame.height"
        :width="animation.staticFrame.width"
        :height="animation.staticFrame.height"
        :viewBox="`${animation.staticFrame.x} ${animation.staticFrame.y} ${animation.staticFrame.width} ${animation.staticFrame.height}`"
        overflow="hidden"
      >
        <image
          :href="animation.url"
          :width="animation.sheetWidth"
          :height="animation.sheetHeight"
        />
      </svg>
      <svg
        v-if="frame"
        class="desktop-pet-frame"
        :x="
          animation.staticFrame
            ? animation.staticFrame.width
            : (animation.frameWidth - frame.width) / 2
        "
        :y="animation.frameHeight - frame.height"
        :width="frame.width"
        :height="frame.height"
        :viewBox="`${frame.x} ${frame.y} ${frame.width} ${frame.height}`"
        overflow="hidden"
      >
        <image
          class="desktop-pet-sheet"
          :href="animation.url"
          :width="animation.sheetWidth"
          :height="animation.sheetHeight"
          @load="startSpriteAnimation"
        />
      </svg>
    </svg>
  </div>
</template>

<script setup>
import { computed, onBeforeUnmount, ref, toRef, watch } from "vue"
import PetRigRenderer from "@/features/desktop-pet/PetRigRenderer.vue"
import PetRiveRenderer from "@/features/desktop-pet/PetRiveRenderer.vue"
import { usePetFsm } from "@/features/desktop-pet/use-pet-fsm"

const props = defineProps({
  pet: { type: Object, required: true },
  dragging: { type: Boolean, default: false },
  dragVelocity: { type: Object, default: () => ({ x: 0, y: 0 }) },
  pointerOffset: { type: Object, default: () => ({ x: 0, y: 0 }) },
  // 语义触发器（如 hover / edge_peek / ai_think / ai_work），由各桌宠自行映射到具体动作。
  trigger: { type: String, default: "" },
  // 显式指定动作 ID（用于设置页预览指定动作或后端强制指令）。
  action: { type: String, default: "" },
  paused: { type: Boolean, default: false },
  // 列表场景下优先显示静态缩略图，避免同时运行过多 Rive Canvas 实例。
  staticPreview: { type: Boolean, default: false }
})

const { currentActionId, landImpulse, handlePoke, triggerReaction } = usePetFsm(
  {
    pet: toRef(props, "pet"),
    dragging: toRef(props, "dragging"),
    dragVelocity: toRef(props, "dragVelocity"),
    trigger: toRef(props, "trigger"),
    action: toRef(props, "action"),
    paused: toRef(props, "paused")
  }
)

const riveRendererRef = ref(null)

function handleExternalPoke() {
  riveRendererRef.value?.firePoke?.()
  handlePoke()
}

defineExpose({
  currentActionId,
  handlePoke: handleExternalPoke,
  triggerReaction
})

const frameIndex = ref(0)
const animation = computed(() => {
  if (props.pet.renderer === "pet-rig" || props.pet.renderer === "rive")
    return null
  if (!props.pet.animations || !props.pet.animations.length) return null
  return (
    props.pet.animations.find((item) => item.id === currentActionId.value) ||
    props.pet.animations[0] ||
    null
  )
})
const frame = computed(
  () => animation.value?.frames?.[frameIndex.value] || null
)

let frameTimer = null
let disposed = false
let imageLoaded = false

// 经典精灵图只显示当前帧；固定画布和底部对齐避免不同帧缩放跳动。
function startSpriteAnimation() {
  imageLoaded = true
  clearInterval(frameTimer)
  if (disposed || props.paused || !animation.value?.frames?.length) return
  frameTimer = setInterval(() => {
    if (!animation.value?.frames?.length) return
    frameIndex.value = (frameIndex.value + 1) % animation.value.frames.length
  }, animation.value.frameDuration || 100)
}

watch(
  () => props.pet.id,
  () => {
    clearInterval(frameTimer)
    frameIndex.value = 0
    imageLoaded = false
  }
)

watch(animation, () => {
  clearInterval(frameTimer)
  frameIndex.value = 0
  imageLoaded = false
})

// 隐藏的预热窗口保留图片，暂停计时；重新显示直接继续播放。
watch(
  () => props.paused,
  (paused) => {
    clearInterval(frameTimer)
    if (!paused && imageLoaded) startSpriteAnimation()
  }
)

onBeforeUnmount(() => {
  disposed = true
  clearInterval(frameTimer)
})
</script>

<style scoped lang="less">
.desktop-pet {
  display: flex;
  width: 100%;
  height: 100%;
  align-items: center;
  justify-content: center;

  .desktop-pet-preview-image {
    max-width: 100%;
    max-height: 100%;
    object-fit: contain;
    pointer-events: none;
    user-select: none;
  }

  .desktop-pet-animation {
    display: block;
    width: 100%;
    height: 100%;
    pointer-events: none;
    user-select: none;
  }
}
</style>
