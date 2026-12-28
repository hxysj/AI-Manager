<template>
  <div ref="containerRef" class="pet-rive-renderer" @click="handleClick">
    <canvas ref="canvasRef" class="pet-rive-canvas" />
    <img
      v-if="loadFailed && pet.previewUrl"
      :src="pet.previewUrl"
      :alt="pet.name"
      class="pet-rive-fallback"
    />
  </div>
</template>

<script setup>
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue"
import { Alignment, Fit, Layout, Rive } from "@rive-app/canvas"
import { ensureRiveRuntime } from "./rive-runtime"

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

const containerRef = ref(null)
const canvasRef = ref(null)
const loadFailed = ref(false)
let riveInstance = null
let resizeObserver = null
let inputMap = new Map()
let loadVersion = 0

const riveConfig = computed(() => props.pet?.rive || {})
const inputNames = computed(() => ({
  action: "actionCode",
  dragging: "isDragging",
  dragTilt: "dragTilt",
  lookX: "lookX",
  lookY: "lookY",
  poke: "poke",
  land: "land",
  ...(riveConfig.value.inputs || {})
}))

const currentAction = computed(() => {
  const list = props.pet?.animations || []
  return list.find((item) => item.id === props.actionId) || list[0] || null
})

function decodeDataUrlToBuffer(dataUrl) {
  const base64 = dataUrl.slice(dataUrl.indexOf(",") + 1)
  const binary = window.atob(base64)
  const bytes = new Uint8Array(binary.length)
  for (let i = 0; i < binary.length; i += 1) {
    bytes[i] = binary.charCodeAt(i)
  }
  return bytes.buffer
}

function getInput(logicalKey) {
  return inputMap.get(inputNames.value[logicalKey]) || null
}

function syncAllInputs() {
  if (!riveInstance) return

  const actionInput = getInput("action")
  if (actionInput && currentAction.value) {
    const code = Number(currentAction.value.code ?? 0)
    if (Number.isFinite(code)) actionInput.value = code
  }

  const dragInput = getInput("dragging")
  if (dragInput) dragInput.value = Boolean(props.dragging)

  const tiltInput = getInput("dragTilt")
  if (tiltInput) {
    const vx = props.dragging ? props.dragVelocity?.x || 0 : 0
    tiltInput.value = Math.max(-100, Math.min(100, -vx * 3.5))
  }

  // pointerOffset 为 [-1, 1]，映射到 Rive 常用的 [0, 100] Blend 区间（50 为居中）。
  const lookXInput = getInput("lookX")
  if (lookXInput) {
    lookXInput.value = 50 + (props.pointerOffset?.x || 0) * 50
  }

  const lookYInput = getInput("lookY")
  if (lookYInput) {
    lookYInput.value = 50 + (props.pointerOffset?.y || 0) * 50
  }
}

function disposeRive() {
  if (riveInstance) {
    riveInstance.cleanup()
    riveInstance = null
  }
  inputMap = new Map()
  loadFailed.value = false
}

function mountRive() {
  disposeRive()
  const canvas = canvasRef.value
  const src = riveConfig.value.src
  if (!canvas || !src) {
    loadFailed.value = true
    return
  }

  ensureRiveRuntime()
  const token = ++loadVersion
  const isDataUrl = src.startsWith("data:")
  const stateMachineName = riveConfig.value.stateMachine || "PetFSM"
  const instance = new Rive({
    canvas,
    ...(isDataUrl ? { buffer: decodeDataUrlToBuffer(src) } : { src }),
    artboard: riveConfig.value.artboard || undefined,
    stateMachines: stateMachineName,
    autoplay: !props.paused,
    layout: new Layout({ fit: Fit.Contain, alignment: Alignment.BottomCenter }),
    onLoad: () => {
      if (token !== loadVersion) {
        instance.cleanup()
        return
      }
      loadFailed.value = false
      instance.resizeDrawingSurfaceToCanvas()
      const inputs = instance.stateMachineInputs(stateMachineName) || []
      inputMap = new Map(inputs.map((item) => [item.name, item]))
      syncAllInputs()
      if (props.paused) instance.pause()
    },
    onLoadError: (error) => {
      if (token !== loadVersion) return
      console.warn("Rive 桌宠加载失败：", props.pet?.id, error)
      loadFailed.value = true
    }
  })
  riveInstance = instance
}

function firePoke() {
  getInput("poke")?.fire?.()
}

function handleClick() {
  firePoke()
  emit("poke")
}

defineExpose({
  firePoke
})

watch(() => [props.pet?.id, riveConfig.value.src], mountRive)
watch(() => props.actionId, syncAllInputs)
watch(() => [props.dragging, props.dragVelocity?.x], syncAllInputs)
watch(() => [props.pointerOffset?.x, props.pointerOffset?.y], syncAllInputs)
watch(
  () => props.landImpulse,
  (val) => {
    if (val > 0) getInput("land")?.fire?.()
  }
)
watch(
  () => props.paused,
  (paused) => {
    if (!riveInstance) return
    if (paused) riveInstance.pause()
    else riveInstance.play()
  }
)

onMounted(() => {
  mountRive()
  if (containerRef.value && typeof ResizeObserver !== "undefined") {
    resizeObserver = new ResizeObserver(() => {
      riveInstance?.resizeDrawingSurfaceToCanvas()
    })
    resizeObserver.observe(containerRef.value)
  }
})

onBeforeUnmount(() => {
  resizeObserver?.disconnect()
  disposeRive()
})
</script>

<style scoped lang="less">
.pet-rive-renderer {
  position: relative;
  display: flex;
  width: 100%;
  height: 100%;
  align-items: center;
  justify-content: center;
  user-select: none;

  .pet-rive-canvas {
    display: block;
    width: 100%;
    height: 100%;
  }

  .pet-rive-fallback {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: contain;
    pointer-events: none;
  }
}
</style>
