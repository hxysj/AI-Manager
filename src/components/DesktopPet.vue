<template>
  <div class="desktop-pet">
    <img
      v-if="pet.previewUrl && (!animation || !animation.frames)"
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
          @load="startAnimation"
        />
      </svg>
    </svg>
  </div>
</template>

<script setup>
import { computed, onBeforeUnmount, ref, watch } from "vue"

const props = defineProps({
  pet: { type: Object, required: true },
  care: { type: Object, default: null },
  dragging: { type: Boolean, default: false },
  action: { type: String, default: "" },
  paused: { type: Boolean, default: false }
})
const animationIndex = ref(0)
const frameIndex = ref(0)
// 照料后短暂播放对应动作，拖动和助手指定动作优先。
const careAnimation = ref("")
const animation = computed(() => {
  if (!props.pet.animations || !props.pet.animations.length) return null
  // 管理页固定播放指定动作，悬浮窗继续自动轮换。
  if (props.action)
    return props.pet.animations.find((item) => item.id === props.action) || null
  if (props.dragging) {
    const walk = props.pet.animations.find((item) => item.id === "walk")
    if (walk) return walk
  }
  if (careAnimation.value) {
    const interaction = props.pet.animations.find(
      (item) => item.id === careAnimation.value
    )
    if (interaction) return interaction
  }
  return props.pet.animations[animationIndex.value] || null
})
const frame = computed(
  () => animation.value?.frames?.[frameIndex.value] || null
)
let animationTimer = null
let frameTimer = null
let careTimer = null
let disposed = false
let imageLoaded = false

// 精灵图只显示当前帧；固定画布和底部对齐避免不同帧缩放跳动。
function startAnimation() {
  imageLoaded = true
  clearInterval(frameTimer)
  if (disposed || props.paused || !animation.value?.frames?.length) return
  frameTimer = setInterval(() => {
    if (!animation.value?.frames?.length) return
    frameIndex.value = (frameIndex.value + 1) % animation.value.frames.length
  }, animation.value.frameDuration || 100)
  scheduleAnimation()
}

// 按完整动作周期轮换，避免中途截断动画。
function scheduleAnimation() {
  clearTimeout(animationTimer)
  if (
    disposed ||
    props.paused ||
    props.action ||
    careAnimation.value ||
    props.dragging ||
    !props.pet.animations ||
    props.pet.animations.length < 2 ||
    !animation.value
  )
    return
  const duration = animation.value.duration || 1000
  animationTimer = setTimeout(
    rotateAnimation,
    duration * Math.max(2, Math.ceil(4000 / duration))
  )
}

function rotateAnimation() {
  if (
    disposed ||
    props.paused ||
    props.action ||
    careAnimation.value ||
    props.dragging
  )
    return
  if (!props.pet.animations || !props.pet.animations.length) return
  animationIndex.value =
    (animationIndex.value + 1) % props.pet.animations.length
}

// 使用保存时间同步桌面与预览，重新打开详情时只播放尚未结束的动作。
watch(
  [
    () => props.pet.id,
    () => props.care?.lastAction,
    () => props.care?.updatedAt
  ],
  ([, action, updatedAt]) => {
    clearTimeout(careTimer)
    careAnimation.value = ""
    if (!action || !updatedAt) return
    const remaining = 6000 - Math.max(0, Date.now() - updatedAt)
    if (remaining <= 0) return
    careAnimation.value = action
    careTimer = setTimeout(() => (careAnimation.value = ""), remaining)
  },
  { immediate: true }
)

watch(
  () => props.pet.id,
  () => {
    clearTimeout(animationTimer)
    clearInterval(frameTimer)
    animationIndex.value = 0
    frameIndex.value = 0
    imageLoaded = false
  }
)
watch(animation, () => {
  clearTimeout(animationTimer)
  clearInterval(frameTimer)
  frameIndex.value = 0
  imageLoaded = false
})
// 隐藏的预热窗口保留图片，暂停计时；重新显示直接继续播放。
watch(
  () => props.paused,
  (paused) => {
    clearTimeout(animationTimer)
    clearInterval(frameTimer)
    if (!paused && imageLoaded) startAnimation()
  }
)
// 正好轮换到行走动作时，拖动前后图片不变，也要恢复轮换计时。
watch(
  () => [props.dragging, props.action, careAnimation.value],
  () => {
    clearTimeout(animationTimer)
    scheduleAnimation()
  }
)
onBeforeUnmount(() => {
  disposed = true
  clearTimeout(careTimer)
  clearTimeout(animationTimer)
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
