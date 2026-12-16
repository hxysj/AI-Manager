<template>
  <div v-if="prompt" class="rule-drawer">
    <div class="rule-drawer-overlay" @click="$emit('close')"></div>
    <aside class="rule-drawer-panel" role="dialog" aria-label="规则详情">
      <header class="rule-drawer-head">
        <div class="rule-drawer-title-group">
          <div class="rule-drawer-title-row">
            <span class="rule-status-pill" :class="statusClass">
              {{ statusLabel }}
            </span>
            <h2 class="rule-drawer-title" :title="prompt.name">
              {{ prompt.name }}
            </h2>
          </div>
          <p class="rule-drawer-desc">
            {{ prompt.description || "未填写描述" }}
          </p>
          <div class="rule-drawer-sub">
            <span>{{ scopeName }}</span>
            <span class="rule-dot">·</span>
            <span>{{ lineCount }} 行 / {{ charCount }} 字符</span>
            <span class="rule-dot">·</span>
            <span>更新于 {{ formatTime(prompt.updatedAt) }}</span>
          </div>
        </div>

        <button
          class="rule-drawer-close"
          type="button"
          title="关闭详情（Esc）"
          aria-label="关闭详情"
          @click="$emit('close')"
        >
          <X :size="16" />
        </button>
      </header>

      <div v-if="isCommonTab && cliTargets.length" class="rule-mount-bar">
        <span class="rule-mount-label">CLI 挂载</span>
        <div class="rule-mount-list">
          <div v-for="cli in cliTargets" :key="cli.id" class="rule-mount-item">
            <button
              class="rule-mount-chip"
              :class="{
                'is-active': isEnabledOnCli(cli.id),
                'is-modified': isModifiedOnCli(cli.id)
              }"
              type="button"
              :disabled="pending"
              :title="targetTitle(cli)"
              @click="$emit('toggle-target', { prompt, cli: cli.id })"
            >
              <AiIcon
                v-if="cli.icon"
                class="rule-mount-icon"
                :name="cli.icon"
                :alt="`${cli.name} 图标`"
              />
              <span>{{ cli.name }}</span>
              <span class="rule-mount-state">
                {{
                  isModifiedOnCli(cli.id)
                    ? "有差异"
                    : isEnabledOnCli(cli.id)
                      ? "已挂载"
                      : "未挂载"
                }}
              </span>
            </button>
            <button
              v-if="isModifiedOnCli(cli.id)"
              class="rule-mount-compare"
              type="button"
              :disabled="pending"
              :title="`对比 ${cli.name} 全局 Prompt 差异`"
              @click="$emit('compare', { prompt, cli: cli.id })"
            >
              对比
            </button>
          </div>
        </div>
      </div>

      <div class="rule-drawer-tabs" role="tablist" aria-label="规则详情视图">
        <div class="rule-drawer-tab-list">
          <button
            v-for="tab in tabs"
            :key="tab.id"
            class="rule-drawer-tab"
            :class="{ 'is-active': activeTab === tab.id }"
            type="button"
            role="tab"
            :aria-selected="activeTab === tab.id"
            @click="activeTab = tab.id"
          >
            {{ tab.label }}
          </button>
        </div>

        <button
          v-if="activeTab === 'content'"
          class="rule-mini-btn"
          type="button"
          :disabled="!prompt.content"
          @click="copyText('content', prompt.content)"
        >
          <Check v-if="copiedKey === 'content'" :size="12" />
          <Copy v-else :size="12" />
          {{ copiedKey === "content" ? "已复制" : "复制内容" }}
        </button>
      </div>

      <div class="rule-drawer-body">
        <section v-if="activeTab === 'content'" class="rule-content-section">
          <div v-if="prompt.content" class="rule-code-card">
            <pre class="rule-code-block">{{ prompt.content }}</pre>
          </div>
          <div v-else class="rule-empty-hint">
            当前 Prompt 内容为空，点击底部「编辑」补充内容。
          </div>
        </section>

        <section v-else class="rule-meta-section">
          <dl class="rule-meta-grid">
            <div class="rule-meta-cell">
              <dt>所属范围</dt>
              <dd>{{ scopeName }}</dd>
            </div>
            <div class="rule-meta-cell">
              <dt>同步状态</dt>
              <dd>{{ runtimeStatusText }}</dd>
            </div>
            <div class="rule-meta-cell">
              <dt>规则 ID</dt>
              <dd class="rule-mono">{{ prompt.id }}</dd>
            </div>
            <div class="rule-meta-cell">
              <dt>内容规模</dt>
              <dd>{{ lineCount }} 行 / {{ charCount }} 字符</dd>
            </div>
            <div class="rule-meta-cell">
              <dt>创建时间</dt>
              <dd>{{ formatTime(prompt.createdAt) }}</dd>
            </div>
            <div class="rule-meta-cell">
              <dt>更新时间</dt>
              <dd>{{ formatTime(prompt.updatedAt) }}</dd>
            </div>
          </dl>

          <article class="rule-path-card">
            <div class="rule-path-head">
              <span class="rule-path-label">全局文件路径</span>
              <div v-if="!isCommonTab && runtimePath" class="rule-path-actions">
                <button
                  class="rule-mini-btn"
                  type="button"
                  @click="copyText('runtime-path', runtimePath)"
                >
                  <Check v-if="copiedKey === 'runtime-path'" :size="12" />
                  <Copy v-else :size="12" />
                  {{ copiedKey === "runtime-path" ? "已复制" : "复制" }}
                </button>
                <button
                  class="rule-mini-btn"
                  type="button"
                  @click="$emit('open-path', runtimePath)"
                >
                  <FolderOpen :size="12" />
                  打开
                </button>
              </div>
            </div>
            <p class="rule-path-text rule-mono">
              {{ runtimePathText }}
            </p>
          </article>

          <article class="rule-path-card">
            <div class="rule-path-head">
              <span class="rule-path-label">管理器存储目录</span>
              <div v-if="prompt.storageDir" class="rule-path-actions">
                <button
                  class="rule-mini-btn"
                  type="button"
                  @click="copyText('storage-dir', prompt.storageDir)"
                >
                  <Check v-if="copiedKey === 'storage-dir'" :size="12" />
                  <Copy v-else :size="12" />
                  {{ copiedKey === "storage-dir" ? "已复制" : "复制" }}
                </button>
                <button
                  class="rule-mini-btn"
                  type="button"
                  @click="$emit('open-path', prompt.storageDir)"
                >
                  <FolderOpen :size="12" />
                  打开目录
                </button>
              </div>
            </div>
            <p class="rule-path-text rule-mono">
              {{ prompt.storageDir || "未找到保存目录" }}
            </p>
          </article>
        </section>
      </div>

      <footer class="rule-drawer-footer">
        <div class="rule-drawer-footer-left">
          <div v-if="confirmingDelete" class="rule-delete-confirm">
            <span class="rule-delete-confirm-text">确认删除？</span>
            <button
              class="rule-drawer-btn"
              type="button"
              @click="confirmingDelete = false"
            >
              取消
            </button>
            <button
              class="rule-drawer-btn is-danger-solid"
              type="button"
              :disabled="pending"
              @click="confirmDelete"
            >
              确认删除
            </button>
          </div>
          <button
            v-else
            class="rule-drawer-btn is-danger"
            type="button"
            :title="isActiveAnywhere ? '请先取消启用后再删除' : '删除 Prompt'"
            :disabled="pending || isActiveAnywhere"
            @click="confirmingDelete = true"
          >
            <Trash2 :size="14" />
            删除
          </button>
        </div>

        <div class="rule-drawer-footer-right">
          <button
            v-if="!isCommonTab && showCompare"
            class="rule-drawer-btn is-warning"
            type="button"
            :disabled="pending"
            @click="$emit('compare', { prompt, cli: activeRuntimeCli })"
          >
            <GitCompareArrows :size="14" />
            对比差异
          </button>
          <button
            class="rule-drawer-btn"
            type="button"
            :disabled="pending"
            @click="$emit('edit', prompt)"
          >
            <Pencil :size="14" />
            编辑
          </button>
          <button
            v-if="!isCommonTab"
            class="rule-drawer-btn"
            :class="{ 'is-primary': !isEnabled }"
            type="button"
            :disabled="pending || !hasRuntimeCli"
            @click="$emit('toggle', prompt)"
          >
            <PowerOff v-if="isEnabled" :size="14" />
            <Power v-else :size="14" />
            {{ isEnabled ? "取消启用" : "启用并同步" }}
          </button>
        </div>
      </footer>
    </aside>
  </div>
</template>

<script setup>
import { computed, onBeforeUnmount, ref, watch } from "vue"
import {
  Check,
  Copy,
  FolderOpen,
  GitCompareArrows,
  Pencil,
  Power,
  PowerOff,
  Trash2,
  X
} from "lucide-vue-next"
import AiIcon from "@/components/AiIcon.vue"
import { createMessage } from "@/utils/message"

const props = defineProps({
  prompt: {
    type: Object,
    default: null
  },
  isCommonTab: {
    type: Boolean,
    default: false
  },
  activeRuntimeCli: {
    type: String,
    default: ""
  },
  hasRuntimeCli: {
    type: Boolean,
    default: false
  },
  scopeName: {
    type: String,
    default: ""
  },
  isEnabled: {
    type: Boolean,
    default: false
  },
  isModified: {
    type: Boolean,
    default: false
  },
  isActiveAnywhere: {
    type: Boolean,
    default: false
  },
  showCompare: {
    type: Boolean,
    default: false
  },
  runtimePath: {
    type: String,
    default: ""
  },
  runtimePathText: {
    type: String,
    default: ""
  },
  runtimeStatusText: {
    type: String,
    default: ""
  },
  cliTargets: {
    type: Array,
    default: () => []
  },
  isEnabledOnCli: {
    type: Function,
    required: true
  },
  isModifiedOnCli: {
    type: Function,
    required: true
  },
  targetTitle: {
    type: Function,
    required: true
  },
  pending: {
    type: Boolean,
    default: false
  }
})

const emit = defineEmits([
  "close",
  "toggle",
  "toggle-target",
  "compare",
  "edit",
  "delete",
  "open-path"
])

const tabs = [
  { id: "content", label: "Prompt 内容" },
  { id: "meta", label: "运行与元信息" }
]

const activeTab = ref("content")
const confirmingDelete = ref(false)
const copiedKey = ref("")
let copiedTimer = null

const charCount = computed(() => (props.prompt?.content || "").length)

const lineCount = computed(() => {
  const text = props.prompt?.content || ""
  if (!text) return 0
  return text.split(/\r?\n/).length
})

const statusLabel = computed(() => {
  if (props.isModified) return "有外部差异"
  if (props.isEnabled) return props.isCommonTab ? "已挂载" : "已启用"
  return props.isCommonTab ? "未挂载" : "未启用"
})

const statusClass = computed(() => {
  if (props.isModified) return "is-warning"
  if (props.isEnabled) return "is-success"
  return "is-muted"
})

watch(
  () => props.prompt?.id,
  () => {
    activeTab.value = "content"
    confirmingDelete.value = false
  }
)

onBeforeUnmount(() => {
  if (copiedTimer) clearTimeout(copiedTimer)
})

function formatTime(value) {
  return new Date(value || Date.now()).toLocaleString("zh-CN")
}

function confirmDelete() {
  confirmingDelete.value = false
  emit("delete", props.prompt)
}

async function copyText(key, value) {
  try {
    await navigator.clipboard.writeText(value || "")
    copiedKey.value = key
    if (copiedTimer) clearTimeout(copiedTimer)
    copiedTimer = setTimeout(() => {
      copiedKey.value = ""
    }, 1500)
    createMessage.success("已复制到剪贴板")
  } catch {
    createMessage.error("复制失败")
  }
}
</script>

<style scoped lang="less">
.rule-drawer {
  position: fixed;
  inset: 0;
  z-index: 30;

  .rule-drawer-overlay {
    position: absolute;
    inset: 0;
    background: rgba(15, 23, 42, 0.24);
  }

  .rule-drawer-panel {
    position: absolute;
    top: 0;
    right: 0;
    bottom: 0;
    display: flex;
    width: min(640px, 100%);
    flex-direction: column;
    overflow: hidden;
    border-left: 1px solid var(--color-line-strong);
    background: var(--color-panel);
    box-shadow: var(--shadow-panel);

    .rule-drawer-head {
      display: flex;
      flex: none;
      align-items: flex-start;
      justify-content: space-between;
      gap: 12px;
      padding: 16px 18px 14px;
      border-bottom: 1px solid var(--color-line);

      .rule-drawer-title-group {
        display: flex;
        min-width: 0;
        flex: 1;
        flex-direction: column;
        gap: 5px;

        .rule-drawer-title-row {
          display: flex;
          min-width: 0;
          align-items: center;
          gap: 8px;

          .rule-status-pill {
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

            &.is-warning {
              border: 1px solid var(--color-warning-line);
              background: var(--color-warning-soft);
              color: var(--color-warning);
            }

            &.is-muted {
              border: 1px solid var(--color-line);
              background: var(--color-panel-soft);
              color: var(--color-text-muted);
            }
          }

          .rule-drawer-title {
            margin: 0;
            min-width: 0;
            overflow: hidden;
            color: var(--color-text);
            font-size: var(--font-size-lg);
            text-overflow: ellipsis;
            white-space: nowrap;
          }
        }

        .rule-drawer-desc {
          margin: 0;
          color: var(--color-text-muted);
          font-size: var(--font-size-base);
          line-height: 1.5;
        }

        .rule-drawer-sub {
          display: flex;
          flex-wrap: wrap;
          align-items: center;
          gap: 6px;
          color: var(--color-text-soft);
          font-size: var(--font-size-xs);
          font-variant-numeric: tabular-nums;

          .rule-dot {
            color: var(--color-line-strong);
          }
        }
      }

      .rule-drawer-close {
        display: inline-grid;
        width: 32px;
        height: 36px;
        flex: none;
        padding: 0;
        place-items: center;
        border: 1px solid var(--color-line-strong);
        border-radius: 7px;
        background: var(--color-panel);
        color: var(--color-text-muted);
        cursor: pointer;

        &:hover {
          border-color: var(--color-primary);
          background: var(--color-primary-soft);
          color: var(--color-primary);
        }
      }
    }

    .rule-mount-bar {
      display: flex;
      flex: none;
      flex-wrap: wrap;
      align-items: center;
      gap: 8px;
      padding: 10px 18px;
      border-bottom: 1px solid var(--color-line);
      background: var(--color-panel-soft);

      .rule-mount-label {
        flex: none;
        color: var(--color-text-muted);
        font-size: var(--font-size-sm);
      }

      .rule-mount-list {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 6px;

        .rule-mount-item {
          display: inline-flex;
          align-items: center;
          gap: 4px;

          .rule-mount-chip {
            display: inline-flex;
            align-items: center;
            gap: 6px;
            height: 32px;
            padding: 0 9px;
            border: 1px solid var(--color-line-strong);
            border-radius: 999px;
            background: var(--color-panel);
            color: var(--color-text-muted);
            cursor: pointer;
            font-size: var(--font-size-sm);
            white-space: nowrap;

            &:hover:not(:disabled) {
              border-color: var(--color-primary);
              color: var(--color-text);
            }

            &.is-active {
              border-color: var(--color-success-line);
              background: var(--color-success-soft);
              color: var(--color-success);
            }

            &.is-modified {
              border-color: var(--color-warning-line);
              background: var(--color-warning-soft);
              color: var(--color-warning);
            }

            &:disabled {
              cursor: not-allowed;
              opacity: 0.55;
            }

            .rule-mount-icon {
              width: 15px;
              height: 15px;
              object-fit: contain;
            }

            .rule-mount-state {
              font-size: var(--font-size-xs);
              opacity: 0.85;
            }
          }

          .rule-mount-compare {
            height: 28px;
            padding: 0 7px;
            border: 1px solid var(--color-warning-line);
            border-radius: 999px;
            background: var(--color-panel);
            color: var(--color-warning);
            cursor: pointer;
            font-size: var(--font-size-xs);

            &:hover:not(:disabled) {
              border-color: var(--color-warning);
              background: var(--color-warning-soft);
            }
          }
        }
      }
    }

    .rule-drawer-tabs {
      display: flex;
      flex: none;
      align-items: center;
      justify-content: space-between;
      gap: 8px;
      padding: 8px 18px;
      border-bottom: 1px solid var(--color-line);

      .rule-drawer-tab-list {
        display: flex;
        align-items: center;
        gap: 6px;

        .rule-drawer-tab {
          display: inline-flex;
          align-items: center;
          height: 32px;
          padding: 0 10px;
          border: 1px solid transparent;
          border-radius: 6px;
          background: transparent;
          color: var(--color-text-muted);
          cursor: pointer;
          font-size: var(--font-size-sm);
          white-space: nowrap;

          &:hover {
            background: var(--color-panel-soft);
            color: var(--color-text);
          }

          &.is-active {
            border-color: var(--color-info-line);
            background: var(--color-primary-soft);
            color: var(--color-primary);
          }
        }
      }
    }

    .rule-drawer-body {
      display: flex;
      min-height: 0;
      flex: 1;
      flex-direction: column;
      overflow: auto;
      padding: 14px 18px;

      .rule-content-section {
        display: flex;
        min-height: 0;
        flex: 1;
        flex-direction: column;

        .rule-code-card {
          display: flex;
          min-height: 0;
          flex: 1;
          overflow: hidden;
          border: 1px solid var(--color-line);
          border-radius: 8px;
          background: var(--color-panel-soft);

          .rule-code-block {
            flex: 1;
            overflow: auto;
            margin: 0;
            padding: 12px 14px;
            color: var(--color-text);
            font-family:
              ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
            font-size: var(--font-size-sm);
            line-height: 1.65;
            white-space: pre-wrap;
            overflow-wrap: anywhere;
          }
        }

        .rule-empty-hint {
          display: flex;
          min-height: 160px;
          align-items: center;
          justify-content: center;
          border: 1px dashed var(--color-line);
          border-radius: 8px;
          color: var(--color-text-muted);
          font-size: var(--font-size-sm);
        }
      }

      .rule-meta-section {
        display: flex;
        flex-direction: column;
        gap: 12px;

        .rule-meta-grid {
          display: grid;
          grid-template-columns: repeat(2, minmax(0, 1fr));
          gap: 8px 12px;
          margin: 0;
          padding: 10px 12px;
          border: 1px solid var(--color-line);
          border-radius: 8px;
          background: var(--color-panel-soft);

          .rule-meta-cell {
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
            }
          }
        }

        .rule-path-card {
          display: flex;
          flex-direction: column;
          gap: 6px;
          padding: 10px 12px;
          border: 1px solid var(--color-line);
          border-radius: 8px;
          background: var(--color-panel-soft);

          .rule-path-head {
            display: flex;
            align-items: center;
            justify-content: space-between;
            gap: 8px;

            .rule-path-label {
              color: var(--color-text-soft);
              font-size: var(--font-size-xs);
            }

            .rule-path-actions {
              display: flex;
              align-items: center;
              gap: 6px;
            }
          }

          .rule-path-text {
            margin: 0;
            color: var(--color-text);
            font-size: var(--font-size-sm);
            line-height: 1.5;
            overflow-wrap: anywhere;
          }
        }
      }
    }

    .rule-drawer-footer {
      display: flex;
      flex: none;
      align-items: center;
      justify-content: space-between;
      gap: 10px;
      padding: 12px 18px;
      border-top: 1px solid var(--color-line);
      background: var(--color-panel);

      .rule-drawer-footer-left,
      .rule-drawer-footer-right {
        display: flex;
        align-items: center;
        gap: 8px;
      }

      .rule-delete-confirm {
        display: inline-flex;
        align-items: center;
        gap: 6px;

        .rule-delete-confirm-text {
          color: var(--color-danger);
          font-size: var(--font-size-sm);
          white-space: nowrap;
        }
      }
    }

    .rule-drawer-btn {
      display: inline-flex;
      flex: none;
      align-items: center;
      justify-content: center;
      gap: 5px;
      height: 36px;
      padding: 0 11px;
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

      &.is-primary {
        border-color: var(--color-primary-solid);
        background: var(--color-primary-solid);
        color: #ffffff;

        &:hover:not(:disabled) {
          border-color: var(--color-primary-solid);
          background: var(--color-primary-solid);
          color: #ffffff;
          opacity: 0.92;
        }
      }

      &.is-warning {
        border-color: var(--color-warning-line);
        background: var(--color-warning-soft);
        color: var(--color-warning);

        &:hover:not(:disabled) {
          border-color: var(--color-warning);
          background: var(--color-warning-soft);
          color: var(--color-warning);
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

      &.is-danger-solid {
        border-color: var(--color-danger);
        background: var(--color-danger);
        color: #ffffff;

        &:hover:not(:disabled) {
          border-color: var(--color-danger);
          background: var(--color-danger);
          color: #ffffff;
          opacity: 0.92;
        }
      }

      &:disabled {
        cursor: not-allowed;
        opacity: 0.5;
      }
    }

    .rule-mini-btn {
      display: inline-flex;
      flex: none;
      align-items: center;
      gap: 4px;
      height: 28px;
      padding: 0 8px;
      border: 1px solid var(--color-line);
      border-radius: 5px;
      background: var(--color-panel);
      color: var(--color-text-muted);
      cursor: pointer;
      font-size: var(--font-size-xs);
      white-space: nowrap;

      &:hover:not(:disabled) {
        border-color: var(--color-primary);
        color: var(--color-primary);
      }

      &:disabled {
        cursor: not-allowed;
        opacity: 0.45;
      }
    }

    .rule-mono {
      font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
      overflow-wrap: anywhere;
    }
  }
}
</style>
