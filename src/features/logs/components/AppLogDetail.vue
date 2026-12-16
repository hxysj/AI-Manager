<template>
  <aside class="log-inspector">
    <template v-if="log">
      <header class="log-inspector-head">
        <div class="log-inspector-title-group">
          <div class="log-inspector-title-row">
            <span
              class="log-status-pill"
              :class="`is-${log.status || 'unknown'}`"
            >
              {{ statusLabel }}
            </span>
            <h2 class="log-inspector-title" :title="title">{{ title }}</h2>
          </div>
          <div class="log-inspector-sub">
            <span>{{ timeLabel }}</span>
            <span class="log-dot">·</span>
            <span>{{ log.durationMs || 0 }} ms</span>
            <template v-if="log.traceId">
              <span class="log-dot">·</span>
              <button
                class="log-inline-filter log-mono"
                type="button"
                title="点击按此 Trace ID 筛选"
                @click="
                  $emit('quick-filter', { type: 'keyword', value: log.traceId })
                "
              >
                {{ log.traceId }}
              </button>
            </template>
          </div>
        </div>
        <div class="log-inspector-actions">
          <button
            v-if="visibleFields.length > 1"
            class="log-inspector-btn"
            type="button"
            :title="allExpanded ? '全部折叠' : '全部展开'"
            @click="toggleAllSections"
          >
            <ChevronsDownUp v-if="allExpanded" :size="14" />
            <ChevronsUpDown v-else :size="14" />
            {{ allExpanded ? "全部折叠" : "全部展开" }}
          </button>
          <button
            class="log-inspector-btn"
            type="button"
            title="复制完整日志 JSON"
            @click="handleCopyFull"
          >
            <Check v-if="copiedKey === '__full__'" :size="14" />
            <Copy v-else :size="14" />
            {{ copiedKey === "__full__" ? "已复制" : "复制 JSON" }}
          </button>
        </div>
      </header>

      <div class="log-inspector-body">
        <div v-if="log.message" class="log-error-banner">
          <AlertCircle :size="15" class="log-error-banner-icon" />
          <p class="log-error-banner-text">{{ log.message }}</p>
        </div>

        <dl class="log-meta-grid">
          <div class="log-meta-cell">
            <dt>分类</dt>
            <dd>
              <button
                class="log-meta-link"
                type="button"
                title="按此分类筛选"
                @click="
                  $emit('quick-filter', {
                    type: 'scope',
                    value: log.scope || 'backend'
                  })
                "
              >
                {{ scopeLabel }}
              </button>
            </dd>
          </div>
          <div class="log-meta-cell">
            <dt>服务</dt>
            <dd>
              <button
                class="log-meta-link"
                type="button"
                title="按此服务筛选"
                @click="
                  $emit('quick-filter', {
                    type: 'service',
                    value: log.service || '未知服务'
                  })
                "
              >
                {{ log.service || "未知服务" }}
              </button>
            </dd>
          </div>
          <div class="log-meta-cell">
            <dt>方法 / 通道</dt>
            <dd class="log-mono">{{ log.method || log.channel || "—" }}</dd>
          </div>
          <div class="log-meta-cell">
            <dt>动作</dt>
            <dd>{{ log.action || "—" }}</dd>
          </div>
          <div v-if="log.context?.window" class="log-meta-cell">
            <dt>窗口</dt>
            <dd>{{ log.context.window }}</dd>
          </div>
          <div v-if="log.context?.view" class="log-meta-cell">
            <dt>页面</dt>
            <dd>{{ log.context.view }}</dd>
          </div>
        </dl>

        <div class="log-sections">
          <details
            v-for="field in visibleFields"
            :key="field.key"
            class="log-section"
            :open="openKeys.has(field.key)"
            @toggle="onSectionToggle(field.key, $event)"
          >
            <summary class="log-section-summary">
              <span class="log-section-title">{{ field.label }}</span>
              <button
                class="log-section-copy"
                type="button"
                @click.prevent.stop="
                  copySection(field.key, field.label, log[field.key])
                "
              >
                <Check v-if="copiedKey === field.key" :size="12" />
                <Copy v-else :size="12" />
                {{ copiedKey === field.key ? "已复制" : "复制" }}
              </button>
            </summary>
            <pre class="log-code-block">{{
              formatPayload(log[field.key])
            }}</pre>
          </details>

          <div v-if="!visibleFields.length" class="log-inspector-hint">
            该条日志未附带额外的参数或结果载荷。
          </div>
        </div>
      </div>
    </template>

    <div v-else class="log-inspector-empty">
      <Terminal :size="26" class="log-inspector-empty-icon" />
      <p class="log-inspector-empty-title">选择一条日志查看详情</p>
      <p class="log-inspector-empty-desc">
        点击左侧列表或使用 ↑ / ↓
        键切换记录，可查看完整参数、返回结果、错误栈与运行环境。
      </p>
    </div>
  </aside>
</template>

<script setup>
import { computed, onBeforeUnmount, ref, watch } from "vue"
import {
  AlertCircle,
  Check,
  ChevronsDownUp,
  ChevronsUpDown,
  Copy,
  Terminal
} from "lucide-vue-next"
import { createMessage } from "@/utils/message"

const props = defineProps({
  log: {
    type: Object,
    default: null
  },
  title: {
    type: String,
    default: ""
  },
  timeLabel: {
    type: String,
    default: ""
  },
  scopeLabel: {
    type: String,
    default: ""
  },
  statusLabel: {
    type: String,
    default: ""
  }
})

const emit = defineEmits(["copy", "quick-filter"])

const detailFields = [
  { key: "error", label: "错误详情" },
  { key: "payload", label: "请求参数" },
  { key: "result", label: "返回结果（过大内容会注明截断）" },
  { key: "context", label: "调用来源与运行环境" }
]

const openKeys = ref(new Set())
const copiedKey = ref("")
let copiedTimer = null

const visibleFields = computed(() => {
  if (!props.log) return []
  return detailFields.filter(
    (field) =>
      props.log[field.key] !== undefined && props.log[field.key] !== null
  )
})

const allExpanded = computed(
  () =>
    visibleFields.value.length > 0 &&
    visibleFields.value.every((field) => openKeys.value.has(field.key))
)

// 切换日志时重置默认展开块：优先展开错误和参数
watch(
  () => props.log?.id,
  () => {
    const next = new Set()
    for (const field of visibleFields.value) {
      if (field.key === "error" || field.key === "payload") {
        next.add(field.key)
      }
    }
    if (!next.size && visibleFields.value.length) {
      next.add(visibleFields.value[0].key)
    }
    openKeys.value = next
  },
  { immediate: true }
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

function onSectionToggle(key, event) {
  const next = new Set(openKeys.value)
  if (event.target.open) {
    next.add(key)
  } else {
    next.delete(key)
  }
  openKeys.value = next
}

function toggleAllSections() {
  if (allExpanded.value) {
    openKeys.value = new Set()
  } else {
    openKeys.value = new Set(visibleFields.value.map((field) => field.key))
  }
}

function formatPayload(value) {
  if (typeof value === "string") return value
  return JSON.stringify(value, null, 2)
}

function handleCopyFull() {
  emit("copy", props.log)
  markCopied("__full__")
}

async function copySection(key, label, value) {
  try {
    await navigator.clipboard.writeText(formatPayload(value))
    markCopied(key)
    createMessage.success(`已复制「${label}」`)
  } catch {
    createMessage.error("复制失败")
  }
}
</script>

<style scoped lang="less">
.log-inspector {
  display: flex;
  min-width: 0;
  min-height: 0;
  flex-direction: column;
  overflow: hidden;
  border: 1px solid var(--color-line-strong);
  border-radius: 10px;
  background: var(--color-panel);

  .log-inspector-head {
    display: flex;
    flex: none;
    align-items: flex-start;
    justify-content: space-between;
    gap: 12px;
    padding: 12px 14px;
    border-bottom: 1px solid var(--color-line);

    .log-inspector-title-group {
      display: flex;
      min-width: 0;
      flex: 1;
      flex-direction: column;
      gap: 5px;

      .log-inspector-title-row {
        display: flex;
        min-width: 0;
        align-items: center;
        gap: 8px;

        .log-status-pill {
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

          &.is-unknown {
            border: 1px solid var(--color-line);
            background: var(--color-panel-soft);
            color: var(--color-text-muted);
          }
        }

        .log-inspector-title {
          margin: 0;
          min-width: 0;
          overflow: hidden;
          color: var(--color-text);
          font-size: var(--font-size-lg);
          text-overflow: ellipsis;
          white-space: nowrap;
        }
      }

      .log-inspector-sub {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 6px;
        color: var(--color-text-muted);
        font-size: var(--font-size-sm);
        font-variant-numeric: tabular-nums;

        .log-dot {
          color: var(--color-text-soft);
        }

        .log-inline-filter {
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
    }

    .log-inspector-actions {
      display: flex;
      flex: none;
      align-items: center;
      gap: 6px;

      .log-inspector-btn {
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

        &:hover {
          border-color: var(--color-primary);
          background: var(--color-primary-soft);
          color: var(--color-primary);
        }
      }
    }
  }

  .log-inspector-body {
    display: flex;
    min-height: 0;
    flex: 1;
    flex-direction: column;
    gap: 12px;
    overflow: auto;
    padding: 12px 14px;

    .log-error-banner {
      display: flex;
      align-items: flex-start;
      gap: 8px;
      padding: 10px 12px;
      border: 1px solid var(--color-danger-line);
      border-radius: 8px;
      background: var(--color-danger-soft);
      color: var(--color-danger);

      .log-error-banner-icon {
        flex: none;
        margin-top: 2px;
      }

      .log-error-banner-text {
        margin: 0;
        font-size: var(--font-size-base);
        line-height: 1.5;
        overflow-wrap: anywhere;
      }
    }

    .log-meta-grid {
      display: grid;
      grid-template-columns: repeat(2, minmax(0, 1fr));
      gap: 8px 12px;
      margin: 0;
      padding: 10px 12px;
      border: 1px solid var(--color-line);
      border-radius: 8px;
      background: var(--color-panel-soft);

      .log-meta-cell {
        display: flex;
        min-width: 0;
        flex-direction: column;
        gap: 2px;

        dt {
          color: var(--color-text-soft);
          font-size: var(--font-size-xs);
        }

        dd {
          margin: 0;
          color: var(--color-text);
          font-size: var(--font-size-sm);
          overflow-wrap: anywhere;

          .log-meta-link {
            padding: 0;
            border: 0;
            background: transparent;
            color: var(--color-text);
            cursor: pointer;
            font: inherit;
            text-align: left;
            text-decoration: underline;
            text-decoration-color: var(--color-line-strong);
            text-underline-offset: 2px;

            &:hover {
              color: var(--color-primary);
              text-decoration-color: var(--color-primary);
            }
          }
        }
      }
    }

    .log-sections {
      display: flex;
      flex-direction: column;
      gap: 8px;

      .log-section {
        overflow: hidden;
        border: 1px solid var(--color-line);
        border-radius: 8px;
        background: var(--color-panel);

        .log-section-summary {
          display: flex;
          align-items: center;
          justify-content: space-between;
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

          .log-section-title {
            min-width: 0;
            overflow: hidden;
            text-overflow: ellipsis;
            white-space: nowrap;
          }

          .log-section-copy {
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

        .log-code-block {
          max-height: 340px;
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

      .log-inspector-hint {
        padding: 16px;
        border: 1px dashed var(--color-line);
        border-radius: 8px;
        color: var(--color-text-muted);
        font-size: var(--font-size-sm);
        text-align: center;
      }
    }
  }

  .log-inspector-empty {
    display: flex;
    flex: 1;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 8px;
    padding: 32px 24px;
    text-align: center;

    .log-inspector-empty-icon {
      color: var(--color-text-soft);
    }

    .log-inspector-empty-title {
      margin: 0;
      color: var(--color-text);
      font-size: var(--font-size-base);
    }

    .log-inspector-empty-desc {
      max-width: 280px;
      margin: 0;
      color: var(--color-text-muted);
      font-size: var(--font-size-sm);
      line-height: 1.5;
    }
  }

  .log-mono {
    font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
    overflow-wrap: anywhere;
  }
}
</style>
