<template>
  <div v-if="state || canStart" class="plugin-download-controls">
    <div v-if="state" class="plugin-download-progress">
      <div class="plugin-download-caption">
        <span>{{ statusLabel }}</span>
        <span>{{ byteProgress }}</span>
      </div>
      <progress
        :aria-label="`${pluginName}下载进度`"
        :value="state.totalBytes > 0 ? state.percent : null"
        max="100"
      />
      <p v-if="state.error" class="plugin-download-error" role="alert">
        {{ state.error }}
      </p>
    </div>
    <div
      v-if="showStart || canPause || canCancel"
      class="plugin-download-buttons"
    >
      <button
        v-if="showStart"
        class="plugin-btn is-primary"
        type="button"
        :disabled="pending"
        @click="$emit('start')"
      >
        <Download :size="15" />
        {{ startLabel }}
      </button>
      <button
        v-if="canPause"
        class="plugin-btn"
        type="button"
        :disabled="pending"
        @click="$emit('pause')"
      >
        暂停
      </button>
      <button
        v-if="canCancel"
        class="plugin-btn is-danger"
        type="button"
        :disabled="pending"
        @click="$emit('cancel')"
      >
        取消下载
      </button>
    </div>
  </div>
</template>

<script setup>
import { computed } from "vue"
import { Download } from "lucide-vue-next"

const props = defineProps({
  pluginName: { type: String, required: true },
  state: { type: Object, default: null },
  installed: { type: Boolean, default: false },
  canStart: { type: Boolean, default: false },
  pending: { type: Boolean, default: false }
})
defineEmits(["start", "pause", "cancel"])

const statusLabels = {
  downloading: "正在下载",
  pausing: "正在暂停",
  paused: "已暂停",
  cancelling: "正在取消",
  verifying: "正在校验",
  installing: "正在安装",
  error: "下载或安装失败"
}
const status = computed(() => props.state?.status)
const statusLabel = computed(() => statusLabels[status.value])
const canPause = computed(() => status.value === "downloading")
const canCancel = computed(() =>
  ["downloading", "paused", "error"].includes(status.value)
)
const showStart = computed(() => {
  if (!props.state) return props.canStart
  return (
    ["paused", "error"].includes(status.value) &&
    Boolean(props.state.downloadUrl)
  )
})
const startLabel = computed(() => {
  if (status.value === "paused" || props.state?.resumable) return "继续下载"
  if (status.value === "error") return "重新下载"
  return props.installed ? "更新安装" : "下载安装"
})
const byteProgress = computed(() => {
  const { downloadedBytes, totalBytes } = props.state
  const downloaded = formatBytes(downloadedBytes)
  return totalBytes > 0
    ? `${downloaded} / ${formatBytes(totalBytes)}`
    : downloaded
})

function formatBytes(bytes) {
  if (bytes < 1024) return `${bytes} B`
  if (bytes < 1024 ** 2) return `${(bytes / 1024).toFixed(1)} KiB`
  return `${(bytes / 1024 ** 2).toFixed(1)} MiB`
}
</script>

<style scoped lang="less">
.plugin-download-controls {
  display: flex;
  min-width: 0;
  flex-direction: column;
  align-items: flex-end;
  gap: 6px;
}

.plugin-download-progress {
  display: flex;
  width: 190px;
  flex-direction: column;
  gap: 4px;
}

.plugin-download-caption,
.plugin-download-buttons {
  display: flex;
  flex-wrap: nowrap;
  align-items: center;
  gap: 6px;
}

.plugin-download-caption {
  width: 100%;
  justify-content: space-between;
  color: var(--color-text-muted);
  font-size: var(--font-size-xs);
  font-variant-numeric: tabular-nums;
}

progress {
  width: 100%;
  height: 6px;
  accent-color: var(--color-primary);
}

.plugin-download-error {
  max-width: 240px;
  margin: 0;
  overflow-wrap: anywhere;
  color: var(--color-danger);
  font-size: var(--font-size-xs);
}
</style>
