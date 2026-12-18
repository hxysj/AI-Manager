<template>
  <div
    v-if="state || canStart"
    class="plugin-download-controls"
    :class="{ 'is-block': block }"
  >
    <div v-if="state" class="plugin-download-progress">
      <div class="plugin-download-caption">
        <span class="plugin-download-status" :class="`is-${status}`">
          {{ statusLabel }}
        </span>
        <span class="plugin-download-bytes">{{ byteProgress }}</span>
      </div>
      <div
        class="plugin-download-track"
        role="progressbar"
        :aria-label="`${pluginName}下载进度`"
        :aria-valuenow="hasKnownTotal ? Math.round(clampedPercent) : undefined"
        aria-valuemin="0"
        aria-valuemax="100"
      >
        <div
          class="plugin-download-fill"
          :class="{
            'is-indeterminate': !hasKnownTotal && isBusyStatus,
            'is-error': status === 'error',
            'is-paused': status === 'paused'
          }"
          :style="hasKnownTotal ? { width: `${clampedPercent}%` } : undefined"
        />
      </div>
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
        class="plugin-action-btn is-primary"
        type="button"
        :disabled="pending"
        @click.stop="$emit('start')"
      >
        <Play v-if="status === 'paused' || state?.resumable" :size="14" />
        <RotateCw v-else-if="status === 'error'" :size="14" />
        <Download v-else :size="14" />
        <span>{{ startLabel }}</span>
      </button>
      <button
        v-if="canPause"
        class="plugin-action-btn"
        type="button"
        :disabled="pending"
        @click.stop="$emit('pause')"
      >
        <Pause :size="14" />
        <span>暂停</span>
      </button>
      <button
        v-if="canCancel"
        class="plugin-action-btn is-danger"
        type="button"
        :disabled="pending"
        @click.stop="$emit('cancel')"
      >
        <X :size="14" />
        <span>取消</span>
      </button>
    </div>
  </div>
</template>

<script setup>
import { computed } from "vue"
import { Download, Pause, Play, RotateCw, X } from "lucide-vue-next"

const props = defineProps({
  pluginName: { type: String, required: true },
  state: { type: Object, default: null },
  installed: { type: Boolean, default: false },
  canStart: { type: Boolean, default: false },
  pending: { type: Boolean, default: false },
  block: { type: Boolean, default: false }
})

defineEmits(["start", "pause", "cancel"])

const statusLabels = {
  downloading: "正在下载",
  pausing: "正在暂停",
  paused: "已暂停",
  cancelling: "正在取消",
  verifying: "正在校验",
  installing: "正在安装",
  error: "下载失败"
}

const status = computed(() => props.state?.status || "")
const statusLabel = computed(() => statusLabels[status.value] || "处理中")
const isBusyStatus = computed(() =>
  ["downloading", "pausing", "cancelling", "verifying", "installing"].includes(
    status.value
  )
)
const hasKnownTotal = computed(() => Number(props.state?.totalBytes || 0) > 0)
const clampedPercent = computed(() => {
  const value = Number(props.state?.percent || 0)
  return Math.max(0, Math.min(100, value))
})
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
  if (status.value === "paused" || props.state?.resumable) return "继续"
  if (status.value === "error") return "重试"
  return props.installed ? "更新" : "安装"
})
const byteProgress = computed(() => {
  if (!props.state) return ""
  const { downloadedBytes = 0, totalBytes = 0 } = props.state
  const downloaded = formatBytes(downloadedBytes)
  if (totalBytes > 0) {
    return `${downloaded} / ${formatBytes(totalBytes)} (${Math.round(clampedPercent.value)}%)`
  }
  return downloaded
})

function formatBytes(bytes) {
  if (bytes < 1024) return `${bytes} B`
  if (bytes < 1024 ** 2) return `${(bytes / 1024).toFixed(1)} KB`
  return `${(bytes / 1024 ** 2).toFixed(1)} MB`
}
</script>

<style scoped lang="less">
.plugin-download-controls {
  display: flex;
  min-width: 0;
  align-items: center;
  gap: 8px;

  &.is-block {
    width: 100%;
    flex-direction: column;
    align-items: stretch;
    gap: 10px;
    padding: 12px 14px;
    border: 1px solid var(--color-line);
    border-radius: 10px;
    background: var(--color-panel-soft);
  }

  .plugin-download-progress {
    display: flex;
    min-width: 0;
    flex: 1;
    flex-direction: column;
    gap: 6px;

    .plugin-download-caption {
      display: flex;
      align-items: center;
      justify-content: space-between;
      gap: 8px;
      font-size: var(--font-size-xs);
      font-variant-numeric: tabular-nums;

      .plugin-download-status {
        color: var(--color-primary);

        &.is-paused {
          color: var(--color-warning);
        }

        &.is-error {
          color: var(--color-danger);
        }
      }

      .plugin-download-bytes {
        color: var(--color-text-muted);
      }
    }

    .plugin-download-track {
      position: relative;
      width: 100%;
      height: 6px;
      overflow: hidden;
      border-radius: 999px;
      background: var(--color-line);

      .plugin-download-fill {
        height: 100%;
        border-radius: 999px;
        background: var(--color-primary-solid);
        transition: width 0.2s ease;

        &.is-paused {
          background: var(--color-warning);
        }

        &.is-error {
          background: var(--color-danger);
        }

        &.is-indeterminate {
          width: 40%;
          animation: plugin-progress-slide 1.2s ease-in-out infinite;
        }
      }
    }

    .plugin-download-error {
      margin: 0;
      overflow-wrap: anywhere;
      color: var(--color-danger);
      font-size: var(--font-size-xs);
      line-height: 1.4;
    }
  }

  .plugin-download-buttons {
    display: flex;
    flex: none;
    flex-wrap: nowrap;
    align-items: center;
    justify-content: flex-end;
    gap: 6px;
  }

  .plugin-action-btn {
    display: inline-flex;
    flex: none;
    height: 32px;
    align-items: center;
    justify-content: center;
    gap: 5px;
    padding: 0 12px;
    border: 1px solid var(--color-line-strong);
    border-radius: 8px;
    background: var(--color-panel);
    color: var(--color-text);
    cursor: pointer;
    font-size: var(--font-size-sm);
    white-space: nowrap;
    transition:
      border-color 0.15s ease,
      background-color 0.15s ease,
      color 0.15s ease;

    &:hover:not(:disabled) {
      border-color: var(--color-primary);
      background: var(--color-primary-soft);
      color: var(--color-primary);
    }

    &.is-primary {
      border-color: var(--color-primary-solid);
      background: var(--color-primary-solid);
      color: #ffffff;

      &:hover:not(:disabled) {
        opacity: 0.9;
      }
    }

    &.is-danger {
      color: var(--color-danger);

      &:hover:not(:disabled) {
        border-color: var(--color-danger);
        background: var(--color-danger-soft);
        color: var(--color-danger);
      }
    }

    &:disabled {
      cursor: not-allowed;
      opacity: 0.5;
    }
  }
}

@keyframes plugin-progress-slide {
  0% {
    transform: translateX(-100%);
  }
  100% {
    transform: translateX(260%);
  }
}
</style>
