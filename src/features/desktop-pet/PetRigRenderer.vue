<template>
  <div class="pet-rig-renderer" @click="emit('poke')">
    <svg
      class="pet-rig-stage"
      :viewBox="`0 0 ${canvasWidth} ${canvasHeight}`"
      role="img"
      :aria-label="pet.name"
    >
      <!-- 脚底阴影随跳跃高度自适应缩放 -->
      <ellipse
        class="pet-rig-shadow"
        :cx="canvasWidth / 2"
        :cy="shadowY"
        :rx="shadowRx"
        :ry="shadowRy"
        :opacity="shadowOpacity"
      />

      <g :transform="stageTransform">
        <!-- 分层姿态（如偷看）：静态前景遮挡层不动，角色层按裁剪边界躲藏再探出 -->
        <svg
          v-if="hasStaticOverlay"
          :x="poseRect.x"
          :y="poseRect.y"
          :width="poseRect.w"
          :height="poseRect.h"
          :viewBox="`0 0 ${overlaySize.w} ${overlaySize.h}`"
          preserveAspectRatio="xMidYMax meet"
        >
          <defs>
            <clipPath :id="peekClipId">
              <rect
                :x="overlayClipX"
                y="0"
                :width="Math.max(0, overlaySize.w - overlayClipX)"
                :height="overlaySize.h"
              />
            </clipPath>
          </defs>
          <g :clip-path="`url(#${peekClipId})`">
            <g :transform="overlayActorTransform">
              <image
                class="pet-rig-layer"
                :href="activePoseSrc"
                x="0"
                y="0"
                :width="overlaySize.w"
                :height="overlaySize.h"
              />
            </g>
          </g>
          <image
            class="pet-rig-layer"
            :href="currentAction.staticOverlaySrc"
            x="0"
            y="0"
            :width="overlaySize.w"
            :height="overlaySize.h"
          />
        </svg>

        <!-- 特殊大透视全身姿态叠加 60fps 呼吸与弹性轨迹 -->
        <image
          v-else-if="activePoseSrc"
          class="pet-rig-layer"
          :href="activePoseSrc"
          :x="poseRect.x"
          :y="poseRect.y"
          :width="poseRect.w"
          :height="poseRect.h"
          preserveAspectRatio="xMidYMax meet"
        />

        <!-- 通用声明式骨骼树：按 pet.json 的 bones 递归渲染任意角色结构 -->
        <g v-else class="pet-rig-skeleton">
          <PetBoneNode
            v-for="bone in bones"
            :key="bone.id"
            :bone="bone"
            :transforms="transforms"
            :action="currentAction"
            :is-blinking="isBlinking"
            :pointer-offset="pointerOffset"
          />
        </g>
      </g>

      <!-- 通用情绪粒子层 -->
      <g v-if="particles.length" class="pet-rig-particles">
        <template v-for="item in particles" :key="item.key">
          <text
            v-if="item.type === 'text'"
            class="pet-rig-particle-text"
            :x="item.x"
            :y="item.y"
            :opacity="item.opacity"
            :transform="`translate(${item.x} ${item.y}) scale(${item.scale}) translate(${-item.x} ${-item.y})`"
          >
            {{ item.text }}
          </text>
          <path
            v-else-if="item.type === 'heart'"
            class="pet-rig-particle-heart"
            d="M0 4 C0 -2, -8 -2, -8 4 C-8 9, 0 13, 0 15 C0 13, 8 9, 8 4 C8 -2, 0 -2, 0 4 Z"
            :opacity="item.opacity"
            :transform="`translate(${item.x} ${item.y}) scale(${item.scale})`"
          />
          <polygon
            v-else-if="item.type === 'star'"
            class="pet-rig-particle-star"
            points="0,-7 2,-2 7,-2 3,1 4.5,6 0,3 -4.5,6 -3,1 -7,-2 -2,-2"
            :opacity="item.opacity"
            :transform="`translate(${item.x} ${item.y}) scale(${item.scale})`"
          />
          <rect
            v-else-if="item.type === 'confetti'"
            width="6"
            height="10"
            rx="2"
            :fill="item.color"
            :opacity="item.opacity"
            :transform="`translate(${item.x} ${item.y}) rotate(${item.rot})`"
          />
          <path
            v-else-if="item.type === 'drop'"
            class="pet-rig-particle-drop"
            d="M0 -6 C4 0, 5 5, 0 7 C-5 5, -4 0, 0 -6 Z"
            :opacity="item.opacity"
            :transform="`translate(${item.x} ${item.y}) scale(${item.scale})`"
          />
        </template>
      </g>
    </svg>
  </div>
</template>

<script>
let peekClipUid = 0
</script>

<script setup>
import { computed, onBeforeUnmount, reactive, ref, watch } from "vue"
import PetBoneNode from "./PetBoneNode.vue"
import {
  blendTransforms,
  collectBoneIds,
  createNodeTransform,
  createParticles,
  createSpringState,
  sampleActionTransforms,
  stepSpring
} from "./pet-motion-engine"

const props = defineProps({
  pet: { type: Object, required: true },
  actionId: { type: String, default: "" },
  dragging: { type: Boolean, default: false },
  dragVelocity: { type: Object, default: () => ({ x: 0, y: 0 }) },
  pointerOffset: { type: Object, default: () => ({ x: 0, y: 0 }) },
  landImpulse: { type: Number, default: 0 },
  paused: { type: Boolean, default: false }
})

const emit = defineEmits(["poke"])

const peekClipId = `pet-rig-clip-${++peekClipUid}`
const transforms = reactive({ root: createNodeTransform() })
const particles = ref([])
const isBlinking = ref(false)
const squashPhase = ref(0)
const dragTilt = ref(0)

let rafId = 0
let lastTimestamp = 0
let elapsed = 0
let actionElapsed = 0
let nextBlinkAt = 2.6
let blinkUntil = 0
let velocities = {}
const squashSpring = createSpringState(0)
const dragTiltSpring = createSpringState(0)

function triggerSquash(initial = 0.7, impulse = 2.8) {
  squashSpring.value = Math.max(squashSpring.value, initial)
  squashSpring.velocity = Math.max(squashSpring.velocity, impulse)
  squashPhase.value = squashSpring.value
}

const canvas = computed(() =>
  Array.isArray(props.pet?.canvas) && props.pet.canvas.length === 2
    ? props.pet.canvas
    : [240, 240]
)
const canvasWidth = computed(() => canvas.value[0])
const canvasHeight = computed(() => canvas.value[1])
const bones = computed(() => props.pet?.bones || [])
const boneIds = computed(() => collectBoneIds(bones.value))

const currentAction = computed(() => {
  const list = props.pet?.animations || []
  return list.find((item) => item.id === props.actionId) || list[0] || null
})

// 按动作的 mode 决定走高清全身姿态还是骨骼树；任一侧缺失时自动降级。
const activePoseSrc = computed(() => {
  const act = currentAction.value
  if (!act) return ""
  if (act.mode === "pose" && act.poseSrc) return act.poseSrc
  if (!bones.value.length && act.poseSrc) return act.poseSrc
  return ""
})

const hasStaticOverlay = computed(() =>
  Boolean(activePoseSrc.value && currentAction.value?.staticOverlaySrc)
)

const overlaySize = computed(() => {
  const size = currentAction.value?.overlaySize
  if (Array.isArray(size) && size.length === 2 && size[0] > 0 && size[1] > 0) {
    return { w: Number(size[0]), h: Number(size[1]) }
  }
  return { w: canvasWidth.value, h: canvasHeight.value }
})

const overlayClipX = computed(() => {
  const explicit = Number(currentAction.value?.overlayClipX)
  if (Number.isFinite(explicit) && explicit >= 0) {
    return explicit <= 1 ? explicit * overlaySize.value.w : explicit
  }
  return 0
})

const overlayActorTransform = computed(() => {
  const root = transforms.root || createNodeTransform()
  const px = overlayClipX.value
  const py = overlaySize.value.h * 0.85
  return `translate(${(px + root.x).toFixed(2)} ${(py + root.y).toFixed(2)}) rotate(${root.rot.toFixed(2)}) scale(${root.scaleX.toFixed(3)} ${root.scaleY.toFixed(3)}) translate(${(-px).toFixed(2)} ${(-py).toFixed(2)})`
})

const poseRect = computed(() => {
  const padX = canvasWidth.value * 0.09
  const padY = canvasHeight.value * 0.09
  return {
    x: padX,
    y: padY,
    w: canvasWidth.value - padX * 2,
    h: canvasHeight.value - padY * 2
  }
})

const anchorX = computed(() => canvasWidth.value * 0.5)
const anchorY = computed(() => canvasHeight.value * 0.87)
const shadowY = computed(() => canvasHeight.value * 0.89)

// 分层遮挡动作下，外层仅响应拖拽倾斜与轻戳弹跳，角色位移留在裁剪区内避免带动墙面。
const stageTransform = computed(() => {
  if (hasStaticOverlay.value) {
    const sx = 1 + squashPhase.value * 0.14
    const sy = 1 - squashPhase.value * 0.12
    const ty = squashPhase.value * 6
    return `translate(${anchorX.value.toFixed(2)} ${(anchorY.value + ty).toFixed(2)}) rotate(${dragTilt.value.toFixed(2)}) scale(${sx.toFixed(3)} ${sy.toFixed(3)}) translate(${(-anchorX.value).toFixed(2)} ${(-anchorY.value).toFixed(2)})`
  }
  const root = transforms.root || createNodeTransform()
  // 全身姿态模式下也叠加轻柔的鼠标视线跟随倾斜，保留灵动交互反馈。
  const isPose = Boolean(activePoseSrc.value) && !props.dragging
  const lookX = isPose ? props.pointerOffset?.x || 0 : 0
  const lookY = isPose ? props.pointerOffset?.y || 0 : 0
  const sx = root.scaleX * (1 + squashPhase.value * 0.14)
  const sy = root.scaleY * (1 - squashPhase.value * 0.12)
  const rot = root.rot + dragTilt.value + lookX * 3.2
  const tx = root.x + lookX * 3.0
  const ty = root.y + squashPhase.value * 6 + lookY * 2.0
  return `translate(${(anchorX.value + tx).toFixed(2)} ${(anchorY.value + ty).toFixed(2)}) rotate(${rot.toFixed(2)}) scale(${sx.toFixed(3)} ${sy.toFixed(3)}) translate(${(-anchorX.value).toFixed(2)} ${(-anchorY.value).toFixed(2)})`
})

const shadowRx = computed(() =>
  Math.max(
    20,
    canvasWidth.value * 0.2 +
      (hasStaticOverlay.value ? 0 : (transforms.root?.y || 0) * 0.55)
  )
)
const shadowRy = computed(() =>
  Math.max(
    4,
    canvasHeight.value * 0.038 +
      (hasStaticOverlay.value ? 0 : (transforms.root?.y || 0) * 0.12)
  )
)
const shadowOpacity = computed(() =>
  Math.max(
    0.08,
    0.18 + (hasStaticOverlay.value ? 0 : (transforms.root?.y || 0) * 0.003)
  )
)

function tick(now) {
  if (props.paused) {
    rafId = 0
    return
  }
  const dt = lastTimestamp
    ? Math.min((now - lastTimestamp) / 1000, 0.05)
    : 0.016
  lastTimestamp = now
  elapsed += dt
  actionElapsed += dt

  // 拖拽水平速度通过二阶弹簧产生反向惯性摆动，松手后自带弹性回正。
  const targetTilt = props.dragging
    ? Math.max(-22, Math.min(22, -(props.dragVelocity?.x || 0) * 0.65))
    : 0
  dragTilt.value = stepSpring(dragTiltSpring, targetTilt, dt, 150, 14)

  const targets = sampleActionTransforms(
    currentAction.value,
    boneIds.value,
    actionElapsed
  )
  // 骨骼模式下把拖拽摆动传导到尾巴、飘带与背包，形成滞后甩尾感。
  if (!activePoseSrc.value && Math.abs(dragTilt.value) > 0.05) {
    if (targets.tail) targets.tail.rot -= dragTilt.value * 0.9
    if (targets.ribbon) targets.ribbon.rot -= dragTilt.value * 0.75
    if (targets.sack) targets.sack.rot -= dragTilt.value * 0.45
  }
  blendTransforms(transforms, targets, dt, velocities)

  // 落地、轻戳或动作切换时的二阶弹簧挤压拉伸回弹（压扁 -> 弹高过冲 -> 稳住）。
  squashPhase.value = stepSpring(squashSpring, 0, dt, 240, 15)

  // 自然泊松随机眨眼，允许动作通过 blink: false 关闭（如睡觉/眩晕）。
  if (elapsed >= nextBlinkAt) {
    blinkUntil = elapsed + 0.13
    const doubleBlink = Math.random() < 0.22
    nextBlinkAt = elapsed + (doubleBlink ? 0.28 : 2.4 + Math.random() * 3.1)
  }
  const allowBlink = currentAction.value?.blink !== false
  isBlinking.value = allowBlink && elapsed < blinkUntil

  particles.value = createParticles(
    currentAction.value?.particle || "",
    elapsed,
    canvas.value
  )
  rafId = window.requestAnimationFrame(tick)
}

function startLoop() {
  if (rafId || props.paused) return
  lastTimestamp = 0
  rafId = window.requestAnimationFrame(tick)
}

function stopLoop() {
  if (!rafId) return
  window.cancelAnimationFrame(rafId)
  rafId = 0
}

// 切换不同桌宠时重置骨骼变换与动画运行时状态，防止旧宠物的状态残留。
watch(
  () => props.pet?.id,
  () => {
    for (const key of Object.keys(transforms)) {
      delete transforms[key]
    }
    transforms.root = createNodeTransform()
    velocities = {}
    isBlinking.value = false
    squashSpring.value = 0
    squashSpring.velocity = 0
    squashPhase.value = 0
    dragTiltSpring.value = 0
    dragTiltSpring.velocity = 0
    dragTilt.value = 0
    elapsed = 0
    actionElapsed = 0
    nextBlinkAt = 2.6
    blinkUntil = 0
    lastTimestamp = 0
    particles.value = []
  }
)

// 动作切换时重置局部计时器（避免关键帧动作从半截开播），并用轻微挤压弹跳遮掩切态硬切感。
watch(
  () => currentAction.value?.id,
  (nextId, prevId) => {
    actionElapsed = 0
    if (prevId && nextId && nextId !== prevId) {
      triggerSquash(0.42, 2.2)
    }
  }
)

watch(
  () => props.landImpulse,
  (value) => {
    if (value > 0) triggerSquash(0.85, 3.6)
  }
)

watch(
  () => props.paused,
  (paused) => {
    if (paused) {
      stopLoop()
    } else {
      startLoop()
    }
  },
  { immediate: true }
)

onBeforeUnmount(() => {
  stopLoop()
})
</script>

<style scoped lang="less">
.pet-rig-renderer {
  display: flex;
  width: 100%;
  height: 100%;
  align-items: center;
  justify-content: center;
  user-select: none;

  .pet-rig-stage {
    display: block;
    width: 100%;
    height: 100%;
    overflow: visible;
  }

  .pet-rig-shadow {
    fill: #0f172a;
  }

  .pet-rig-layer {
    pointer-events: none;
  }

  .pet-rig-particles {
    pointer-events: none;
  }

  .pet-rig-particle-text {
    fill: #2563eb;
    font-size: 16px;
  }

  .pet-rig-particle-heart {
    fill: #ef4444;
  }

  .pet-rig-particle-star {
    fill: #f59e0b;
  }

  .pet-rig-particle-drop {
    fill: #38bdf8;
  }
}
</style>
