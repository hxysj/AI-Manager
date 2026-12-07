<template>
  <BaseModal
    class="cloud-restore-modal"
    role="dialog"
    aria-modal="true"
    aria-labelledby="cloud-restore-title"
  >
    <template #header>
      <div class="restore-heading">
        <span class="restore-icon"
          ><CloudDownload :size="22" aria-hidden="true"
        /></span>
        <div class="restore-heading-copy">
          <h2 id="cloud-restore-title" class="restore-title">预览云端备份</h2>
          <p class="restore-source" :title="sourceLabel">{{ sourceLabel }}</p>
        </div>
      </div>
    </template>

    <ol class="restore-steps" aria-label="预览进度">
      <li
        v-for="(step, index) in steps"
        :key="step"
        class="restore-step"
        :class="{ 'step-done': index < currentStep }"
        :aria-current="index === currentStep ? 'step' : undefined"
      >
        <Check v-if="index < currentStep" :size="14" aria-hidden="true" />
        <span v-else class="step-dot" aria-hidden="true" />
        {{ step }}
      </li>
    </ol>

    <section class="restore-transfer">
      <div class="transfer-status">
        <p class="transfer-stage" role="status">{{ statusText }}</p>
        <span v-if="percent !== null" class="transfer-percent" data-emphasis>
          {{ percent }}%
        </span>
      </div>
      <div
        class="transfer-track"
        :class="{ 'track-waiting': percent === null || waitingForData }"
        role="progressbar"
        :aria-label="currentStep === 1 ? '备份下载进度' : '预览进度'"
        :aria-valuenow="percent ?? undefined"
      >
        <span
          v-if="percent !== null"
          class="transfer-fill"
          :style="{ width: `${percent}%` }"
        />
      </div>
      <div class="transfer-stats">
        <div class="transfer-stat">
          <span class="stat-label">已下载</span>
          <span class="stat-value">{{ sizeLabel }}</span>
        </div>
        <div class="transfer-stat">
          <span class="stat-label">平均速度</span>
          <span class="stat-value">{{ speedLabel }}</span>
        </div>
        <div class="transfer-stat">
          <span class="stat-label">已用时间</span>
          <span class="stat-value">{{ elapsedLabel }}</span>
        </div>
      </div>
    </section>

    <footer class="restore-footer">
      <p class="restore-footer-note">确认恢复后才会写入本地数据</p>
      <button
        class="restore-cancel"
        type="button"
        :disabled="progress.stage === 'starting' || progress.canceling"
        @click="$emit('close')"
      >
        {{ progress.canceling ? "正在取消…" : "取消预览" }}
      </button>
    </footer>
  </BaseModal>
</template>

<script setup>
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue"
import { Check, CloudDownload } from "lucide-vue-next"
import BaseModal from "@/components/BaseModal.vue"

const props = defineProps({
  progress: { type: Object, required: true },
  formatSize: { type: Function, required: true }
})
defineEmits(["close"])

const steps = ["读取备份信息", "下载备份", "校验与比对"]
const startedAt = performance.now()
const now = ref(startedAt)
const received = computed(() => props.progress.received || 0)
const total = computed(() => props.progress.total || 0)
const currentStep = computed(() => {
  if (props.progress.stage === "comparing") return 2
  return props.progress.stage === "downloading" ? 1 : 0
})
const sourceLabel = computed(() =>
  props.progress.fileName
    ? `${props.progress.provider} · ${props.progress.fileName}`
    : props.progress.provider
)

// 单独记录传输用时，服务器响应和本地比对的等待不计入平均速度。
const firstSample = ref(null)
const lastReceivedAt = ref(null)
let ticker
watch(
  [received, currentStep],
  ([bytes, step], [previousBytes]) => {
    if (step !== 1) return
    if (bytes < previousBytes || bytes === 0) {
      firstSample.value = null
      lastReceivedAt.value = null
    }
    if (bytes > 0) {
      const timestamp = performance.now()
      if (!firstSample.value) firstSample.value = { bytes, timestamp }
      lastReceivedAt.value = timestamp
      now.value = timestamp
    }
  },
  { immediate: true }
)
onMounted(() => {
  ticker = window.setInterval(() => {
    now.value = performance.now()
  }, 500)
})
onBeforeUnmount(() => window.clearInterval(ticker))

const waitingForData = computed(
  () =>
    currentStep.value === 1 &&
    (received.value === 0 || now.value - lastReceivedAt.value >= 8000)
)
const statusText = computed(() => {
  if (props.progress.canceling) return "正在取消预览"
  if (currentStep.value === 0) return "等待云端返回备份信息"
  if (currentStep.value === 2) return "正在校验备份并比对本地数据"
  if (received.value === 0) return "等待云端返回首批数据"
  if (waitingForData.value) return "暂未收到新的下载数据"
  return "正在下载备份"
})
const percent = computed(() => {
  if (currentStep.value === 2) return 100
  if (currentStep.value !== 1 || !total.value) return null
  return Math.min(100, Math.floor((received.value / total.value) * 100))
})
const sizeLabel = computed(() => {
  if (currentStep.value === 0) return "—"
  const size = props.formatSize(received.value)
  return total.value ? `${size} / ${props.formatSize(total.value)}` : size
})
const speedLabel = computed(() => {
  const sample = firstSample.value
  if (currentStep.value !== 1 || waitingForData.value || !sample) return "—"
  const seconds = (lastReceivedAt.value - sample.timestamp) / 1000
  return seconds >= 1
    ? `${props.formatSize(Math.round((received.value - sample.bytes) / seconds))}/s`
    : "—"
})
const elapsedLabel = computed(() => {
  const seconds = Math.floor((now.value - startedAt) / 1000)
  return `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`
})
</script>

<style scoped lang="less">
.cloud-restore-modal {
  :deep(.base-modal__panel) {
    width: min(560px, 100%);
    border-radius: 14px;
  }

  .restore-heading {
    display: flex;
    min-width: 0;
    align-items: center;
    gap: 12px;

    .restore-icon {
      display: grid;
      width: 42px;
      height: 42px;
      flex: none;
      place-items: center;
      border: 1px solid var(--color-info-line);
      border-radius: 10px;
      background: var(--color-primary-soft);
      color: var(--color-primary);
    }

    .restore-heading-copy {
      min-width: 0;

      .restore-title {
        margin: 0;
        font-size: var(--font-size-lg);
        line-height: 24px;
      }

      .restore-source {
        overflow: hidden;
        margin: 2px 0 0;
        color: var(--color-text-muted);
        font-size: var(--font-size-sm);
        line-height: 20px;
        text-overflow: ellipsis;
        white-space: nowrap;
      }
    }
  }

  .restore-steps {
    display: flex;
    gap: 4px;
    margin: 10px 0 14px;
    padding: 3px;
    border: 1px solid var(--color-line);
    border-radius: 8px;
    background: var(--color-panel-soft);
    list-style: none;

    .restore-step {
      display: flex;
      min-width: 0;
      min-height: 32px;
      flex: 1;
      align-items: center;
      justify-content: center;
      gap: 6px;
      padding: 0 4px;
      border: 1px solid transparent;
      border-radius: 6px;
      color: var(--color-text-muted);
      font-size: var(--font-size-xs);
      line-height: 17px;
      text-align: center;

      &[aria-current="step"] {
        border-color: var(--color-line);
        background: var(--color-panel);
        color: var(--color-primary);
      }

      &.step-done {
        color: var(--color-success);
      }

      .step-dot {
        width: 6px;
        height: 6px;
        flex: none;
        border: 1px solid currentColor;
        border-radius: 50%;
      }

      &[aria-current="step"] .step-dot {
        background: currentColor;
      }
    }
  }

  .restore-transfer {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 14px 16px;
    border: 1px solid var(--color-line);
    border-radius: 10px;
    font-variant-numeric: tabular-nums;

    .transfer-status {
      display: flex;
      align-items: center;
      justify-content: space-between;
      gap: 8px;

      .transfer-stage {
        margin: 0;
        font-size: var(--font-size-base);
      }

      .transfer-percent {
        color: var(--color-primary);
        font-size: var(--font-size-lg);
      }
    }

    .transfer-track {
      position: relative;
      height: 7px;
      overflow: hidden;
      border-radius: 6px;
      background: var(--color-panel-soft);
      box-shadow: inset 0 0 0 1px var(--color-line);

      &.track-waiting::after {
        position: absolute;
        inset: 0;
        background: repeating-linear-gradient(
          125deg,
          transparent 0 5px,
          var(--color-primary-soft) 5px 8px
        );
        content: "";
      }

      .transfer-fill {
        position: relative;
        z-index: 1;
        display: block;
        height: 100%;
        border-radius: inherit;
        background: var(--color-primary-solid);
        transition: width 160ms ease-out;
      }
    }

    .transfer-stats {
      display: flex;
      flex-wrap: wrap;
      gap: 8px 16px;

      .transfer-stat {
        display: flex;
        min-width: max-content;
        flex: 1;
        flex-direction: column;
        gap: 3px;

        &:first-child {
          flex: 1.5;
        }

        .stat-label {
          color: var(--color-text-muted);
          font-size: var(--font-size-xs);
        }

        .stat-value {
          font-size: var(--font-size-sm);
        }
      }
    }
  }

  .restore-footer {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 8px 12px;
    margin-top: 14px;

    .restore-footer-note {
      margin: 0;
      color: var(--color-text-muted);
      font-size: var(--font-size-xs);
    }

    .restore-cancel {
      min-height: 34px;
      padding: 0 13px;
      border: 1px solid var(--color-line);
      border-radius: 7px;
      background: var(--color-panel);
      color: var(--color-text);
      cursor: pointer;
      font-size: var(--font-size-sm);

      &:hover:not(:disabled) {
        border-color: var(--color-primary);
        color: var(--color-primary);
      }

      &:disabled {
        opacity: 0.5;
        cursor: default;
      }
    }
  }
}
</style>
