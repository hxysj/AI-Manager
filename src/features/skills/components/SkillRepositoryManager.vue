<template>
  <section class="skill-repository-manager">
    <header class="manager-header">
      <button class="manager-button" type="button" @click="$emit('back')">
        <ArrowLeft :size="15" />
        <span class="btn-label">返回</span>
      </button>
      <div class="manager-title-group">
        <h1 class="manager-title">管理技能仓库</h1>
      </div>
      <div class="manager-header-right">
        <div class="manager-stats">
          <span class="stat-pill">
            <Library :size="13" />
            <span class="stat-text">{{ repositories.length }} 个仓库</span>
          </span>
          <span class="stat-pill accent-pill">
            <Layers :size="13" />
            <span class="stat-text">{{ repositorySkillCount }} 个 Skill</span>
          </span>
          <span v-if="unsyncedCount" class="stat-pill warning-pill">
            <RefreshCw :size="13" />
            <span class="stat-text">{{ unsyncedCount }} 个未同步</span>
          </span>
          <span v-if="errorCount" class="stat-pill error-pill">
            <AlertTriangle :size="13" />
            <span class="stat-text">{{ errorCount }} 个异常</span>
          </span>
        </div>
        <button
          v-if="repositories.length"
          class="manager-button"
          type="button"
          @click="$emit('refresh-all')"
        >
          <RefreshCw :size="15" />
          <span class="btn-label">刷新全部</span>
        </button>
        <button
          class="manager-button primary-button"
          type="button"
          @click="openAddModal"
        >
          <Plus :size="15" />
          <span class="btn-label">添加仓库</span>
        </button>
      </div>
    </header>

    <section class="list-card">
      <div class="list-toolbar">
        <div class="list-toolbar-left">
          <h2 class="list-title">已添加仓库</h2>
          <div
            v-if="repositories.length"
            class="status-tabs"
            role="tablist"
            aria-label="仓库状态筛选"
          >
            <button
              v-for="tab in statusTabs"
              :key="tab.id"
              class="status-tab"
              :class="{ 'is-active': statusFilter === tab.id }"
              type="button"
              role="tab"
              :aria-selected="statusFilter === tab.id"
              @click="statusFilter = tab.id"
            >
              <span class="tab-label">{{ tab.label }}</span>
              <span class="tab-count">{{ tab.count }}</span>
            </button>
          </div>
        </div>

        <div v-if="repositories.length" class="list-search-box">
          <Search :size="14" />
          <input
            v-model.trim="searchQuery"
            class="list-search-input"
            type="text"
            placeholder="筛选仓库名或地址"
          />
          <button
            v-if="searchQuery"
            class="input-clear"
            type="button"
            aria-label="清空筛选"
            @click="searchQuery = ''"
          >
            <X :size="12" />
          </button>
        </div>
      </div>

      <div v-if="filteredRepositories.length" class="repo-list">
        <article
          v-for="repository in filteredRepositories"
          :key="repository.id"
          class="repo-item"
          :class="{ 'is-error': repository.status === 'error' }"
        >
          <div class="item-top-row">
            <div
              class="item-icon"
              :class="{ 'is-error': repository.status === 'error' }"
            >
              <AlertTriangle v-if="repository.status === 'error'" :size="17" />
              <Library v-else :size="17" />
            </div>

            <div class="item-main">
              <div class="item-title-row">
                <span class="item-name" :title="repository.name">{{
                  repository.name
                }}</span>
                <span
                  class="item-status-pill"
                  :class="getStatusClass(repository)"
                >
                  {{ getStatusLabel(repository) }}
                </span>
              </div>

              <div class="item-source-row">
                <span class="item-source" :title="repository.source">{{
                  repository.source
                }}</span>
                <button
                  class="copy-source-btn"
                  type="button"
                  title="复制仓库地址"
                  @click="copySource(repository.source)"
                >
                  <Copy :size="12" />
                </button>
              </div>

              <div class="item-meta-pills">
                <span class="meta-pill">
                  <GitBranch :size="12" />
                  <span class="pill-text">{{
                    isUnsynced(repository)
                      ? "尚未同步，点击刷新拉取"
                      : `识别到 ${repository.skills.length} 个 Skill`
                  }}</span>
                </span>
              </div>
            </div>

            <div class="item-actions">
              <button
                class="item-action-btn"
                type="button"
                title="刷新仓库"
                @click="$emit('refresh-repository', repository)"
              >
                <RefreshCw :size="14" />
                <span class="btn-label">刷新</span>
              </button>
              <button
                class="item-action-btn icon-only"
                type="button"
                title="打开 GitHub"
                aria-label="打开 GitHub"
                @click="openRepository(repository)"
              >
                <ArrowUpRight :size="15" />
              </button>
              <button
                class="item-action-btn icon-only danger-btn"
                type="button"
                title="删除仓库"
                aria-label="删除仓库"
                @click="confirmRemoveId = repository.id"
              >
                <Trash2 :size="14" />
              </button>
            </div>
          </div>

          <div
            v-if="repository.status === 'error'"
            class="item-error-banner"
            role="alert"
          >
            <AlertTriangle :size="14" />
            <span class="error-text">{{ repository.error }}</span>
          </div>

          <div
            v-if="confirmRemoveId === repository.id"
            class="item-confirm-banner"
            role="alert"
          >
            <span class="confirm-text">
              确认移除仓库「{{ repository.name }}」？已安装的本地 Skill
              不会被删除。
            </span>
            <div class="confirm-actions">
              <button
                class="item-action-btn"
                type="button"
                @click="confirmRemoveId = ''"
              >
                <span class="btn-label">取消</span>
              </button>
              <button
                class="item-action-btn danger-solid-btn"
                type="button"
                @click="confirmRemoveRepository(repository)"
              >
                <span class="btn-label">确认删除</span>
              </button>
            </div>
          </div>
        </article>
      </div>

      <div v-else class="list-empty">
        <div class="empty-icon">
          <Library :size="28" />
        </div>
        <span class="empty-title">
          {{ repositories.length ? "没有匹配的仓库" : "暂无技能仓库" }}
        </span>
        <span class="empty-desc">
          {{
            repositories.length
              ? "调整状态筛选或关键词后再试。"
              : "点击右上角“添加仓库”输入 GitHub 仓库地址，会自动扫描可用的 Skill。"
          }}
        </span>
      </div>
    </section>

    <BaseModal
      v-if="showAddModal"
      class="add-repo-modal"
      title="添加 GitHub 仓库"
      description="识别仓库里的 SKILL.md，并将父目录作为 Skill 来源。"
      @close="closeAddModal"
    >
      <form class="add-modal-form" @submit.prevent="addRepository">
        <label class="form-field">
          <span class="field-label">仓库地址</span>
          <div class="input-box">
            <Link2 :size="14" />
            <input
              v-model.trim="repositorySource"
              class="text-input"
              type="text"
              placeholder="https://github.com/owner/repo 或 owner/repo"
              autofocus
            />
            <button
              v-if="repositorySource"
              class="input-clear"
              type="button"
              aria-label="清空仓库地址"
              @click="repositorySource = ''"
            >
              <X :size="12" />
            </button>
          </div>
        </label>

        <label class="form-field">
          <span class="field-label">分支（可选）</span>
          <div class="input-box">
            <GitBranch :size="14" />
            <input
              v-model.trim="repositoryBranch"
              class="text-input"
              type="text"
              placeholder="留空使用默认分支"
            />
          </div>
        </label>

        <footer class="add-modal-footer">
          <button class="manager-button" type="button" @click="closeAddModal">
            <span class="btn-label">取消</span>
          </button>
          <button class="manager-button primary-button" type="submit">
            <Plus :size="15" />
            <span class="btn-label">添加仓库</span>
          </button>
        </footer>
      </form>
    </BaseModal>
  </section>
</template>

<script setup>
import { computed, ref } from "vue"
import {
  AlertTriangle,
  ArrowLeft,
  Copy,
  ArrowUpRight,
  GitBranch,
  Layers,
  Library,
  Link2,
  Plus,
  RefreshCw,
  Search,
  Trash2,
  X
} from "lucide-vue-next"
import BaseModal from "@/components/BaseModal.vue"
import { systemApi } from "@/api"
import { createMessage } from "@/utils/message"

const props = defineProps({
  repositories: {
    type: Array,
    default: () => []
  }
})

const emit = defineEmits([
  "add-repository",
  "back",
  "refresh-repository",
  "remove-repository"
])

const showAddModal = ref(false)
const repositorySource = ref("")
const repositoryBranch = ref("")
const statusFilter = ref("all")
const searchQuery = ref("")
const confirmRemoveId = ref("")

const repositorySkillCount = computed(() =>
  props.repositories.reduce(
    (total, repository) => total + repository.skills.length,
    0
  )
)

// 后端从未拉取过缓存时 lastSyncedAt 为 0，前端明确标记为未同步
function isUnsynced(repository) {
  return repository.status !== "error" && !Number(repository.lastSyncedAt || 0)
}

function getStatusClass(repository) {
  if (repository.status === "error") return "is-error"
  if (isUnsynced(repository)) return "is-warning"
  return "is-ok"
}

function getStatusLabel(repository) {
  if (repository.status === "error") return "访问异常"
  if (isUnsynced(repository)) return "未同步"
  return "访问正常"
}

const errorCount = computed(
  () =>
    props.repositories.filter((repository) => repository.status === "error")
      .length
)

const unsyncedCount = computed(
  () => props.repositories.filter((repository) => isUnsynced(repository)).length
)

const statusTabs = computed(() => {
  const total = props.repositories.length
  const errors = errorCount.value
  const unsynced = unsyncedCount.value
  return [
    { id: "all", label: "全部", count: total },
    { id: "ok", label: "正常", count: total - errors - unsynced },
    { id: "unsynced", label: "未同步", count: unsynced },
    { id: "error", label: "异常", count: errors }
  ]
})

const filteredRepositories = computed(() => {
  const keyword = searchQuery.value.toLowerCase()
  return props.repositories.filter((repository) => {
    const isError = repository.status === "error"
    const unsynced = isUnsynced(repository)
    if (statusFilter.value === "ok" && (isError || unsynced)) return false
    if (statusFilter.value === "unsynced" && !unsynced) return false
    if (statusFilter.value === "error" && !isError) return false
    if (!keyword) return true
    return [repository.name, repository.source, repository.branch]
      .filter(Boolean)
      .join(" ")
      .toLowerCase()
      .includes(keyword)
  })
})

function openAddModal() {
  showAddModal.value = true
}

function closeAddModal() {
  showAddModal.value = false
  repositorySource.value = ""
  repositoryBranch.value = ""
}

function addRepository() {
  if (!repositorySource.value) {
    createMessage.warning("请输入 GitHub 仓库地址。")
    return
  }

  emit("add-repository", {
    source: repositorySource.value,
    branch: repositoryBranch.value
  })
  closeAddModal()
}

function confirmRemoveRepository(repository) {
  confirmRemoveId.value = ""
  emit("remove-repository", repository)
}

async function copySource(source) {
  if (!source) return
  try {
    await navigator.clipboard.writeText(source)
    createMessage.success("已复制仓库地址")
  } catch {
    createMessage.error("复制失败，请检查剪贴板权限")
  }
}

async function openRepository(repository) {
  try {
    await systemApi.openExternal({
      url: repository.htmlUrl
    })
  } catch (error) {
    createMessage.error(error.message)
  }
}
</script>

<style scoped lang="less">
.skill-repository-manager {
  --rm-accent: #2563eb;
  --rm-accent-hover: #1d4ed8;
  --rm-accent-soft: rgba(37, 99, 235, 0.09);
  --rm-accent-border: rgba(37, 99, 235, 0.28);
  --rm-teal: #0d9488;
  --rm-teal-soft: rgba(13, 148, 136, 0.11);
  --rm-rose: #e11d48;
  --rm-rose-hover: #be123c;
  --rm-rose-soft: rgba(225, 29, 72, 0.09);
  --rm-rose-border: rgba(225, 29, 72, 0.28);

  display: flex;
  min-height: 0;
  flex: 1;
  flex-direction: column;
  gap: 14px;
  overflow: hidden;
  color: var(--color-text);

  .manager-button {
    display: inline-flex;
    height: 34px;
    flex: none;
    align-items: center;
    justify-content: center;
    gap: 6px;
    padding: 0 13px;
    border: 1px solid var(--color-line);
    border-radius: 9px;
    background: var(--color-panel);
    color: var(--color-text);
    font-size: 13px;
    white-space: nowrap;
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

    .btn-label {
      line-height: 1;
    }

    &:hover {
      border-color: var(--rm-accent-border);
      background: var(--color-panel-soft);
    }

    &.primary-button {
      border-color: var(--rm-accent);
      background: var(--rm-accent);
      color: #fff;

      &:hover {
        border-color: var(--rm-accent-hover);
        background: var(--rm-accent-hover);
      }
    }
  }

  .input-clear {
    display: inline-flex;
    width: 20px;
    height: 20px;
    flex: none;
    align-items: center;
    justify-content: center;
    border: none;
    border-radius: 50%;
    background: transparent;
    color: var(--color-text-muted);
    cursor: pointer;

    &:hover {
      background: var(--color-line);
      color: var(--color-text);
    }
  }

  .manager-header {
    display: flex;
    flex: none;
    flex-wrap: wrap;
    align-items: center;
    gap: 14px;

    .manager-title-group {
      display: flex;
      min-width: 0;
      flex: 1;
      align-items: center;

      .manager-title {
        margin: 0;
        font-size: 20px;
        line-height: 1.2;
      }
    }

    .manager-header-right {
      display: flex;
      flex: none;
      align-items: center;
      gap: 10px;

      .manager-stats {
        display: flex;
        flex: none;
        align-items: center;
        gap: 8px;

        .stat-pill {
          display: inline-flex;
          align-items: center;
          gap: 6px;
          padding: 6px 10px;
          border: 1px solid var(--color-line);
          border-radius: 999px;
          background: var(--color-panel);
          color: var(--color-text-muted);
          font-size: 12px;

          :deep(.lucide) {
            display: block;
            flex: none;
            transform: translateY(-1px);
          }

          .stat-text {
            line-height: 1;
          }

          &.accent-pill {
            border-color: var(--rm-accent-border);
            background: var(--rm-accent-soft);
            color: var(--rm-accent);
          }

          &.warning-pill {
            color: #d97706;
            background: rgba(217, 119, 6, 0.1);
            border-color: rgba(217, 119, 6, 0.24);
          }

          &.error-pill {
            border-color: var(--rm-rose-border);
            background: var(--rm-rose-soft);
            color: var(--rm-rose);
          }
        }
      }
    }
  }

  .list-card {
    display: flex;
    min-height: 0;
    flex: 1;
    flex-direction: column;
    border: 1px solid var(--color-line);
    border-radius: 14px;
    background: var(--color-panel);
    overflow: hidden;

    .list-toolbar {
      display: flex;
      flex: none;
      flex-wrap: wrap;
      align-items: center;
      justify-content: space-between;
      gap: 12px;
      padding: 12px 18px;
      border-bottom: 1px solid var(--color-line);
      background: var(--color-panel-soft);

      .list-toolbar-left {
        display: flex;
        align-items: center;
        gap: 12px;

        .list-title {
          margin: 0;
          font-size: 14px;
          line-height: 1;
        }

        .status-tabs {
          display: flex;
          align-items: center;
          gap: 4px;

          .status-tab {
            display: inline-flex;
            align-items: center;
            gap: 5px;
            padding: 5px 9px;
            border: 1px solid transparent;
            border-radius: 8px;
            background: transparent;
            color: var(--color-text-muted);
            font-size: 12px;
            cursor: pointer;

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
              border-color: var(--rm-accent-border);
              background: var(--color-panel);
              color: var(--rm-accent);

              .tab-count {
                background: var(--rm-accent-soft);
                color: var(--rm-accent);
              }
            }
          }
        }
      }

      .list-search-box {
        display: flex;
        width: 220px;
        height: 32px;
        align-items: center;
        gap: 7px;
        padding: 0 10px;
        border: 1px solid var(--color-line);
        border-radius: 8px;
        background: var(--color-panel);
        color: var(--color-text-muted);

        &:focus-within {
          border-color: var(--rm-accent);
        }

        .list-search-input {
          min-width: 0;
          flex: 1;
          border: none;
          background: transparent;
          color: var(--color-text);
          font-size: 12px;
          outline: none;
        }
      }
    }

    .repo-list {
      display: flex;
      min-height: 0;
      flex: 1;
      flex-direction: column;
      gap: 10px;
      padding: 14px 18px;
      overflow-y: auto;

      .repo-item {
        display: flex;
        flex-direction: column;
        gap: 10px;
        padding: 14px 16px;
        border: 1px solid var(--color-line);
        border-radius: 12px;
        background: transparent;
        transition: border-color 0.15s ease;

        &:hover {
          border-color: var(--rm-accent-border);
        }

        &.is-error {
          border-color: var(--rm-rose-border);
        }

        .item-top-row {
          display: flex;
          align-items: flex-start;
          gap: 12px;

          .item-icon {
            display: flex;
            width: 38px;
            height: 38px;
            flex: none;
            align-items: center;
            justify-content: center;
            border-radius: 10px;
            background: var(--rm-accent-soft);
            color: var(--rm-accent);

            &.is-error {
              background: var(--rm-rose-soft);
              color: var(--rm-rose);
            }
          }

          .item-main {
            display: flex;
            min-width: 0;
            flex: 1;
            flex-direction: column;
            gap: 6px;

            .item-title-row {
              display: flex;
              align-items: center;
              gap: 8px;

              .item-name {
                min-width: 0;
                overflow: hidden;
                color: var(--color-text);
                font-size: 14px;
                text-overflow: ellipsis;
                white-space: nowrap;
              }

              .item-status-pill {
                flex: none;
                padding: 3px 8px;
                border-radius: 999px;
                font-size: 11px;
                line-height: 1;

                &.is-ok {
                  background: var(--rm-teal-soft);
                  color: var(--rm-teal);
                }

                &.is-warning {
                  color: #d97706;
                  background: rgba(217, 119, 6, 0.1);
                }

                &.is-error {
                  background: var(--rm-rose-soft);
                  color: var(--rm-rose);
                }
              }
            }

            .item-source-row {
              display: flex;
              align-items: center;
              gap: 6px;

              .item-source {
                min-width: 0;
                overflow: hidden;
                color: var(--color-text-muted);
                font-family:
                  ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
                font-size: 12px;
                text-overflow: ellipsis;
                white-space: nowrap;
              }

              .copy-source-btn {
                display: inline-flex;
                width: 22px;
                height: 22px;
                flex: none;
                align-items: center;
                justify-content: center;
                border: none;
                border-radius: 6px;
                background: transparent;
                color: var(--color-text-muted);
                cursor: pointer;

                &:hover {
                  background: var(--color-line);
                  color: var(--rm-accent);
                }
              }
            }

            .item-meta-pills {
              display: flex;
              flex-wrap: wrap;
              align-items: center;
              gap: 6px;

              .meta-pill {
                display: inline-flex;
                align-items: center;
                gap: 5px;
                padding: 4px 8px;
                border: 1px solid var(--color-line);
                border-radius: 999px;
                background: var(--color-panel);
                color: var(--color-text-muted);
                font-size: 11px;

                :deep(.lucide) {
                  display: block;
                  flex: none;
                  transform: translateY(-1px);
                }

                .pill-text {
                  line-height: 1;
                }
              }
            }
          }

          .item-actions {
            display: flex;
            flex: none;
            align-items: center;
            gap: 6px;
          }
        }

        .item-action-btn {
          display: inline-flex;
          height: 32px;
          flex: none;
          align-items: center;
          justify-content: center;
          gap: 5px;
          padding: 0 10px;
          border: 1px solid var(--color-line);
          border-radius: 8px;
          background: var(--color-panel);
          color: var(--color-text);
          font-size: 12px;
          cursor: pointer;
          transition:
            border-color 0.15s ease,
            background-color 0.15s ease,
            color 0.15s ease;

          :deep(.lucide) {
            display: block;
            flex: none;
            transform: translateY(-1px);
          }

          .btn-label {
            line-height: 1;
          }

          &:hover {
            border-color: var(--rm-accent-border);
            color: var(--rm-accent);
          }

          &.icon-only {
            width: 32px;
            padding: 0;
          }

          &.danger-btn {
            color: var(--rm-rose);

            &:hover {
              border-color: var(--rm-rose-border);
              background: var(--rm-rose-soft);
              color: var(--rm-rose);
            }
          }

          &.danger-solid-btn {
            border-color: var(--rm-rose);
            background: var(--rm-rose);
            color: #fff;

            &:hover {
              border-color: var(--rm-rose-hover);
              background: var(--rm-rose-hover);
              color: #fff;
            }
          }
        }

        .item-error-banner {
          display: flex;
          align-items: flex-start;
          gap: 7px;
          padding: 9px 12px;
          border: 1px solid var(--rm-rose-border);
          border-radius: 9px;
          background: var(--rm-rose-soft);
          color: var(--rm-rose);
          font-size: 12px;
          line-height: 1.5;

          :deep(.lucide) {
            display: block;
            flex: none;
            margin-top: 2px;
          }

          .error-text {
            min-width: 0;
            word-break: break-word;
          }
        }

        .item-confirm-banner {
          display: flex;
          flex-wrap: wrap;
          align-items: center;
          justify-content: space-between;
          gap: 10px;
          padding: 9px 12px;
          border: 1px solid var(--rm-rose-border);
          border-radius: 9px;
          background: var(--rm-rose-soft);

          .confirm-text {
            color: var(--rm-rose);
            font-size: 12px;
            line-height: 1.45;
          }

          .confirm-actions {
            display: flex;
            align-items: center;
            gap: 8px;
          }
        }
      }
    }

    .list-empty {
      display: flex;
      flex: 1;
      flex-direction: column;
      align-items: center;
      justify-content: center;
      gap: 10px;
      padding: 40px 24px;
      text-align: center;

      .empty-icon {
        display: flex;
        width: 56px;
        height: 56px;
        align-items: center;
        justify-content: center;
        border-radius: 16px;
        background: var(--rm-accent-soft);
        color: var(--rm-accent);
      }

      .empty-title {
        color: var(--color-text);
        font-size: 15px;
      }

      .empty-desc {
        color: var(--color-text-muted);
        font-size: 13px;
      }
    }
  }

  .add-repo-modal {
    :deep(.base-modal__panel) {
      width: 480px;
      max-width: calc(100vw - 48px);
      border-radius: 14px;
    }

    .add-modal-form {
      display: flex;
      flex-direction: column;
      gap: 14px;

      .form-field {
        display: flex;
        flex-direction: column;
        gap: 6px;

        .field-label {
          color: var(--color-text-muted);
          font-size: 12px;
          line-height: 1;
        }

        .input-box {
          display: flex;
          height: 36px;
          align-items: center;
          gap: 8px;
          padding: 0 10px;
          border: 1px solid var(--color-line);
          border-radius: 9px;
          background: var(--color-panel-soft);
          color: var(--color-text-muted);
          transition:
            border-color 0.15s ease,
            background-color 0.15s ease;

          &:focus-within {
            border-color: var(--rm-accent);
            background: var(--color-panel);
          }

          :deep(.lucide) {
            display: block;
            flex: none;
            transform: translateY(-1px);
          }

          .text-input {
            min-width: 0;
            flex: 1;
            border: none;
            background: transparent;
            color: var(--color-text);
            font-size: 13px;
            outline: none;
          }
        }
      }

      .add-modal-footer {
        display: flex;
        align-items: center;
        justify-content: flex-end;
        gap: 8px;
        padding-top: 6px;
      }
    }
  }
}
</style>
