<template>
  <section class="local-model-extension">
    <div class="extension-card">
      <div class="extension-icon"><BrainCircuit :size="24" /></div>
      <div class="extension-copy">
        <h3 class="extension-title">本地大模型</h3>
        <p class="extension-description">
          按需下载模型，管理本地文件与磁盘空间，模型不随应用安装。
        </p>
      </div>
      <button class="model-button" type="button" @click="openManager">
        <HardDrive :size="15" /><span class="btn-label">模型列表</span>
      </button>
    </div>

    <BaseModal v-if="showManager" class="model-modal" @close="closeManager">
      <template #header>
        <div class="manager-header-main">
          <div class="manager-brand">
            <div class="manager-brand-icon"><BrainCircuit :size="18" /></div>
            <h2 class="manager-title">本地大模型</h2>
          </div>
          <div class="storage-pills" aria-live="polite">
            <span class="storage-pill">
              <HardDrive :size="13" />
              <span class="pill-text"
                >占用 {{ ready ? formatBytes(snapshot.usedBytes) : "—" }}</span
              >
            </span>
            <span class="storage-pill accent-pill">
              <Layers :size="13" />
              <span class="pill-text"
                >已下载 {{ snapshot.installedCount }} /
                {{ snapshot.models.length }}</span
              >
            </span>
          </div>
        </div>
        <div class="manager-header-actions">
          <button
            class="model-button"
            type="button"
            :disabled="refreshing"
            @click="load(true)"
          >
            <RefreshCw :size="14" :class="{ 'is-spinning': refreshing }" />
            <span class="btn-label">{{ refreshing ? "刷新中…" : "刷新" }}</span>
          </button>
          <button
            class="manager-close"
            type="button"
            aria-label="关闭模型列表"
            @click="closeManager"
          >
            <X :size="16" />
          </button>
        </div>
      </template>

      <div class="model-manager">
        <div v-if="!ready" class="manager-empty" role="status">
          <div class="empty-icon"><BrainCircuit :size="28" /></div>
          <p class="empty-text">
            {{
              error
                ? "模型列表读取失败，请点击右上角刷新重试。"
                : "正在读取本地模型…"
            }}
          </p>
        </div>

        <div v-else class="manager-workspace">
          <aside class="model-sidebar">
            <div class="filter-tabs" role="tablist" aria-label="模型状态筛选">
              <button
                v-for="tab in filterTabs"
                :key="tab.id"
                class="filter-tab"
                :class="{ 'is-active': activeFilter === tab.id }"
                type="button"
                role="tab"
                :aria-selected="activeFilter === tab.id"
                @click="selectFilter(tab.id)"
              >
                <span class="tab-label">{{ tab.label }}</span>
                <span class="tab-count">{{ tab.count }}</span>
              </button>
            </div>

            <div v-if="filteredModels.length" class="sidebar-list">
              <button
                v-for="model in filteredModels"
                :key="model.id"
                class="sidebar-item"
                :class="{ 'is-selected': activeModel?.id === model.id }"
                type="button"
                @click="selectModel(model.id)"
              >
                <div class="item-top">
                  <span
                    class="status-dot"
                    :class="phaseClass(model.phase)"
                  ></span>
                  <span class="item-name">{{ model.name }}</span>
                  <span class="item-badge" :class="phaseClass(model.phase)">
                    {{
                      isActive(model)
                        ? `${model.percent.toFixed(0)}%`
                        : phaseLabels[model.phase] || model.phase
                    }}
                  </span>
                </div>
                <div class="item-meta">
                  <span class="item-format">{{ model.format }}</span>
                  <span class="item-size">{{
                    formatBytes(model.downloadBytes)
                  }}</span>
                </div>
                <div
                  v-if="isActive(model) || model.phase === 'paused'"
                  class="item-progress-track"
                >
                  <div
                    class="item-progress-fill"
                    :class="phaseClass(model.phase)"
                    :style="{
                      width: `${Math.min(100, Math.max(0, model.percent || 0))}%`
                    }"
                  ></div>
                </div>
              </button>
            </div>
            <div v-else class="sidebar-empty">当前筛选下暂无模型</div>
          </aside>

          <section v-if="activeModel" class="model-detail">
            <div class="detail-hero">
              <div class="hero-header">
                <div class="hero-title-group">
                  <h3 class="hero-name">{{ activeModel.name }}</h3>
                  <span class="hero-publisher">{{
                    activeModel.publisher
                  }}</span>
                </div>
                <span
                  class="status-pill"
                  :class="phaseClass(activeModel.phase)"
                >
                  {{ phaseLabels[activeModel.phase] || activeModel.phase }}
                </span>
              </div>

              <p class="hero-description">{{ activeModel.description }}</p>

              <div class="hero-chips">
                <span class="meta-chip">{{ activeModel.format }}</span>
                <span class="meta-chip">{{ activeModel.license }}</span>
                <span class="meta-chip"
                  >完整 {{ formatBytes(activeModel.downloadBytes) }}</span
                >
                <span class="meta-chip"
                  >本地占用 {{ formatBytes(activeModel.usedBytes) }}</span
                >
              </div>

              <div class="hero-toolbar">
                <label class="source-field">
                  <span class="source-label">下载源</span>
                  <select
                    :value="
                      sources[activeModel.id] || activeModel.sources[0]?.id
                    "
                    class="source-select"
                    :aria-label="`${activeModel.name} 下载源`"
                    :disabled="isActive(activeModel) || Boolean(pending)"
                    @change="sources[activeModel.id] = $event.target.value"
                  >
                    <option
                      v-for="source in activeModel.sources"
                      :key="source.id"
                      :value="source.id"
                    >
                      {{ source.name }}
                    </option>
                  </select>
                </label>

                <div class="toolbar-actions">
                  <button
                    v-if="isActive(activeModel)"
                    class="model-button warning-button"
                    type="button"
                    :disabled="
                      Boolean(pending) || activeModel.phase === 'cancelling'
                    "
                    @click="perform('cancel', activeModel)"
                  >
                    <Pause :size="14" />
                    <span class="btn-label">{{
                      activeModel.phase === "cancelling"
                        ? "暂停中…"
                        : "暂停下载"
                    }}</span>
                  </button>
                  <button
                    v-else-if="activeModel.phase !== 'downloaded'"
                    class="model-button primary-button"
                    type="button"
                    :disabled="
                      Boolean(pending) || !activeModel.compatibility?.allowed
                    "
                    :title="
                      activeModel.compatibility?.allowed
                        ? ''
                        : '当前暂不满足下载条件，请查看下方检测项'
                    "
                    @click="perform('download', activeModel)"
                  >
                    <Download :size="14" />
                    <span class="btn-label">{{
                      pending === "download" && pendingId === activeModel.id
                        ? "准备中…"
                        : activeModel.usedBytes
                          ? "继续下载"
                          : "下载模型"
                    }}</span>
                  </button>
                  <button
                    v-if="activeModel.phase === 'downloaded'"
                    class="model-button"
                    type="button"
                    :disabled="Boolean(pending)"
                    @click="perform('validate', activeModel)"
                  >
                    <FileCheck :size="14" />
                    <span class="btn-label">{{
                      pending === "validate" && pendingId === activeModel.id
                        ? "校验中…"
                        : "运行校验"
                    }}</span>
                  </button>
                  <button
                    v-if="activeModel.usedBytes > 0"
                    class="model-button danger-button"
                    type="button"
                    :disabled="isActive(activeModel) || Boolean(pending)"
                    @click="deleteId = activeModel.id"
                  >
                    <Trash2 :size="14" />
                    <span class="btn-label">删除</span>
                  </button>
                </div>
              </div>

              <div
                v-if="deleteId === activeModel.id"
                class="delete-confirm"
                role="alert"
              >
                <span class="confirm-copy">
                  删除 {{ activeModel.name }} 的全部模型与缓存文件，释放
                  {{ formatBytes(activeModel.usedBytes) }}？
                </span>
                <div class="confirm-actions">
                  <button
                    class="model-button"
                    type="button"
                    :disabled="Boolean(pending)"
                    @click="deleteId = ''"
                  >
                    <span class="btn-label">取消</span>
                  </button>
                  <button
                    class="model-button danger-solid-button"
                    type="button"
                    :disabled="Boolean(pending) || isActive(activeModel)"
                    @click="perform('delete', activeModel)"
                  >
                    <span class="btn-label">{{
                      pending === "delete" && pendingId === activeModel.id
                        ? "删除中…"
                        : "确认删除"
                    }}</span>
                  </button>
                </div>
              </div>
            </div>

            <div
              v-if="
                isActive(activeModel) ||
                activeModel.phase === 'paused' ||
                activeModel.phase === 'error'
              "
              class="detail-card progress-card"
            >
              <div class="progress-header" aria-live="polite">
                <span class="progress-stage">{{
                  activeModel.phase === "verifying"
                    ? `正在校验 ${activeModel.currentFile}`
                    : activeModel.phase === "error"
                      ? activeModel.error || "下载失败，请切换下载源或重试"
                      : `${formatBytes(activeModel.downloadedBytes)} / ${formatBytes(activeModel.downloadBytes)}`
                }}</span>
                <span
                  class="progress-percent"
                  :class="phaseClass(activeModel.phase)"
                >
                  {{ activeModel.percent.toFixed(1) }}%
                </span>
              </div>
              <div class="progress-track">
                <div
                  class="progress-fill"
                  :class="phaseClass(activeModel.phase)"
                  :style="{
                    width: `${Math.min(100, Math.max(0, activeModel.percent || 0))}%`
                  }"
                ></div>
              </div>
            </div>

            <div class="detail-card" aria-live="polite">
              <div class="card-header">
                <div class="card-title-group">
                  <ShieldCheck :size="15" />
                  <h4 class="card-title">运行环境检测</h4>
                </div>
                <span
                  class="card-summary-pill"
                  :class="
                    activeModel.compatibility?.allowed
                      ? 'is-complete'
                      : 'is-error'
                  "
                >
                  {{
                    activeModel.compatibility?.allowed
                      ? "满足下载条件"
                      : activeModel.compatibility
                        ? "暂不满足下载条件"
                        : "尚未完成检测"
                  }}
                </span>
              </div>

              <div class="check-list">
                <div
                  v-for="check in activeModel.compatibility?.checks"
                  :key="check.label"
                  class="check-row"
                >
                  <span class="check-label">{{ check.label }}</span>
                  <span class="check-detail">{{ check.detail }}</span>
                  <span
                    class="check-pill"
                    :class="
                      check.advisory
                        ? 'is-advisory'
                        : check.passed == null
                          ? 'is-unknown'
                          : check.passed
                            ? 'is-passed'
                            : 'is-failed'
                    "
                  >
                    {{
                      check.advisory
                        ? "仅供参考"
                        : check.passed == null
                          ? "缺少配置"
                          : check.passed
                            ? "通过"
                            : "未通过"
                    }}
                  </span>
                </div>
              </div>

              <div
                v-if="activeModel.phase === 'downloaded'"
                class="validation-footer"
              >
                <span
                  class="validation-detail"
                  :class="{
                    'is-failed':
                      activeModel.compatibility?.validation?.passed === false
                  }"
                >
                  {{
                    activeModel.compatibility?.validation?.detail ||
                    "下载后可进行本机运行校验"
                  }}
                </span>
                <span
                  v-if="activeModel.compatibility?.validation?.checkedAt"
                  class="validation-time"
                >
                  上次校验
                  {{
                    formatDateTime(
                      activeModel.compatibility.validation.checkedAt
                    )
                  }}
                </span>
              </div>
            </div>

            <div class="detail-card">
              <div class="card-header">
                <div class="card-title-group">
                  <FolderCheck :size="15" />
                  <h4 class="card-title">模型文件</h4>
                </div>
                <span class="card-count-text">
                  已校验
                  {{ activeModel.files.filter((file) => file.verified).length }}
                  / {{ activeModel.files.length }}
                </span>
              </div>

              <div class="file-list">
                <div
                  v-for="file in activeModel.files"
                  :key="file.name"
                  class="file-row"
                >
                  <FileCheck
                    v-if="file.verified"
                    :size="15"
                    class="file-icon-verified"
                  />
                  <FileDown v-else :size="15" class="file-icon-pending" />
                  <span class="file-name">{{ file.name }}</span>
                  <span
                    class="file-state"
                    :class="{ 'is-verified': file.verified }"
                  >
                    {{
                      file.verified
                        ? "已校验"
                        : file.localBytes === file.bytes
                          ? "待校验"
                          : file.cachedBytes
                            ? `已缓存 ${formatBytes(file.cachedBytes)}`
                            : "未下载"
                    }}
                  </span>
                  <span class="file-size">{{ formatBytes(file.bytes) }}</span>
                </div>
              </div>
            </div>
          </section>

          <div v-else class="detail-empty">请选择左侧模型查看详情</div>
        </div>
      </div>
    </BaseModal>
  </section>
</template>

<script setup>
import { computed, onBeforeUnmount, ref } from "vue"
import {
  BrainCircuit,
  Download,
  FileCheck,
  FileDown,
  FolderCheck,
  HardDrive,
  Layers,
  Pause,
  RefreshCw,
  ShieldCheck,
  Trash2,
  X
} from "lucide-vue-next"
import BaseModal from "@/components/BaseModal.vue"
import { localModelsApi } from "@/api/modules/local-models"
import { subscribeReady } from "@/api/request"
import { createMessage } from "@/utils/message"
import { formatDateTime } from "@/utils/formatters"

const showManager = ref(false)
const ready = ref(false)
const refreshing = ref(false)
const pending = ref("")
const error = ref("")
const deleteId = ref("")
const selectedId = ref("")
const activeFilter = ref("all")
// 每个模型维护自己的下载源，避免将 OCR 官方仓库用于翻译权重。
const sources = ref({})
const pendingId = ref("")
const snapshot = ref({
  models: [],
  usedBytes: 0,
  installedCount: 0,
  storagePath: ""
})
const phaseLabels = {
  "not-downloaded": "未下载",
  downloading: "下载中",
  verifying: "校验中",
  cancelling: "暂停中",
  paused: "未完成",
  downloaded: "已下载",
  error: "下载失败"
}
let unlisten
let disposed = false
let sequence = 0
let lastDownloadError = ""

const filterTabs = computed(() => {
  const models = snapshot.value.models
  const downloaded = models.filter(
    (model) => model.phase === "downloaded"
  ).length
  return [
    { id: "all", label: "全部", count: models.length },
    { id: "downloaded", label: "已下载", count: downloaded },
    { id: "pending", label: "未下载", count: models.length - downloaded }
  ]
})

const filteredModels = computed(() => {
  const models = snapshot.value.models
  if (activeFilter.value === "downloaded") {
    return models.filter((model) => model.phase === "downloaded")
  }
  if (activeFilter.value === "pending") {
    return models.filter((model) => model.phase !== "downloaded")
  }
  return models
})

const activeModel = computed(() => {
  const list = filteredModels.value
  return list.find((model) => model.id === selectedId.value) || list[0] || null
})

function formatBytes(value) {
  const bytes = Number(value || 0)
  if (bytes < 1024) return `${bytes} B`
  const units = ["KiB", "MiB", "GiB", "TiB"]
  const index = Math.min(
    Math.floor(Math.log(bytes) / Math.log(1024)) - 1,
    units.length - 1
  )
  return `${(bytes / 1024 ** (index + 1)).toFixed(2)} ${units[index]}`
}

function isActive(model) {
  return ["downloading", "verifying", "cancelling"].includes(model.phase)
}

function phaseClass(phase) {
  if (phase === "downloaded") return "is-complete"
  if (phase === "error") return "is-error"
  if (phase === "paused") return "is-paused"
  if (["downloading", "verifying", "cancelling"].includes(phase))
    return "is-active"
  return "is-idle"
}

function selectModel(id) {
  selectedId.value = id
  deleteId.value = ""
}

function selectFilter(id) {
  activeFilter.value = id
  deleteId.value = ""
  const list = filteredModels.value
  if (list.length && !list.some((model) => model.id === selectedId.value)) {
    selectedId.value = list[0].id
  }
}

async function load(manual = false) {
  const current = ++sequence
  if (manual) refreshing.value = true
  try {
    const result = await localModelsApi.list()
    // 事件刷新和手动刷新可能交错，只接受最新一次读取。
    if (disposed || current !== sequence || !showManager.value) return
    snapshot.value = result
    ready.value = true
    if (!selectedId.value && result.models.length) {
      selectedId.value = result.models[0].id
    }
    const downloadError = result.models
      .filter((model) => model.phase === "error")
      .map((model) => model.error)
      .filter(Boolean)
      .join("\n")
    // 下载在后台执行，失败通过统一消息提示展示，同一次失败不随进度刷新重复弹出。
    if (downloadError && downloadError !== lastDownloadError) {
      createMessage.error(downloadError)
    }
    lastDownloadError = downloadError
    if (manual) error.value = ""
  } catch (cause) {
    if (!disposed && current === sequence) {
      const message = String(cause)
      if (manual || error.value !== message) createMessage.error(message)
      error.value = message
    }
  } finally {
    if (manual) refreshing.value = false
  }
}

async function openManager() {
  if (showManager.value) return
  showManager.value = true
  error.value = ""
  try {
    // 先注册监听，再开始读取和下载，避免遗漏第一个进度通知。
    if (!unlisten) {
      const stop = await subscribeReady("local-models:changed", () => {
        if (showManager.value) load()
      })
      if (disposed) return stop()
      unlisten = stop
    }
    await load(true)
  } catch (cause) {
    if (!disposed) {
      error.value = String(cause)
      createMessage.error(error.value)
    }
  }
}

function closeManager() {
  showManager.value = false
  deleteId.value = ""
  sequence++
}

async function perform(action, model) {
  if (pending.value) return
  // 检测未通过时保留暂停和删除操作，下载入口仍由后端重新校验。
  if (action === "download" && !model.compatibility?.allowed) return
  pending.value = action
  pendingId.value = model.id
  error.value = ""
  try {
    if (action === "download") {
      lastDownloadError = ""
      await localModelsApi.download({
        id: model.id,
        source: sources.value[model.id] || model.sources[0]?.id
      })
    } else {
      const result = await localModelsApi[action](model.id)
      if (action === "validate" && result.passed === false) {
        createMessage.error(result.detail)
      }
    }
    deleteId.value = ""
  } catch (cause) {
    if (!disposed) {
      error.value = String(cause)
      createMessage.error(error.value)
    }
  } finally {
    pending.value = ""
    pendingId.value = ""
    if (!disposed && showManager.value) await load()
  }
}

onBeforeUnmount(() => {
  disposed = true
  sequence++
  unlisten?.()
})
</script>

<style scoped lang="less">
.local-model-extension {
  --lm-accent: #2563eb;
  --lm-accent-hover: #1d4ed8;
  --lm-accent-soft: rgba(37, 99, 235, 0.09);
  --lm-accent-border: rgba(37, 99, 235, 0.28);
  --lm-teal: #0d9488;
  --lm-teal-soft: rgba(13, 148, 136, 0.11);
  --lm-teal-border: rgba(13, 148, 136, 0.26);
  --lm-amber: #d97706;
  --lm-amber-soft: rgba(217, 119, 6, 0.11);
  --lm-amber-border: rgba(217, 119, 6, 0.28);
  --lm-rose: #e11d48;
  --lm-rose-hover: #be123c;
  --lm-rose-soft: rgba(225, 29, 72, 0.09);
  --lm-rose-border: rgba(225, 29, 72, 0.28);

  .model-button {
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    gap: 6px;
    padding: 8px 12px;
    border: 1px solid var(--color-line);
    border-radius: 8px;
    background: var(--color-panel);
    color: var(--color-text);
    font-size: 13px;
    cursor: pointer;
    transition:
      background-color 0.15s ease,
      border-color 0.15s ease,
      color 0.15s ease;

    :deep(.lucide) {
      display: block;
      flex: none;
      transform: translateY(-1px);
    }

    .is-spinning {
      animation: lm-spin 0.9s linear infinite;
    }

    .btn-label {
      line-height: 1;
    }

    &:hover:not(:disabled) {
      border-color: var(--lm-accent-border);
      background: var(--color-panel-soft);
    }

    &:disabled {
      opacity: 0.55;
      cursor: not-allowed;
    }

    &.primary-button {
      border-color: var(--lm-accent);
      background: var(--lm-accent);
      color: #fff;

      &:hover:not(:disabled) {
        border-color: var(--lm-accent-hover);
        background: var(--lm-accent-hover);
      }
    }

    &.warning-button {
      border-color: var(--lm-amber-border);
      background: var(--lm-amber-soft);
      color: var(--lm-amber);
    }

    &.danger-button {
      border-color: var(--lm-rose-border);
      background: var(--lm-rose-soft);
      color: var(--lm-rose);
    }

    &.danger-solid-button {
      border-color: var(--lm-rose);
      background: var(--lm-rose);
      color: #fff;

      &:hover:not(:disabled) {
        border-color: var(--lm-rose-hover);
        background: var(--lm-rose-hover);
      }
    }
  }

  .extension-card {
    display: flex;
    align-items: center;
    gap: 18px;
    padding: 22px 28px;
    border: 1px solid var(--color-line);
    border-radius: 16px;
    background: var(--color-panel);
    box-shadow: 0 1px 3px rgba(0, 0, 0, 0.03);

    .extension-icon {
      display: flex;
      width: 52px;
      height: 52px;
      flex: none;
      align-items: center;
      justify-content: center;
      border-radius: 14px;
      background: var(--lm-accent-soft);
      color: var(--lm-accent);
    }

    .extension-copy {
      min-width: 0;
      flex: 1;

      .extension-title {
        margin: 0 0 4px;
        font-size: var(--font-size-base);
      }

      .extension-description {
        margin: 0;
        color: var(--color-text-muted);
        font-size: 13px;
        line-height: 1.5;
      }
    }
  }

  .model-modal {
    :deep(.base-modal__panel) {
      display: flex;
      width: 960px;
      max-width: calc(100vw - 48px);
      height: 640px;
      max-height: calc(100vh - 56px);
      flex-direction: column;
      overflow: hidden;
    }

    :deep(.base-modal__header) {
      flex-shrink: 0;
      align-items: center;
      gap: 12px;
      padding: 14px 20px;
      border-bottom: 1px solid var(--color-line);
      background: var(--color-panel);
    }

    :deep(.base-modal__body) {
      display: flex;
      min-height: 0;
      flex: 1;
      padding: 0;
      overflow: hidden;
    }

    .manager-header-main {
      display: flex;
      min-width: 0;
      flex: 1;
      align-items: center;
      gap: 16px;

      .manager-brand {
        display: flex;
        flex: none;
        align-items: center;
        gap: 10px;

        .manager-brand-icon {
          display: flex;
          width: 32px;
          height: 32px;
          flex: none;
          align-items: center;
          justify-content: center;
          border-radius: 9px;
          background: var(--lm-accent-soft);
          color: var(--lm-accent);
        }

        .manager-title {
          margin: 0;
          font-size: var(--font-size-lg);
          line-height: 1;
        }
      }

      .storage-pills {
        display: flex;
        align-items: center;
        gap: 8px;

        .storage-pill {
          display: inline-flex;
          align-items: center;
          gap: 6px;
          padding: 6px 10px;
          border: 1px solid var(--color-line);
          border-radius: 999px;
          background: var(--color-panel-soft);
          color: var(--color-text-muted);
          font-size: 12px;

          :deep(.lucide) {
            display: block;
            flex: none;
            transform: translateY(-1px);
          }

          .pill-text {
            line-height: 1;
          }

          &.accent-pill {
            border-color: var(--lm-accent-border);
            background: var(--lm-accent-soft);
            color: var(--lm-accent);
          }
        }
      }
    }

    .manager-header-actions {
      display: flex;
      flex: none;
      align-items: center;
      gap: 8px;

      .manager-close {
        display: inline-flex;
        width: 32px;
        height: 32px;
        flex: none;
        align-items: center;
        justify-content: center;
        border: 1px solid var(--color-line);
        border-radius: 8px;
        background: var(--color-panel);
        color: var(--color-text-muted);
        cursor: pointer;

        &:hover {
          background: var(--color-panel-soft);
          color: var(--color-text);
        }
      }
    }

    .model-manager {
      display: flex;
      min-width: 0;
      min-height: 0;
      flex: 1;

      .manager-empty {
        display: flex;
        flex: 1;
        flex-direction: column;
        align-items: center;
        justify-content: center;
        gap: 12px;
        color: var(--color-text-muted);

        .empty-icon {
          display: flex;
          width: 56px;
          height: 56px;
          align-items: center;
          justify-content: center;
          border-radius: 16px;
          background: var(--lm-accent-soft);
          color: var(--lm-accent);
        }

        .empty-text {
          margin: 0;
          font-size: 13px;
        }
      }

      .manager-workspace {
        display: flex;
        min-width: 0;
        min-height: 0;
        flex: 1;

        .model-sidebar {
          display: flex;
          width: 284px;
          flex: none;
          flex-direction: column;
          border-right: 1px solid var(--color-line);
          background: var(--color-panel-soft);

          .filter-tabs {
            display: flex;
            flex: none;
            gap: 6px;
            padding: 12px;
            border-bottom: 1px solid var(--color-line);

            .filter-tab {
              display: inline-flex;
              flex: 1;
              align-items: center;
              justify-content: center;
              gap: 5px;
              padding: 6px 8px;
              border: 1px solid transparent;
              border-radius: 8px;
              background: transparent;
              color: var(--color-text-muted);
              font-size: 12px;
              cursor: pointer;
              transition:
                background-color 0.15s ease,
                color 0.15s ease,
                border-color 0.15s ease;

              .tab-label {
                line-height: 1;
              }

              .tab-count {
                padding: 2px 5px;
                border-radius: 999px;
                background: var(--color-line);
                color: var(--color-text-muted);
                font-size: 11px;
                line-height: 1;
              }

              &:hover {
                color: var(--color-text);
              }

              &.is-active {
                border-color: var(--lm-accent-border);
                background: var(--color-panel);
                color: var(--lm-accent);

                .tab-count {
                  background: var(--lm-accent-soft);
                  color: var(--lm-accent);
                }
              }
            }
          }

          .sidebar-list {
            display: flex;
            min-height: 0;
            flex: 1;
            flex-direction: column;
            gap: 8px;
            padding: 12px;
            overflow-y: auto;

            .sidebar-item {
              display: flex;
              width: 100%;
              flex: none;
              flex-direction: column;
              gap: 8px;
              padding: 12px;
              border: 1px solid transparent;
              border-radius: 12px;
              background: var(--color-panel);
              color: var(--color-text);
              text-align: left;
              cursor: pointer;
              transition:
                border-color 0.15s ease,
                background-color 0.15s ease,
                box-shadow 0.15s ease;

              &:hover {
                border-color: var(--color-line);
              }

              &.is-selected {
                border-color: var(--lm-accent);
                background: var(--color-panel);
                box-shadow: 0 0 0 2px var(--lm-accent-soft);
              }

              .item-top {
                display: flex;
                align-items: center;
                gap: 8px;

                .status-dot {
                  width: 8px;
                  height: 8px;
                  flex: none;
                  border-radius: 999px;
                  background: var(--color-text-muted);

                  &.is-complete {
                    background: var(--lm-teal);
                  }

                  &.is-active {
                    background: var(--lm-accent);
                  }

                  &.is-paused {
                    background: var(--lm-amber);
                  }

                  &.is-error {
                    background: var(--lm-rose);
                  }
                }

                .item-name {
                  min-width: 0;
                  flex: 1;
                  overflow: hidden;
                  font-size: 13px;
                  line-height: 1.25;
                  text-overflow: ellipsis;
                  white-space: nowrap;
                }

                .item-badge {
                  flex: none;
                  padding: 3px 7px;
                  border-radius: 999px;
                  background: var(--color-panel-soft);
                  color: var(--color-text-muted);
                  font-size: 11px;
                  line-height: 1;

                  &.is-complete {
                    background: var(--lm-teal-soft);
                    color: var(--lm-teal);
                  }

                  &.is-active {
                    background: var(--lm-accent-soft);
                    color: var(--lm-accent);
                  }

                  &.is-paused {
                    background: var(--lm-amber-soft);
                    color: var(--lm-amber);
                  }

                  &.is-error {
                    background: var(--lm-rose-soft);
                    color: var(--lm-rose);
                  }
                }
              }

              .item-meta {
                display: flex;
                align-items: center;
                justify-content: space-between;
                gap: 8px;
                color: var(--color-text-muted);
                font-size: 12px;

                .item-format {
                  min-width: 0;
                  overflow: hidden;
                  text-overflow: ellipsis;
                  white-space: nowrap;
                }

                .item-size {
                  flex: none;
                }
              }

              .item-progress-track {
                height: 4px;
                border-radius: 999px;
                background: var(--color-panel-soft);
                overflow: hidden;

                .item-progress-fill {
                  height: 100%;
                  border-radius: 999px;
                  background: var(--lm-accent);
                  transition: width 0.2s ease;

                  &.is-paused {
                    background: var(--lm-amber);
                  }
                }
              }
            }
          }

          .sidebar-empty {
            padding: 32px 16px;
            color: var(--color-text-muted);
            font-size: 13px;
            text-align: center;
          }
        }

        .model-detail {
          display: flex;
          min-width: 0;
          flex: 1;
          flex-direction: column;
          gap: 16px;
          padding: 20px 24px;
          overflow-y: auto;
          background: var(--color-panel);

          .detail-hero {
            display: flex;
            flex-direction: column;
            gap: 12px;
            padding: 18px 20px;
            border: 1px solid var(--color-line);
            border-radius: 14px;
            background: var(--color-panel-soft);

            .hero-header {
              display: flex;
              align-items: flex-start;
              justify-content: space-between;
              gap: 12px;

              .hero-title-group {
                display: flex;
                min-width: 0;
                flex-direction: column;
                gap: 4px;

                .hero-name {
                  margin: 0;
                  font-size: 18px;
                  line-height: 1.25;
                }

                .hero-publisher {
                  color: var(--color-text-muted);
                  font-size: 12px;
                }
              }

              .status-pill {
                flex: none;
                padding: 5px 10px;
                border: 1px solid var(--color-line);
                border-radius: 999px;
                background: var(--color-panel);
                color: var(--color-text-muted);
                font-size: 12px;
                line-height: 1;

                &.is-complete {
                  border-color: var(--lm-teal-border);
                  background: var(--lm-teal-soft);
                  color: var(--lm-teal);
                }

                &.is-active {
                  border-color: var(--lm-accent-border);
                  background: var(--lm-accent-soft);
                  color: var(--lm-accent);
                }

                &.is-paused {
                  border-color: var(--lm-amber-border);
                  background: var(--lm-amber-soft);
                  color: var(--lm-amber);
                }

                &.is-error {
                  border-color: var(--lm-rose-border);
                  background: var(--lm-rose-soft);
                  color: var(--lm-rose);
                }
              }
            }

            .hero-description {
              margin: 0;
              color: var(--color-text);
              font-size: 13px;
              line-height: 1.6;
            }

            .hero-chips {
              display: flex;
              flex-wrap: wrap;
              gap: 8px;

              .meta-chip {
                padding: 4px 10px;
                border: 1px solid var(--color-line);
                border-radius: 999px;
                background: var(--color-panel);
                color: var(--color-text-muted);
                font-size: 12px;
                line-height: 1.1;
              }
            }

            .hero-toolbar {
              display: flex;
              flex-wrap: wrap;
              align-items: center;
              justify-content: space-between;
              gap: 12px;
              padding-top: 12px;
              border-top: 1px solid var(--color-line);

              .source-field {
                display: inline-flex;
                align-items: center;
                gap: 8px;
                color: var(--color-text-muted);
                font-size: 12px;

                .source-label {
                  flex: none;
                  line-height: 1;
                }

                .source-select {
                  height: 32px;
                  padding: 0 10px;
                  border: 1px solid var(--color-line);
                  border-radius: 8px;
                  background: var(--color-panel);
                  color: var(--color-text);
                  font-size: 12px;
                  cursor: pointer;

                  &:disabled {
                    opacity: 0.6;
                    cursor: not-allowed;
                  }
                }
              }

              .toolbar-actions {
                display: flex;
                flex-wrap: wrap;
                align-items: center;
                gap: 8px;
              }
            }

            .delete-confirm {
              display: flex;
              align-items: center;
              justify-content: space-between;
              gap: 12px;
              padding: 10px 12px;
              border: 1px solid var(--lm-rose-border);
              border-radius: 10px;
              background: var(--lm-rose-soft);

              .confirm-copy {
                color: var(--lm-rose);
                font-size: 12px;
                line-height: 1.4;
              }

              .confirm-actions {
                display: flex;
                flex: none;
                align-items: center;
                gap: 8px;
              }
            }
          }

          .detail-card {
            display: flex;
            flex-direction: column;
            gap: 12px;
            padding: 16px 18px;
            border: 1px solid var(--color-line);
            border-radius: 14px;
            background: var(--color-panel);

            &.progress-card {
              border-color: var(--lm-accent-border);
              background: var(--lm-accent-soft);
            }

            .progress-header {
              display: flex;
              align-items: center;
              justify-content: space-between;
              gap: 12px;
              font-size: 13px;

              .progress-stage {
                min-width: 0;
                color: var(--color-text);
              }

              .progress-percent {
                flex: none;
                color: var(--lm-accent);

                &.is-paused {
                  color: var(--lm-amber);
                }

                &.is-error {
                  color: var(--lm-rose);
                }
              }
            }

            .progress-track {
              height: 8px;
              border-radius: 999px;
              background: var(--color-panel);
              overflow: hidden;

              .progress-fill {
                height: 100%;
                border-radius: 999px;
                background: var(--lm-accent);
                transition: width 0.2s ease;

                &.is-paused {
                  background: var(--lm-amber);
                }

                &.is-error {
                  background: var(--lm-rose);
                }
              }
            }

            .card-header {
              display: flex;
              align-items: center;
              justify-content: space-between;
              gap: 12px;

              .card-title-group {
                display: inline-flex;
                align-items: center;
                gap: 7px;
                color: var(--lm-accent);

                :deep(.lucide) {
                  display: block;
                  flex: none;
                  transform: translateY(-1px);
                }

                .card-title {
                  margin: 0;
                  color: var(--color-text);
                  font-size: 14px;
                  line-height: 1;
                }
              }

              .card-summary-pill {
                padding: 4px 10px;
                border-radius: 999px;
                font-size: 12px;
                line-height: 1;

                &.is-complete {
                  background: var(--lm-teal-soft);
                  color: var(--lm-teal);
                }

                &.is-error {
                  background: var(--lm-rose-soft);
                  color: var(--lm-rose);
                }
              }

              .card-count-text {
                color: var(--color-text-muted);
                font-size: 12px;
                line-height: 1;
              }
            }

            .check-list {
              display: flex;
              flex-direction: column;
              gap: 8px;

              .check-row {
                display: flex;
                align-items: flex-start;
                gap: 12px;
                padding: 10px 12px;
                border-radius: 10px;
                background: var(--color-panel-soft);
                font-size: 12px;
                line-height: 1.5;

                .check-label {
                  width: 72px;
                  flex: none;
                  color: var(--color-text);
                }

                .check-detail {
                  min-width: 0;
                  flex: 1;
                  color: var(--color-text-muted);
                }

                .check-pill {
                  flex: none;
                  padding: 3px 8px;
                  border-radius: 999px;
                  font-size: 11px;
                  line-height: 1;

                  &.is-passed {
                    background: var(--lm-teal-soft);
                    color: var(--lm-teal);
                  }

                  &.is-advisory {
                    background: var(--lm-amber-soft);
                    color: var(--lm-amber);
                  }

                  &.is-failed {
                    background: var(--lm-rose-soft);
                    color: var(--lm-rose);
                  }

                  &.is-unknown {
                    background: var(--color-line);
                    color: var(--color-text-muted);
                  }
                }
              }
            }

            .validation-footer {
              display: flex;
              flex-wrap: wrap;
              align-items: center;
              justify-content: space-between;
              gap: 8px;
              padding-top: 10px;
              border-top: 1px dashed var(--color-line);
              font-size: 12px;

              .validation-detail {
                color: var(--lm-teal);

                &.is-failed {
                  color: var(--lm-rose);
                }
              }

              .validation-time {
                color: var(--color-text-muted);
              }
            }

            .file-list {
              display: flex;
              flex-direction: column;
              gap: 8px;

              .file-row {
                display: flex;
                align-items: center;
                gap: 10px;
                padding: 10px 12px;
                border-radius: 10px;
                background: var(--color-panel-soft);
                font-size: 12px;

                :deep(.lucide) {
                  display: block;
                  flex: none;
                  transform: translateY(-1px);
                }

                .file-icon-verified {
                  color: var(--lm-teal);
                }

                .file-icon-pending {
                  color: var(--color-text-muted);
                }

                .file-name {
                  min-width: 0;
                  flex: 1;
                  overflow: hidden;
                  color: var(--color-text);
                  font-family:
                    ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
                  text-overflow: ellipsis;
                  white-space: nowrap;
                }

                .file-state {
                  flex: none;
                  padding: 3px 8px;
                  border-radius: 999px;
                  background: var(--color-panel);
                  color: var(--color-text-muted);
                  font-size: 11px;
                  line-height: 1;

                  &.is-verified {
                    background: var(--lm-teal-soft);
                    color: var(--lm-teal);
                  }
                }

                .file-size {
                  width: 78px;
                  flex: none;
                  color: var(--color-text-muted);
                  text-align: right;
                }
              }
            }
          }
        }

        .detail-empty {
          display: flex;
          flex: 1;
          align-items: center;
          justify-content: center;
          color: var(--color-text-muted);
          font-size: 13px;
        }
      }
    }
  }
}

@keyframes lm-spin {
  from {
    transform: translateY(-1px) rotate(0deg);
  }
  to {
    transform: translateY(-1px) rotate(360deg);
  }
}
</style>
