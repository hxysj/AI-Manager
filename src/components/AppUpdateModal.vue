<template>
  <BaseModal
    v-if="dialog.open && !dialog.minimized"
    class="app-update-modal"
    role="dialog"
    aria-modal="true"
    aria-labelledby="app-update-title"
    :aria-describedby="updateMessage ? 'app-update-message' : undefined"
    @close="handleModalClose"
  >
    <template #header>
      <div class="app-update-banner">
        <div
          class="app-update-mark"
          :class="{
            'is-success': isSuccessful,
            'is-error': dialog.phase === 'error'
          }"
          aria-hidden="true"
        >
          <component :is="updateIcon" :size="24" />
        </div>
        <div class="app-update-summary" aria-live="polite">
          <div class="app-update-title-row">
            <h2 id="app-update-title" class="app-update-heading">
              {{ updateTitle }}
            </h2>
            <span v-if="dialog.version" class="app-update-version">
              v{{ dialog.version }}
            </span>
          </div>
          <p
            v-if="updateMessage"
            id="app-update-message"
            class="app-update-message"
          >
            {{ updateMessage }}
          </p>
        </div>
        <button
          class="app-update-icon-button"
          type="button"
          :aria-label="isMinimizable ? '最小化到右下角' : '关闭更新面板'"
          :title="isMinimizable ? '最小化到右下角' : '关闭'"
          :disabled="isRunning && !isMinimizable"
          @click="handleModalClose"
        >
          <Minus v-if="isMinimizable" :size="17" />
          <X v-else :size="17" />
        </button>
      </div>
    </template>

    <div v-if="dialog.phase === 'downloading'" class="app-update-progress">
      <div class="app-update-progress-head" aria-hidden="true">
        <span>{{ updateTransferText }}</span>
        <span v-if="dialog.total" class="app-update-percent">
          {{ updatePercent.toFixed(1) }}%
        </span>
      </div>
      <div
        class="app-update-progress-track"
        role="progressbar"
        aria-label="更新下载进度"
        :aria-valuenow="dialog.total ? updatePercent : undefined"
      >
        <div
          class="app-update-progress-bar"
          :class="{ 'is-indeterminate': !dialog.total }"
          :style="dialog.total ? { width: `${updatePercent}%` } : undefined"
        ></div>
      </div>
    </div>

    <section v-if="releaseNotes && !isRunning" class="app-update-changelog">
      <h3 id="app-update-notes-title" class="app-update-notes-title">
        更新说明
      </h3>
      <div
        class="app-update-notes"
        role="region"
        aria-labelledby="app-update-notes-title"
        tabindex="0"
      >
        <MarkdownContent
          class="app-update-notes-content"
          :text="releaseNotes"
        />
      </div>
    </section>

    <footer v-if="!isRunning" class="app-update-footer">
      <button
        v-if="canDefer"
        class="app-update-button"
        type="button"
        @click="emit('close')"
      >
        稍后
      </button>
      <button
        v-if="dialog.phase === 'available'"
        class="app-update-button app-update-primary-button"
        type="button"
        @click="emit('download')"
      >
        <Download :size="17" aria-hidden="true" />
        立即下载
      </button>
      <button
        v-else-if="dialog.phase === 'downloaded'"
        class="app-update-button app-update-primary-button"
        type="button"
        @click="emit('install')"
      >
        <RotateCw :size="17" aria-hidden="true" />
        立即重启更新
      </button>
      <button
        v-else
        class="app-update-button app-update-primary-button"
        type="button"
        @click="emit('close')"
      >
        确定
      </button>
    </footer>
  </BaseModal>

  <!-- 后台下载与就绪右下角悬浮进度条 -->
  <aside
    v-else-if="dialog.open && dialog.minimized"
    class="app-update-float"
    role="status"
    aria-live="polite"
  >
    <div class="app-update-float-head">
      <div
        class="app-update-float-mark"
        :class="{
          'is-success': isSuccessful,
          'is-error': dialog.phase === 'error'
        }"
        aria-hidden="true"
      >
        <component :is="updateIcon" :size="16" />
      </div>

      <div class="app-update-float-info" @click="emit('restore')">
        <div class="app-update-float-title-row">
          <span class="app-update-float-title">{{ floatTitle }}</span>
          <span
            v-if="dialog.phase === 'downloading' && dialog.total"
            class="app-update-float-percent"
          >
            {{ updatePercent.toFixed(1) }}%
          </span>
        </div>
        <span
          v-if="dialog.phase === 'downloading'"
          class="app-update-float-sub"
        >
          {{ updateTransferText }}
        </span>
      </div>

      <div class="app-update-float-actions">
        <button
          v-if="dialog.phase === 'downloaded'"
          class="app-update-float-restart"
          type="button"
          @click="emit('install')"
        >
          <RotateCw :size="13" aria-hidden="true" />
          <span class="app-update-float-btn-label">立即重启</span>
        </button>
        <button
          class="app-update-float-icon-btn"
          type="button"
          title="展开更新详情"
          aria-label="展开更新详情"
          @click="emit('restore')"
        >
          <Maximize2 :size="13" />
        </button>
        <button
          v-if="!isRunning"
          class="app-update-float-icon-btn"
          type="button"
          title="关闭"
          aria-label="关闭"
          @click="emit('close')"
        >
          <X :size="13" />
        </button>
      </div>
    </div>

    <div
      v-if="dialog.phase === 'downloading'"
      class="app-update-float-track"
      role="progressbar"
      aria-label="更新下载进度"
      :aria-valuenow="dialog.total ? updatePercent : undefined"
    >
      <div
        class="app-update-float-bar"
        :class="{ 'is-indeterminate': !dialog.total }"
        :style="dialog.total ? { width: `${updatePercent}%` } : undefined"
      ></div>
    </div>
  </aside>
</template>

<script setup>
import { computed } from "vue"
import {
  CircleAlert,
  CircleCheck,
  CloudDownload,
  Download,
  Info,
  Maximize2,
  Minus,
  RotateCw,
  X
} from "lucide-vue-next"
import BaseModal from "@/components/BaseModal.vue"
import MarkdownContent from "@/components/MarkdownContent.vue"

const props = defineProps({
  dialog: {
    type: Object,
    required: true
  }
})

const emit = defineEmits([
  "close",
  "minimize",
  "restore",
  "download",
  "install"
])

const runningPhases = [
  "checking",
  "downloading",
  "installing",
  "installer-opened"
]
const isRunning = computed(() => runningPhases.includes(props.dialog.phase))
const isMinimizable = computed(() => props.dialog.phase === "downloading")
const canDefer = computed(() =>
  ["available", "downloaded"].includes(props.dialog.phase)
)
const isSuccessful = computed(() =>
  ["downloaded", "not-available"].includes(props.dialog.phase)
)

// 下载中关闭弹窗改为最小化到右下角，不中断下载
function handleModalClose() {
  if (isMinimizable.value) {
    emit("minimize")
    return
  }
  emit("close")
}

// 悬浮条标题精简展示状态与版本号
const floatTitle = computed(() => {
  const version = props.dialog.version ? `v${props.dialog.version}` : ""
  if (props.dialog.phase === "downloading") {
    return version ? `正在下载 ${version}` : "正在下载更新"
  }
  if (props.dialog.phase === "downloaded") {
    return version ? `${version} 已就绪` : "更新已就绪"
  }
  if (["installing", "installer-opened"].includes(props.dialog.phase)) {
    return "正在安装更新…"
  }
  if (props.dialog.phase === "error") {
    return "更新失败"
  }
  return updateTitle.value
})

// 用状态图标区分下载、完成和异常。
const updateIcon = computed(() => {
  if (isSuccessful.value) return CircleCheck
  if (props.dialog.phase === "error") return CircleAlert
  if (["available", "downloading"].includes(props.dialog.phase))
    return CloudDownload
  if (isRunning.value) return RotateCw
  return Info
})

const updateTitle = computed(() => {
  const titleMap = {
    checking: "正在检查更新",
    available: "发现新版本",
    downloading: "正在下载更新",
    downloaded: "更新已下载",
    installing: "正在安装更新",
    "installer-opened": "正在静默安装",
    "not-available": "当前已是最新版本",
    unconfigured: "缺少更新配置",
    "dev-disabled": "开发模式无法完整检查更新",
    error: "更新失败"
  }

  return titleMap[props.dialog.phase] || "检查更新"
})

const updateMessage = computed(() => {
  const { phase, message, version } = props.dialog
  if (phase === "available") return "下载完成后，可选择何时重启应用。"
  if (
    phase === "downloaded" &&
    (!message || message === `新版本 ${version} 已下载完成。`)
  ) {
    return "重启应用后即可使用新版本。"
  }
  // 保留准备下载、安装和错误详情，省去与标题或版本标签重复的消息。
  if (
    message === `${updateTitle.value}。` ||
    (phase === "downloading" &&
      message?.replace(/。$/, "") === `正在下载新版本 ${version}`)
  ) {
    return ""
  }
  return message
})

const releaseNotes = computed(() => {
  const notes = (props.dialog.releaseNotes || "").trim()
  // 发布说明首行包含版本号时，省去与弹窗标题重复的发布标题。
  const [heading] = notes.split(/\r?\n/, 1)
  return heading === `## ${props.dialog.version} 变更说明`
    ? notes.slice(heading.length).trimStart()
    : notes
})

const updatePercent = computed(() =>
  Math.min(100, Math.max(0, Number(props.dialog.percent || 0)))
)

const updateTransferText = computed(() => {
  const { transferred, total } = props.dialog
  if (!total) {
    return transferred
      ? `已下载 ${formatUpdateBytes(transferred)}`
      : "正在获取下载进度"
  }

  return `${formatUpdateBytes(transferred)} / ${formatUpdateBytes(total)}`
})

function formatUpdateBytes(value) {
  const size = Number(value || 0)

  if (size >= 1024 * 1024) {
    return `${(size / 1024 / 1024).toFixed(1)} MB`
  }

  if (size >= 1024) {
    return `${(size / 1024).toFixed(1)} KB`
  }

  return `${size} B`
}
</script>

<style scoped lang="less">
.app-update-modal {
  --update-edge: clamp(10px, 4vw, 24px);
  --update-inset: clamp(14px, 4vw, 24px);
  z-index: 82;
  padding: var(--update-edge);

  :deep(.base-modal__backdrop) {
    background: rgba(15, 23, 42, 0.34);
    backdrop-filter: blur(3px);
  }

  :deep(.base-modal-frame) {
    width: min(100%, 600px);
  }

  :deep(.base-modal__panel) {
    width: 100%;
    max-height: calc(100vh - 2 * var(--update-edge));
    border-radius: 14px;
    box-shadow: 0 20px 56px rgba(15, 23, 42, 0.24);
  }

  :deep(.base-modal__header) {
    flex-shrink: 0;
    padding: 0;
  }

  :deep(.base-modal__content) {
    padding: 0;
  }

  .app-update-banner {
    display: grid;
    width: 100%;
    grid-template-columns: auto minmax(0, 1fr) auto;
    align-items: start;
    gap: clamp(8px, 2.5vw, 14px);
    padding: 20px var(--update-inset);
    background: linear-gradient(
      145deg,
      var(--color-primary-soft),
      var(--color-panel) 85%
    );

    .app-update-mark {
      display: grid;
      width: clamp(38px, 10vw, 48px);
      aspect-ratio: 1;
      place-items: center;
      border: 1px solid var(--color-info-line);
      border-radius: 12px;
      background: var(--color-primary-soft);
      color: var(--color-primary);

      &.is-success {
        border-color: var(--color-success-line);
        background: var(--color-success-soft);
        color: var(--color-success);
      }

      &.is-error {
        border-color: var(--color-danger-line);
        background: var(--color-danger-soft);
        color: var(--color-danger);
      }
    }

    .app-update-summary {
      align-self: center;
      overflow-wrap: anywhere;

      .app-update-title-row {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 4px 10px;

        .app-update-heading {
          margin: 0;
          color: var(--color-text);
          font-size: clamp(var(--font-size-lg), 4.5vw, var(--font-size-xl));
          line-height: 1.3;
        }

        .app-update-version {
          max-width: 100%;
          padding: 2px 8px;
          border: 1px solid var(--color-info-line);
          border-radius: 6px;
          background: var(--color-panel);
          color: var(--color-primary);
          font-size: var(--font-size-sm);
          font-variant-numeric: tabular-nums;
          line-height: 1.3;
        }
      }

      .app-update-message {
        max-height: min(8em, 24vh);
        margin: 5px 0 0;
        overflow: auto;
        color: var(--color-text-muted);
        font-size: var(--font-size-sm);
        line-height: 1.5;
      }
    }

    .app-update-icon-button {
      display: grid;
      width: 34px;
      height: 34px;
      place-items: center;
      border: 1px solid transparent;
      border-radius: 8px;
      background: transparent;
      color: var(--color-text-muted);
      cursor: pointer;

      &:focus-visible {
        outline: 2px solid var(--color-primary);
        outline-offset: 2px;
      }

      &:hover:not(:disabled) {
        border-color: var(--color-line);
        background: var(--color-panel);
        color: var(--color-text);
      }

      &:disabled {
        cursor: default;
        opacity: 0.5;
      }
    }
  }

  .app-update-changelog {
    display: flex;
    min-height: 0;
    flex-direction: column;
    border-top: 1px solid var(--color-line);

    .app-update-notes-title {
      margin: 0;
      padding: 12px var(--update-inset) 4px;
      color: var(--color-text-muted);
      font-size: var(--font-size-sm);
    }

    .app-update-notes {
      min-height: 0;
      max-height: 400px;
      padding: 8px var(--update-inset) 16px;
      overflow: auto;
      overscroll-behavior: contain;
      scrollbar-gutter: stable;

      &:focus-visible {
        outline: 2px solid var(--color-primary);
        outline-offset: -2px;
      }

      .app-update-notes-content {
        color: var(--color-text);
        font-size: var(--font-size-sm);
        line-height: 1.65;

        :deep(h3) {
          margin-bottom: 0.3em;
          color: var(--color-text);
        }

        :deep(li) {
          color: var(--color-text-muted);
        }

        :deep(li::marker) {
          color: var(--color-primary);
        }
      }
    }
  }

  .app-update-progress {
    display: grid;
    gap: 10px;
    padding: 14px var(--update-inset) 20px;
    border-top: 1px solid var(--color-line);

    .app-update-progress-head {
      display: flex;
      justify-content: space-between;
      gap: 12px;
      color: var(--color-text-muted);
      font-size: var(--font-size-sm);
      font-variant-numeric: tabular-nums;

      .app-update-percent {
        color: var(--color-primary);
      }
    }

    .app-update-progress-track {
      height: 8px;
      overflow: hidden;
      border-radius: 999px;
      background: var(--color-primary-soft);

      .app-update-progress-bar {
        height: 100%;
        border-radius: inherit;
        background: var(--color-primary-solid);

        &.is-indeterminate {
          width: 36%;
          animation: app-update-indeterminate 1.45s ease-in-out infinite;

          @media (prefers-reduced-motion: reduce) {
            animation: none;
          }
        }
      }
    }
  }

  .app-update-footer {
    display: flex;
    flex-shrink: 0;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 8px;
    padding: 12px var(--update-inset);
    border-top: 1px solid var(--color-line);
    background: var(--color-panel-soft);

    .app-update-button {
      display: inline-flex;
      min-width: 84px;
      min-height: 38px;
      align-items: center;
      justify-content: center;
      gap: 7px;
      padding: 7px 14px;
      border: 1px solid var(--color-line-strong);
      border-radius: 8px;
      background: var(--color-panel);
      color: var(--color-text);
      cursor: pointer;
      font: inherit;
      font-size: var(--font-size-sm);

      &:focus-visible {
        outline: 2px solid var(--color-primary);
        outline-offset: 2px;
      }

      &:hover {
        border-color: var(--color-primary);
        color: var(--color-primary);
      }

      &.app-update-primary-button {
        border-color: var(--color-primary-solid);
        background: var(--color-primary-solid);
        color: #fff;

        &:hover {
          filter: brightness(1.1);
        }
      }
    }
  }
}

.app-update-float {
  position: fixed;
  right: 20px;
  bottom: 20px;
  z-index: 82;
  display: flex;
  width: 320px;
  max-width: calc(100vw - 32px);
  flex-direction: column;
  gap: 8px;
  padding: 12px 14px;
  border: 1px solid var(--color-line);
  border-radius: 12px;
  background: var(--color-panel);
  box-shadow: 0 12px 32px rgba(15, 23, 42, 0.16);

  .app-update-float-head {
    display: flex;
    align-items: center;
    gap: 10px;

    .app-update-float-mark {
      display: grid;
      flex: none;
      width: 30px;
      height: 30px;
      place-items: center;
      border: 1px solid var(--color-info-line);
      border-radius: 8px;
      background: var(--color-primary-soft);
      color: var(--color-primary);

      &.is-success {
        border-color: var(--color-success-line);
        background: var(--color-success-soft);
        color: var(--color-success);
      }

      &.is-error {
        border-color: var(--color-danger-line);
        background: var(--color-danger-soft);
        color: var(--color-danger);
      }
    }

    .app-update-float-info {
      display: flex;
      min-width: 0;
      flex: 1;
      flex-direction: column;
      gap: 2px;
      cursor: pointer;

      .app-update-float-title-row {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 8px;

        .app-update-float-title {
          overflow: hidden;
          color: var(--color-text);
          font-size: var(--font-size-sm);
          text-overflow: ellipsis;
          white-space: nowrap;
        }

        .app-update-float-percent {
          flex: none;
          color: var(--color-primary);
          font-size: var(--font-size-xs);
          font-variant-numeric: tabular-nums;
        }
      }

      .app-update-float-sub {
        color: var(--color-text-muted);
        font-size: var(--font-size-xs);
        font-variant-numeric: tabular-nums;
      }
    }

    .app-update-float-actions {
      display: flex;
      flex: none;
      align-items: center;
      gap: 4px;

      .app-update-float-restart {
        display: inline-flex;
        height: 28px;
        align-items: center;
        justify-content: center;
        gap: 5px;
        padding: 0 10px;
        border: 1px solid var(--color-primary-solid);
        border-radius: 7px;
        background: var(--color-primary-solid);
        color: #ffffff;
        font: inherit;
        font-size: var(--font-size-xs);
        line-height: 1;
        white-space: nowrap;
        cursor: pointer;

        &:hover {
          filter: brightness(1.06);
        }

        .app-update-float-btn-label {
          display: inline-flex;
          align-items: center;
          line-height: 1;
        }
      }

      .app-update-float-icon-btn {
        display: grid;
        width: 26px;
        height: 26px;
        padding: 0;
        place-items: center;
        border: 1px solid transparent;
        border-radius: 6px;
        background: transparent;
        color: var(--color-text-muted);
        cursor: pointer;

        &:hover {
          border-color: var(--color-line);
          background: var(--color-panel-soft);
          color: var(--color-text);
        }
      }
    }
  }

  .app-update-float-track {
    height: 6px;
    overflow: hidden;
    border-radius: 999px;
    background: var(--color-primary-soft);

    .app-update-float-bar {
      height: 100%;
      border-radius: inherit;
      background: var(--color-primary-solid);
      transition: width 0.2s ease;

      &.is-indeterminate {
        width: 36%;
        animation: app-update-indeterminate 1.45s ease-in-out infinite;
      }
    }
  }
}

@keyframes app-update-indeterminate {
  from {
    transform: translateX(-100%);
  }
  to {
    transform: translateX(280%);
  }
}
</style>
