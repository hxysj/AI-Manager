<template>
  <aside class="ai-inspector">
    <template v-if="item">
      <header class="ai-inspector-head">
        <div class="ai-inspector-title-group">
          <div class="ai-inspector-title-row">
            <span class="ai-status-pill" :class="statusClass">
              {{ statusLabel }}
            </span>
            <button
              class="ai-inspector-title-btn"
              type="button"
              :title="`点击按模型「${modelTitle}」筛选`"
              @click="$emit('quick-filter', modelTitle)"
            >
              {{ modelTitle }}
            </button>
          </div>
          <div class="ai-inspector-sub">
            <button
              v-if="item.providerName"
              class="ai-inline-filter"
              type="button"
              title="点击按此服务商筛选"
              @click="$emit('quick-filter', item.providerName)"
            >
              {{ item.providerName }}
            </button>
            <span v-else>未知服务商</span>
            <span class="ai-dot">·</span>
            <button
              v-if="item.protocol"
              class="ai-inline-filter"
              type="button"
              title="点击按此协议筛选"
              @click="$emit('quick-filter', item.protocol)"
            >
              {{ item.protocol }}
            </button>
            <span v-else>未知协议</span>
            <span class="ai-dot">·</span>
            <span>{{ timeLabel }}</span>
            <span class="ai-dot">·</span>
            <span>{{ item.latencyMs ?? "—" }} ms</span>
          </div>
        </div>
        <button
          class="ai-inspector-btn"
          type="button"
          :disabled="!detail"
          title="复制完整请求记录 JSON"
          @click="handleCopyFull"
        >
          <Check v-if="copiedKey === '__full__'" :size="14" />
          <Copy v-else :size="14" />
          {{ copiedKey === "__full__" ? "已复制" : "复制完整记录" }}
        </button>
      </header>

      <div class="ai-inspector-summary-bar">
        <div class="ai-metric-chip">
          <span class="ai-metric-label">客户端 HTTP</span>
          <strong class="ai-metric-value">
            {{ item.clientResponseStatusCode || item.statusCode || "—" }}
          </strong>
        </div>
        <div v-if="item.upstreamStatusCode" class="ai-metric-chip">
          <span class="ai-metric-label">上游 HTTP</span>
          <strong class="ai-metric-value">{{ item.upstreamStatusCode }}</strong>
        </div>
        <div class="ai-metric-chip">
          <span class="ai-metric-label">Token</span>
          <strong class="ai-metric-value">
            {{ item.inputTokens || 0 }} / {{ item.outputTokens || 0 }}
          </strong>
        </div>
        <div
          v-if="
            item.physicalModel && item.physicalModel !== item.requestedModel
          "
          class="ai-metric-chip"
        >
          <span class="ai-metric-label">上游模型</span>
          <strong class="ai-metric-value">{{ item.physicalModel }}</strong>
        </div>
      </div>

      <div v-if="loading" class="ai-inspector-state">
        正在读取请求完整链路……
      </div>

      <div v-else-if="error || !detail" class="ai-inspector-state is-error">
        {{ error || "请求详情不可用，可能已超过 3 小时保留期。" }}
      </div>

      <template v-else>
        <div class="ai-inspector-subtabs" role="tablist" aria-label="详情视图">
          <div class="ai-subtabs-left">
            <button
              type="button"
              role="tab"
              class="ai-subtab"
              :class="{ 'is-active': detailTab === 'stages' }"
              @click="detailTab = 'stages'"
            >
              转换链路
              <span v-if="detail.stages?.length" class="ai-subtab-count">
                {{ detail.stages.length }}
              </span>
            </button>
            <button
              type="button"
              role="tab"
              class="ai-subtab"
              :class="{ 'is-active': detailTab === 'payloads' }"
              @click="detailTab = 'payloads'"
            >
              请求与响应
              <span class="ai-subtab-count">{{ visibleFields.length }}</span>
            </button>
            <button
              type="button"
              role="tab"
              class="ai-subtab"
              :class="{ 'is-active': detailTab === 'json' }"
              @click="detailTab = 'json'"
            >
              完整 JSON
            </button>
          </div>

          <button
            v-if="detailTab !== 'json' && activeKeys.length > 1"
            class="ai-expand-toggle"
            type="button"
            @click="toggleAllActive"
          >
            <ChevronsDownUp v-if="allActiveExpanded" :size="13" />
            <ChevronsUpDown v-else :size="13" />
            {{ allActiveExpanded ? "全部折叠" : "全部展开" }}
          </button>
        </div>

        <div class="ai-inspector-body">
          <div
            v-if="item.errorMessage || detail.errorMessage"
            class="ai-error-banner"
          >
            <AlertCircle :size="15" class="ai-error-banner-icon" />
            <p class="ai-error-banner-text">
              {{ detail.errorMessage || item.errorMessage }}
            </p>
          </div>

          <div class="ai-endpoint-bar">
            <span class="ai-method-tag">{{
              detail.upstreamMethod || "POST"
            }}</span>
            <span class="ai-endpoint-url">
              {{
                detail.upstreamUrl || detail.upstreamPath || "上游地址未记录"
              }}
            </span>
          </div>

          <div class="ai-trace-row">
            <span>Trace ID：</span>
            <button
              class="ai-trace-btn ai-mono"
              type="button"
              title="点击按此 Trace ID 筛选"
              @click="$emit('quick-filter', item.id)"
            >
              {{ item.id }}
            </button>
          </div>

          <template v-if="detailTab === 'stages'">
            <div v-if="detail.stages?.length" class="ai-stage-list">
              <details
                v-for="(stage, index) in detail.stages"
                :key="`${stage.name}-${index}`"
                class="ai-section"
                :open="openStageKeys.has(stageKey(stage, index))"
                @toggle="onStageToggle(stageKey(stage, index), $event)"
              >
                <summary class="ai-section-summary">
                  <span class="ai-stage-index">{{ index + 1 }}</span>
                  <span class="ai-section-title">
                    {{ stage.label || stage.name }}
                  </span>
                  <time class="ai-stage-time">{{ formatTime(stage.at) }}</time>
                  <button
                    class="ai-section-copy"
                    type="button"
                    @click.prevent.stop="
                      copyBlock(
                        stageKey(stage, index),
                        stage.label || stage.name,
                        stage.data
                      )
                    "
                  >
                    <Check
                      v-if="copiedKey === stageKey(stage, index)"
                      :size="12"
                    />
                    <Copy v-else :size="12" />
                    {{
                      copiedKey === stageKey(stage, index) ? "已复制" : "复制"
                    }}
                  </button>
                </summary>
                <pre class="ai-code-block">{{ formatPayload(stage.data) }}</pre>
              </details>
            </div>
            <div v-else class="ai-inspector-hint">
              当前请求未记录分阶段转换链路，可切换至「请求与响应」查看原始字段。
            </div>
          </template>

          <template v-else-if="detailTab === 'payloads'">
            <div v-if="visibleFields.length" class="ai-field-list">
              <details
                v-for="field in visibleFields"
                :key="field.key"
                class="ai-section"
                :open="openFieldKeys.has(field.key)"
                @toggle="onFieldToggle(field.key, $event)"
              >
                <summary class="ai-section-summary">
                  <span class="ai-section-title">{{ field.label }}</span>
                  <button
                    class="ai-section-copy"
                    type="button"
                    @click.prevent.stop="
                      copyBlock(field.key, field.label, detail[field.key])
                    "
                  >
                    <Check v-if="copiedKey === field.key" :size="12" />
                    <Copy v-else :size="12" />
                    {{ copiedKey === field.key ? "已复制" : "复制" }}
                  </button>
                </summary>
                <pre class="ai-code-block">{{
                  formatField(detail[field.key])
                }}</pre>
              </details>
            </div>
            <div v-else class="ai-inspector-hint">
              暂无可展示的请求或响应字段。
            </div>
          </template>

          <template v-else>
            <div class="ai-json-card">
              <pre class="ai-code-block ai-code-block-tall">{{
                formatPayload(detail)
              }}</pre>
            </div>
          </template>
        </div>
      </template>
    </template>

    <div v-else class="ai-inspector-empty">
      <ArrowRightLeft :size="26" class="ai-inspector-empty-icon" />
      <p class="ai-inspector-empty-title">选择一条大模型请求查看完整链路</p>
      <p class="ai-inspector-empty-desc">
        点击左侧任意请求或使用 ↑ / ↓
        键切换，可查看协议转换阶段、上游收发报文、Token 消耗与完整 JSON 记录。
      </p>
    </div>
  </aside>
</template>

<script setup>
import { computed, onBeforeUnmount, ref, watch } from "vue"
import {
  AlertCircle,
  ArrowRightLeft,
  Check,
  ChevronsDownUp,
  ChevronsUpDown,
  Copy
} from "lucide-vue-next"
import { createMessage } from "@/utils/message"

const props = defineProps({
  item: {
    type: Object,
    default: null
  },
  detail: {
    type: Object,
    default: null
  },
  loading: {
    type: Boolean,
    default: false
  },
  error: {
    type: String,
    default: ""
  },
  timeLabel: {
    type: String,
    default: ""
  },
  statusLabel: {
    type: String,
    default: ""
  },
  statusClass: {
    type: String,
    default: ""
  },
  detailFields: {
    type: Array,
    default: () => []
  },
  formatTime: {
    type: Function,
    required: true
  }
})

const emit = defineEmits(["copy", "quick-filter"])

const detailTab = ref("stages")
const openStageKeys = ref(new Set())
const openFieldKeys = ref(new Set())
const copiedKey = ref("")
let copiedTimer = null

const modelTitle = computed(
  () => props.item?.requestedModel || props.item?.physicalModel || "未知模型"
)

const visibleFields = computed(() => {
  if (!props.detail) return []
  return props.detailFields.filter(
    (field) =>
      props.detail[field.key] !== undefined && props.detail[field.key] !== null
  )
})

function stageKey(stage, index) {
  return `${stage.name}-${index}`
}

const activeKeys = computed(() => {
  if (detailTab.value === "stages") {
    return (props.detail?.stages || []).map((stage, index) =>
      stageKey(stage, index)
    )
  }
  if (detailTab.value === "payloads") {
    return visibleFields.value.map((field) => field.key)
  }
  return []
})

const allActiveExpanded = computed(() => {
  if (!activeKeys.value.length) return false
  const target =
    detailTab.value === "stages" ? openStageKeys.value : openFieldKeys.value
  return activeKeys.value.every((key) => target.has(key))
})

watch(
  () => props.detail,
  (next) => {
    if (!next) return
    detailTab.value = next.stages?.length ? "stages" : "payloads"
    openStageKeys.value = next.stages?.length
      ? new Set([stageKey(next.stages[0], 0)])
      : new Set()

    const defaultFields = new Set()
    for (const field of visibleFields.value) {
      if (
        (field.key === "upstreamResponseBody" && next.ok === false) ||
        field.key === "requestBody" ||
        field.key === "responseBody"
      ) {
        defaultFields.add(field.key)
      }
    }
    openFieldKeys.value = defaultFields
  }
)

onBeforeUnmount(() => {
  if (copiedTimer) clearTimeout(copiedTimer)
})

function markCopied(key) {
  copiedKey.value = key
  if (copiedTimer) clearTimeout(copiedTimer)
  copiedTimer = setTimeout(() => {
    copiedKey.value = ""
  }, 1500)
}

function onStageToggle(key, event) {
  const next = new Set(openStageKeys.value)
  if (event.target.open) next.add(key)
  else next.delete(key)
  openStageKeys.value = next
}

function onFieldToggle(key, event) {
  const next = new Set(openFieldKeys.value)
  if (event.target.open) next.add(key)
  else next.delete(key)
  openFieldKeys.value = next
}

function toggleAllActive() {
  const nextSet = allActiveExpanded.value
    ? new Set()
    : new Set(activeKeys.value)
  if (detailTab.value === "stages") {
    openStageKeys.value = nextSet
  } else {
    openFieldKeys.value = nextSet
  }
}

function formatPayload(value) {
  return JSON.stringify(value, null, 2)
}

function formatField(value) {
  return typeof value === "string" ? value : formatPayload(value)
}

function handleCopyFull() {
  emit("copy")
  markCopied("__full__")
}

async function copyBlock(key, label, value) {
  try {
    await navigator.clipboard.writeText(formatField(value))
    markCopied(key)
    createMessage.success(`已复制「${label}」`)
  } catch {
    createMessage.error("复制失败")
  }
}
</script>

<style scoped lang="less">
.ai-inspector {
  display: flex;
  min-width: 0;
  min-height: 0;
  flex-direction: column;
  overflow: hidden;
  border: 1px solid var(--color-line-strong);
  border-radius: 10px;
  background: var(--color-panel);

  .ai-inspector-head {
    display: flex;
    flex: none;
    align-items: flex-start;
    justify-content: space-between;
    gap: 12px;
    padding: 12px 14px;
    border-bottom: 1px solid var(--color-line);

    .ai-inspector-title-group {
      display: flex;
      min-width: 0;
      flex: 1;
      flex-direction: column;
      gap: 5px;

      .ai-inspector-title-row {
        display: flex;
        min-width: 0;
        align-items: center;
        gap: 8px;

        .ai-status-pill {
          display: inline-flex;
          flex: none;
          align-items: center;
          height: 24px;
          padding: 0 8px;
          border-radius: 999px;
          font-size: var(--font-size-xs);
          line-height: 1;
          white-space: nowrap;

          &.is-success {
            border: 1px solid var(--color-success-line);
            background: var(--color-success-soft);
            color: var(--color-success);
          }

          &.is-error {
            border: 1px solid var(--color-danger-line);
            background: var(--color-danger-soft);
            color: var(--color-danger);
          }

          &.is-pending {
            border: 1px solid var(--color-warning-line);
            background: var(--color-warning-soft);
            color: var(--color-warning);
          }
        }

        .ai-inspector-title-btn {
          min-width: 0;
          padding: 0;
          overflow: hidden;
          border: 0;
          background: transparent;
          color: var(--color-text);
          cursor: pointer;
          font: inherit;
          font-size: var(--font-size-lg);
          text-align: left;
          text-overflow: ellipsis;
          white-space: nowrap;

          &:hover {
            color: var(--color-primary);
          }
        }
      }

      .ai-inspector-sub {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 6px;
        color: var(--color-text-muted);
        font-size: var(--font-size-sm);
        font-variant-numeric: tabular-nums;

        .ai-inline-filter {
          padding: 0 4px;
          border: 0;
          border-radius: 4px;
          background: transparent;
          color: var(--color-text-muted);
          cursor: pointer;
          font: inherit;

          &:hover {
            background: var(--color-primary-soft);
            color: var(--color-primary);
          }
        }

        .ai-dot {
          color: var(--color-text-soft);
        }
      }
    }

    .ai-inspector-btn {
      display: inline-flex;
      flex: none;
      align-items: center;
      justify-content: center;
      gap: 5px;
      height: 34px;
      padding: 0 10px;
      border: 1px solid var(--color-line-strong);
      border-radius: 7px;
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

      &:disabled {
        cursor: not-allowed;
        opacity: 0.5;
      }
    }
  }

  .ai-inspector-summary-bar {
    display: flex;
    flex: none;
    flex-wrap: wrap;
    gap: 8px;
    padding: 10px 14px;
    border-bottom: 1px solid var(--color-line);
    background: var(--color-panel-soft);

    .ai-metric-chip {
      display: inline-flex;
      align-items: center;
      gap: 6px;
      padding: 3px 9px;
      border: 1px solid var(--color-line);
      border-radius: 6px;
      background: var(--color-panel);
      font-size: var(--font-size-sm);
      font-variant-numeric: tabular-nums;

      .ai-metric-label {
        color: var(--color-text-soft);
      }

      .ai-metric-value {
        color: var(--color-text);
      }
    }
  }

  .ai-inspector-state {
    display: flex;
    flex: 1;
    align-items: center;
    justify-content: center;
    padding: 32px 20px;
    color: var(--color-text-muted);
    font-size: var(--font-size-base);
    text-align: center;

    &.is-error {
      color: var(--color-danger);
    }
  }

  .ai-inspector-subtabs {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 8px 14px;
    border-bottom: 1px solid var(--color-line);

    .ai-subtabs-left {
      display: flex;
      align-items: center;
      gap: 6px;

      .ai-subtab {
        display: inline-flex;
        align-items: center;
        gap: 6px;
        height: 32px;
        padding: 0 10px;
        border: 1px solid transparent;
        border-radius: 6px;
        background: transparent;
        color: var(--color-text-muted);
        cursor: pointer;
        font-size: var(--font-size-sm);
        transition:
          background-color 0.15s ease,
          color 0.15s ease,
          border-color 0.15s ease;

        &:hover {
          background: var(--color-panel-soft);
          color: var(--color-text);
        }

        &.is-active {
          border-color: var(--color-info-line);
          background: var(--color-primary-soft);
          color: var(--color-primary);

          .ai-subtab-count {
            background: var(--color-panel);
            color: var(--color-primary);
          }
        }

        .ai-subtab-count {
          padding: 0 5px;
          border-radius: 999px;
          background: var(--color-panel-soft);
          color: var(--color-text-muted);
          font-size: var(--font-size-xs);
          font-variant-numeric: tabular-nums;
        }
      }
    }

    .ai-expand-toggle {
      display: inline-flex;
      flex: none;
      align-items: center;
      gap: 4px;
      height: 30px;
      padding: 0 8px;
      border: 1px solid var(--color-line);
      border-radius: 6px;
      background: var(--color-panel);
      color: var(--color-text-muted);
      cursor: pointer;
      font-size: var(--font-size-xs);
      white-space: nowrap;

      &:hover {
        border-color: var(--color-primary);
        color: var(--color-primary);
      }
    }
  }

  .ai-inspector-body {
    display: flex;
    min-height: 0;
    flex: 1;
    flex-direction: column;
    gap: 10px;
    overflow: auto;
    padding: 12px 14px;

    .ai-error-banner {
      display: flex;
      align-items: flex-start;
      gap: 8px;
      padding: 10px 12px;
      border: 1px solid var(--color-danger-line);
      border-radius: 8px;
      background: var(--color-danger-soft);
      color: var(--color-danger);

      .ai-error-banner-icon {
        flex: none;
        margin-top: 2px;
      }

      .ai-error-banner-text {
        margin: 0;
        font-size: var(--font-size-base);
        line-height: 1.5;
        overflow-wrap: anywhere;
      }
    }

    .ai-endpoint-bar {
      display: flex;
      align-items: center;
      gap: 8px;
      padding: 7px 10px;
      border: 1px solid var(--color-line);
      border-radius: 7px;
      background: var(--color-panel-soft);
      font-size: var(--font-size-sm);

      .ai-method-tag {
        flex: none;
        padding: 1px 6px;
        border-radius: 4px;
        background: var(--color-primary-soft);
        color: var(--color-primary);
        font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
        font-size: var(--font-size-xs);
      }

      .ai-endpoint-url {
        min-width: 0;
        color: var(--color-text);
        font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
        overflow-wrap: anywhere;
      }
    }

    .ai-trace-row {
      display: flex;
      align-items: center;
      gap: 4px;
      color: var(--color-text-soft);
      font-size: var(--font-size-xs);

      .ai-trace-btn {
        padding: 0 4px;
        border: 0;
        border-radius: 4px;
        background: transparent;
        color: var(--color-text-muted);
        cursor: pointer;
        font-size: inherit;

        &:hover {
          background: var(--color-primary-soft);
          color: var(--color-primary);
        }
      }
    }

    .ai-stage-list,
    .ai-field-list {
      display: flex;
      flex-direction: column;
      gap: 8px;

      .ai-section {
        overflow: hidden;
        border: 1px solid var(--color-line);
        border-radius: 8px;
        background: var(--color-panel);

        .ai-section-summary {
          display: flex;
          align-items: center;
          gap: 8px;
          min-height: 36px;
          padding: 6px 10px;
          color: var(--color-text);
          cursor: pointer;
          font-size: var(--font-size-sm);
          user-select: none;

          &:hover {
            background: var(--color-panel-soft);
          }

          .ai-stage-index {
            display: inline-flex;
            width: 20px;
            height: 20px;
            flex: none;
            align-items: center;
            justify-content: center;
            border-radius: 50%;
            background: var(--color-primary-soft);
            color: var(--color-primary);
            font-size: var(--font-size-xs);
          }

          .ai-section-title {
            min-width: 0;
            flex: 1;
            overflow: hidden;
            text-overflow: ellipsis;
            white-space: nowrap;
          }

          .ai-stage-time {
            flex: none;
            color: var(--color-text-soft);
            font-size: var(--font-size-xs);
            font-variant-numeric: tabular-nums;
          }

          .ai-section-copy {
            display: inline-flex;
            flex: none;
            align-items: center;
            gap: 4px;
            height: 28px;
            padding: 0 7px;
            border: 1px solid var(--color-line);
            border-radius: 5px;
            background: var(--color-panel);
            color: var(--color-text-muted);
            cursor: pointer;
            font-size: var(--font-size-xs);

            &:hover {
              border-color: var(--color-primary);
              color: var(--color-primary);
            }
          }
        }

        .ai-code-block {
          max-height: 380px;
          overflow: auto;
          margin: 0;
          padding: 10px 12px;
          border-top: 1px solid var(--color-line);
          background: var(--color-panel-soft);
          color: var(--color-text);
          font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
          font-size: var(--font-size-sm);
          line-height: 1.55;
          white-space: pre-wrap;
          overflow-wrap: anywhere;
        }
      }
    }

    .ai-json-card {
      overflow: hidden;
      border: 1px solid var(--color-line);
      border-radius: 8px;

      .ai-code-block-tall {
        margin: 0;
        padding: 10px 12px;
        overflow: auto;
        background: var(--color-panel-soft);
        color: var(--color-text);
        font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
        font-size: var(--font-size-sm);
        line-height: 1.55;
        white-space: pre-wrap;
        overflow-wrap: anywhere;
      }
    }

    .ai-inspector-hint {
      padding: 16px;
      border: 1px dashed var(--color-line);
      border-radius: 8px;
      color: var(--color-text-muted);
      font-size: var(--font-size-sm);
      text-align: center;
    }
  }

  .ai-inspector-empty {
    display: flex;
    flex: 1;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 8px;
    padding: 32px 24px;
    text-align: center;

    .ai-inspector-empty-icon {
      color: var(--color-text-soft);
    }

    .ai-inspector-empty-title {
      margin: 0;
      color: var(--color-text);
      font-size: var(--font-size-base);
    }

    .ai-inspector-empty-desc {
      max-width: 280px;
      margin: 0;
      color: var(--color-text-muted);
      font-size: var(--font-size-sm);
      line-height: 1.5;
    }
  }

  .ai-mono {
    font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
    overflow-wrap: anywhere;
  }
}
</style>
