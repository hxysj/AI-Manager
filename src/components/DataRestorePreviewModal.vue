<template>
  <BaseModal
    class="restore-dialog"
    title="选择要恢复的内容"
    :description="description"
    role="dialog"
    aria-modal="true"
    aria-label="选择要恢复的内容"
    @close="handleClose"
  >
    <form class="restore-form" @submit.prevent="submit">
      <div class="restore-toolbar">
        <div class="restore-filters" role="group" aria-label="差异类型">
          <button
            v-for="filter in filters"
            :key="filter.id"
            class="restore-filter"
            type="button"
            :aria-pressed="activeFilter === filter.id"
            :title="
              filter.id === 'local-only'
                ? '仅显示本次对照的数据库记录'
                : undefined
            "
            @click="activeFilter = filter.id"
          >
            {{ filter.label }}
            <span class="restore-filter-count">{{ filter.count }}</span>
          </button>
        </div>
        <label v-if="items.length" class="restore-search">
          <Search :size="15" aria-hidden="true" />
          <input
            v-model="searchText"
            type="search"
            placeholder="搜索项目"
            aria-label="搜索恢复项目"
          />
        </label>
      </div>

      <div v-if="items.length" class="restore-workspace">
        <aside class="restore-entries" aria-label="恢复项目">
          <label class="restore-select-all">
            <input
              type="checkbox"
              :checked="allVisibleSelected"
              :indeterminate="visibleSelectedCount > 0 && !allVisibleSelected"
              :disabled="loading || !selectableItems.length"
              @change="selectVisible($event.target.checked)"
            />
            <span
              >全选
              <span class="restore-entry-count"
                >（{{ selectableItems.length }} 项）</span
              ></span
            >
          </label>
          <div class="restore-list">
            <div
              v-for="item in visibleItems"
              :key="item.key"
              class="restore-entry"
              :class="{ 'restore-entry-active': activeItem?.key === item.key }"
            >
              <input
                v-model="selectedKeys"
                type="checkbox"
                :value="item.key"
                :aria-label="`${item.status === 'local-only' ? '本地保留' : '恢复'} ${item.type} ${item.name}`"
                :disabled="loading || item.status === 'local-only'"
              />
              <button
                class="restore-entry-button"
                type="button"
                :aria-current="
                  activeItem?.key === item.key ? 'true' : undefined
                "
                :title="item.name"
                @click="activeKey = item.key"
              >
                <span class="restore-entry-name">{{ item.name }}</span>
                <span class="restore-entry-meta">
                  <span class="restore-entry-type">{{ item.type }}</span>
                  <span
                    v-if="item.status === 'added'"
                    class="restore-entry-added"
                    >{{ cloud ? "仅云端" : "仅备份" }}</span
                  >
                  <span v-else-if="item.status === 'local-only'">仅本地</span>
                </span>
              </button>
            </div>
          </div>
        </aside>

        <section v-if="activeItem" class="restore-detail" aria-label="项目差异">
          <header class="restore-detail-header">
            <div class="restore-detail-title">
              <h3 data-emphasis class="restore-name">{{ activeItem.name }}</h3>
              <p class="restore-path" :title="activeItem.path">
                {{ activeItem.path }}
              </p>
            </div>
            <label
              v-if="
                activeItem.status === 'conflict' &&
                changedRows.length < compareRows.length
              "
              class="restore-show-same"
            >
              <input v-model="showSame" type="checkbox" />
              显示相同内容
            </label>
          </header>
          <div :key="activeItem.key" class="restore-detail-content">
            <div class="restore-comparison" tabindex="0" aria-label="对照内容">
              <div data-emphasis class="restore-column-head">
                <Laptop :size="19" aria-hidden="true" />
                <span class="restore-column-label">本地（当前）</span>
              </div>
              <div
                data-emphasis
                class="restore-column-head restore-column-backup"
              >
                <component
                  :is="cloud ? Cloud : Archive"
                  :size="19"
                  aria-hidden="true"
                />
                <span class="restore-column-label">{{
                  cloud ? `云端（${backupLabel}）` : backupLabel
                }}</span>
              </div>
              <template v-if="activeItem.status !== 'conflict'">
                <div
                  class="restore-cell"
                  :class="{
                    'restore-cell-missing': activeItem.status === 'added'
                  }"
                >
                  {{
                    activeItem.status === "added"
                      ? "本地没有此项目"
                      : activeItem.currentContent || "空内容"
                  }}
                </div>
                <div
                  class="restore-cell restore-cell-backup"
                  :class="{
                    'restore-cell-missing': activeItem.status === 'local-only'
                  }"
                >
                  {{
                    activeItem.status === "local-only"
                      ? `${backupSide}没有此项目`
                      : activeItem.backupContent || "空内容"
                  }}
                </div>
              </template>
              <template v-for="row in visibleCompareRows" :key="row.key">
                <div
                  v-for="side in ['current', 'backup']"
                  :key="side"
                  class="restore-cell"
                  :class="{
                    'restore-cell-backup': side === 'backup',
                    'restore-cell-different': row.changed
                  }"
                >
                  <span v-if="row.field" class="restore-field">{{
                    row.field
                  }}</span>
                  <span
                    class="restore-value"
                    :class="{ 'restore-cell-missing': row[side] === undefined }"
                    :title="row.field === '过期时间' ? row[side] : undefined"
                  >
                    {{ formatCompareValue(row.field, row[side]) }}
                  </span>
                </div>
              </template>
              <p
                v-if="
                  activeItem.status === 'conflict' && !visibleCompareRows.length
                "
                class="restore-compare-empty"
              >
                此项目可显示的内容相同。
              </p>
            </div>
            <div class="restore-difference-note">
              <Info :size="17" aria-hidden="true" />
              <span data-emphasis class="restore-difference-title">{{
                differenceNote.title
              }}</span>
              <span class="restore-difference-text">{{
                differenceNote.text
              }}</span>
            </div>
          </div>
        </section>
        <div v-else class="restore-empty">
          {{
            activeFilter === "local-only" && !searchText
              ? "本次对照的数据库没有仅本地的记录"
              : "没有匹配的项目"
          }}
        </div>
      </div>
      <div v-else class="restore-empty restore-empty-preview">
        本机与此备份没有可恢复的差异
      </div>

      <footer class="restore-footer">
        <div class="restore-summary" aria-live="polite">
          <span v-if="selectedKeys.size" data-emphasis
            >覆盖 {{ selectedConflictCount }} 项 · 新增
            {{ selectedKeys.size - selectedConflictCount }} 项</span
          >
          <span class="restore-hint">{{
            selectedKeys.size
              ? "有关联的项目请一起勾选。"
              : "勾选要恢复的项目，本机独有项目会保留。"
          }}</span>
        </div>
        <div class="restore-actions">
          <button
            class="restore-action"
            type="button"
            :disabled="loading"
            @click="handleClose"
          >
            取消
          </button>
          <button
            class="restore-action restore-action-primary"
            type="submit"
            :disabled="loading || !selectedKeys.size"
          >
            {{ loading ? "恢复中…" : `恢复 ${selectedKeys.size} 项` }}
          </button>
        </div>
      </footer>
    </form>
  </BaseModal>
</template>

<script setup>
import { computed, ref, watch } from "vue"
import { Archive, Cloud, Info, Laptop, Search } from "lucide-vue-next"
import BaseModal from "@/components/BaseModal.vue"
import { formatDateTime } from "@/utils/formatters.js"

const props = defineProps({
  preview: { type: Object, required: true },
  description: { type: String, default: "" },
  backupLabel: { type: String, default: "本地备份" },
  cloud: { type: Boolean, default: false },
  loading: { type: Boolean, default: false }
})
const emit = defineEmits(["close", "submit"])

const activeFilter = ref("all")
const searchText = ref("")
const activeKey = ref("")
const selectedKeys = ref(new Set())
const showSame = ref(false)

const conflicts = computed(() => props.preview.conflicts || [])
const additions = computed(() => props.preview.added || [])
const localOnly = computed(() => props.preview.localOnly || [])
const restorableItems = computed(() => [...conflicts.value, ...additions.value])
const items = computed(() => [...restorableItems.value, ...localOnly.value])
const backupSide = computed(() => (props.cloud ? "云端" : "备份"))
const filters = computed(() => [
  { id: "all", label: "全部", count: items.value.length },
  { id: "conflict", label: "有差异", count: conflicts.value.length },
  {
    id: "added",
    label: `仅${backupSide.value}`,
    count: additions.value.length
  },
  { id: "local-only", label: "仅本地", count: localOnly.value.length }
])
const visibleItems = computed(() => {
  const query = searchText.value.trim().toLowerCase()
  return items.value.filter(
    (item) =>
      (activeFilter.value === "all" || activeFilter.value === item.status) &&
      (!query ||
        `${item.name} ${item.type} ${item.path}`.toLowerCase().includes(query))
  )
})
const activeItem = computed(
  () =>
    visibleItems.value.find((item) => item.key === activeKey.value) ||
    visibleItems.value[0]
)
const selectableItems = computed(() =>
  visibleItems.value.filter((item) => item.status !== "local-only")
)
const visibleSelectedCount = computed(
  () =>
    selectableItems.value.filter((item) => selectedKeys.value.has(item.key))
      .length
)
const allVisibleSelected = computed(
  () =>
    selectableItems.value.length > 0 &&
    visibleSelectedCount.value === selectableItems.value.length
)
const selectedConflictCount = computed(
  () =>
    conflicts.value.filter((item) => selectedKeys.value.has(item.key)).length
)
const compareRows = computed(() => {
  const item = activeItem.value
  if (item?.status !== "conflict") return []

  // 配置对象按字段对齐，新增或删除字段时不影响其他字段的对照。
  const currentObject = readCompareObject(item.currentContent)
  const backupObject = readCompareObject(item.backupContent)
  if (currentObject && backupObject) {
    const fields = new Set([
      ...Object.keys(currentObject),
      ...Object.keys(backupObject)
    ])
    return Array.from(fields, (field) => {
      const current = Object.hasOwn(currentObject, field)
        ? JSON.stringify(currentObject[field], null, 2)
        : undefined
      const backup = Object.hasOwn(backupObject, field)
        ? JSON.stringify(backupObject[field], null, 2)
        : undefined
      return { key: field, field, current, backup, changed: current !== backup }
    })
  }

  const currentLines = (item.currentContent || "").split(/\r?\n/)
  const backupLines = (item.backupContent || "").split(/\r?\n/)
  return Array.from(
    { length: Math.max(currentLines.length, backupLines.length) },
    (_, index) => ({
      key: index,
      current: currentLines[index],
      backup: backupLines[index],
      changed: currentLines[index] !== backupLines[index]
    })
  )
})
const changedRows = computed(() =>
  compareRows.value.filter((row) => row.changed)
)
const visibleCompareRows = computed(() =>
  showSame.value ? compareRows.value : changedRows.value
)
const differenceNote = computed(() => {
  switch (activeItem.value?.status) {
    case "added":
      return {
        title: `仅${backupSide.value}`,
        text: "勾选后将在本地新增此项目。"
      }
    case "local-only":
      return { title: "仅本地", text: "恢复时会保留此项目。" }
    default: {
      const fields = changedRows.value.map((row) => row.field).filter(Boolean)
      if (fields.length) {
        const fieldSummary = fields.slice(0, 3).join("、")
        return {
          title: "检测到差异",
          text:
            fields.length > 3
              ? `${fieldSummary}等 ${fields.length} 个字段不同。`
              : `${fieldSummary}不同。`
        }
      }
      return {
        title: "检测到差异",
        text: changedRows.value.length
          ? `共 ${changedRows.value.length} 行不同。`
          : "勾选后使用备份内容。"
      }
    }
  }
})

watch(
  () => props.preview,
  () => {
    activeFilter.value = "all"
    searchText.value = ""
    activeKey.value = ""
    selectedKeys.value = new Set()
    showSame.value = false
  }
)

function readCompareObject(content) {
  if (!content?.trimStart().startsWith("{")) return null
  try {
    return JSON.parse(content)
  } catch {
    return null
  }
}

function formatCompareValue(field, value) {
  if (value === undefined) return "—"
  // 凭据过期时间可能使用秒或毫秒，仅格式化展示值，原始值用于判定差异。
  if (field === "过期时间" && /^\d{10}(\d{3})?$/.test(value)) {
    return formatDateTime(Number(value) * (value.length === 10 ? 1000 : 1))
  }
  return value
}

function selectVisible(checked) {
  for (const item of selectableItems.value) {
    if (checked) selectedKeys.value.add(item.key)
    else selectedKeys.value.delete(item.key)
  }
}

function handleClose() {
  if (!props.loading) emit("close")
}

function submit() {
  if (props.loading || !selectedKeys.value.size) return
  // 未勾选的新增项也要显式跳过，避免走旧版自动合并逻辑。
  const choices = Object.fromEntries(
    restorableItems.value.map((item) => [
      item.key,
      selectedKeys.value.has(item.key) ? "backup" : "skip"
    ])
  )
  emit("submit", { choices })
}
</script>

<style scoped lang="less">
.restore-dialog {
  :deep(.base-modal__backdrop) {
    backdrop-filter: blur(4px);
  }

  :deep(.base-modal__panel) {
    --restore-gutter: 26px;
    width: min(1480px, 100%);
    border-radius: 14px;

    .base-modal__header {
      padding: 24px var(--restore-gutter) 18px;
    }

    .base-modal__content {
      padding: 0 var(--restore-gutter) 20px;
    }
  }

  .restore-form {
    display: flex;
    height: min(740px, calc(100vh - 154px));
    min-height: 0;
    flex-direction: column;
    gap: 14px;

    input[type="checkbox"] {
      width: 16px;
      height: 16px;
      flex: none;
      margin: 0;
      accent-color: var(--color-primary-solid);
      cursor: pointer;
    }

    .restore-toolbar {
      display: flex;
      flex: none;
      align-items: center;
      justify-content: space-between;
      gap: 12px;
      flex-wrap: wrap;

      .restore-filters {
        display: flex;
        overflow: hidden;
        border: 1px solid var(--color-line);
        border-radius: 999px;

        .restore-filter {
          min-height: 36px;
          padding: 5px 13px;
          border: 0;
          background: transparent;
          color: var(--color-text);
          cursor: pointer;
          white-space: nowrap;

          & + .restore-filter {
            border-left: 1px solid var(--color-line);
          }

          &[aria-pressed="true"] {
            background: color-mix(
              in srgb,
              var(--color-primary-soft),
              var(--color-primary) 14%
            );
            color: var(--color-primary);
          }

          &:focus-visible {
            outline-offset: -3px;
          }

          .restore-filter-count {
            margin-left: 3px;
            color: var(--color-text-muted);
            font-variant-numeric: tabular-nums;
          }
        }
      }

      .restore-search {
        display: flex;
        width: 23%;
        min-width: 155px;
        min-height: 38px;
        align-items: center;
        gap: 7px;
        padding: 0 13px;
        border: 1px solid var(--color-line);
        border-radius: 999px;
        color: var(--color-text-muted);

        &:focus-within {
          border-color: var(--color-primary);
        }

        input {
          width: 100%;
          min-width: 0;
          padding: 4px 0;
          border: 0;
          outline: 0;
          background: transparent;
          color: var(--color-text);
        }
      }
    }

    .restore-workspace {
      display: flex;
      min-height: 0;
      flex: 1;
      overflow: hidden;
      border-block: 1px solid var(--color-line);

      .restore-entries {
        display: flex;
        width: 28%;
        min-width: 0;
        flex: none;
        flex-direction: column;
        border-inline: 1px solid var(--color-line);
        border-radius: 10px 0 0 10px;
        background: var(--color-panel-soft);

        .restore-select-all {
          display: flex;
          min-height: 44px;
          flex: none;
          align-items: center;
          gap: 8px;
          padding: 0 13px;
          border-bottom: 1px solid var(--color-line);
          color: var(--color-text-muted);
          cursor: pointer;
          font-size: var(--font-size-sm);

          .restore-entry-count {
            white-space: nowrap;
          }
        }

        .restore-list {
          flex: 1;
          overflow: auto;
          padding: 4px 7px 8px 0;

          .restore-entry {
            display: flex;
            min-width: 0;
            align-items: center;
            gap: 10px;
            padding-left: 11px;
            border-left: 3px solid transparent;
            border-radius: 6px 9px 9px 6px;

            &:hover,
            &.restore-entry-active {
              background: var(--color-primary-soft);
            }

            &.restore-entry-active {
              border-left-color: var(--color-primary);
            }

            .restore-entry-button {
              display: flex;
              min-width: 0;
              flex: 1;
              flex-direction: column;
              gap: 3px;
              padding: 10px 7px 10px 0;
              border: 0;
              background: transparent;
              color: var(--color-text);
              cursor: pointer;
              text-align: left;

              .restore-entry-name {
                overflow: hidden;
                font-size: var(--font-size-base);
                text-overflow: ellipsis;
                white-space: nowrap;
              }

              .restore-entry-meta {
                display: flex;
                align-items: center;
                gap: 8px;
                color: var(--color-text-muted);
                font-size: var(--font-size-xs);

                .restore-entry-type {
                  min-width: 0;
                  overflow: hidden;
                  text-overflow: ellipsis;
                  white-space: nowrap;
                }

                .restore-entry-added {
                  flex: none;
                  color: var(--color-success);
                }
              }
            }
          }
        }
      }

      .restore-detail {
        display: flex;
        min-width: 0;
        min-height: 0;
        flex: 1;
        flex-direction: column;
        padding: 0 0 0 17px;

        .restore-detail-header {
          display: flex;
          flex: none;
          align-items: flex-start;
          justify-content: space-between;
          gap: 8px;
          padding: 8px 0 9px;

          .restore-detail-title {
            min-width: 0;

            .restore-name {
              margin: 0;
              font-size: var(--font-size-lg);
              overflow-wrap: anywhere;
            }

            .restore-path {
              overflow: hidden;
              margin: 4px 0 0;
              color: var(--color-text-muted);
              font-size: var(--font-size-sm);
              text-overflow: ellipsis;
              white-space: nowrap;
            }
          }

          .restore-show-same {
            display: flex;
            flex: none;
            align-items: center;
            gap: 6px;
            color: var(--color-text-muted);
            cursor: pointer;
            font-size: var(--font-size-sm);
          }
        }

        .restore-detail-content {
          display: flex;
          min-height: 0;
          flex: 1;
          flex-direction: column;
          gap: 8px;
          padding-bottom: 6px;

          .restore-comparison {
            display: grid;
            min-height: 0;
            grid-template-columns: repeat(2, minmax(0, 1fr));
            align-content: start;
            overflow: auto;
            border: 1px solid var(--color-line);
            border-radius: 11px;
            background: var(--color-panel-soft);

            .restore-column-head {
              display: flex;
              min-width: 0;
              min-height: 39px;
              align-items: center;
              gap: 8px;
              padding: 8px 14px;
              border-bottom: 1px solid var(--color-line);
              color: var(--color-text);

              &.restore-column-backup {
                border-left: 1px solid var(--color-line);
                background: var(--color-primary-soft);
                color: var(--color-primary);
              }

              .restore-column-label {
                min-width: 0;
                overflow-wrap: anywhere;
              }
            }

            .restore-cell {
              min-width: 0;
              padding: 7px 16px;
              border-top: 1px solid transparent;
              color: var(--color-text);
              font-size: var(--font-size-sm);
              line-height: 1.4;
              overflow-wrap: anywhere;
              white-space: pre-wrap;

              &:nth-child(n + 5) {
                border-top-color: var(--color-line);
              }

              &.restore-cell-backup {
                border-left: 1px solid var(--color-line);
                background: var(--color-primary-soft);
              }

              &.restore-cell-backup.restore-cell-different {
                background: color-mix(
                  in srgb,
                  var(--color-primary-soft),
                  var(--color-primary) 5%
                );
              }

              &.restore-cell-missing,
              .restore-cell-missing {
                color: var(--color-text-muted);
              }

              .restore-field {
                display: block;
                margin-bottom: 2px;
                color: var(--color-text-muted);
              }

              .restore-value {
                font-family: Consolas, monospace;
                font-size: var(--font-size-base);
              }
            }

            .restore-compare-empty {
              grid-column: 1 / -1;
              padding: 0 14px;
              color: var(--color-text-muted);
            }
          }

          .restore-difference-note {
            display: flex;
            min-height: 38px;
            flex: none;
            align-items: center;
            gap: 8px;
            padding: 6px 13px;
            border-radius: 8px;
            background: var(--color-primary-soft);
            color: var(--color-primary);
            font-size: var(--font-size-sm);

            .restore-difference-title {
              flex: none;
              color: var(--color-text);
            }

            .restore-difference-text {
              min-width: 0;
              color: var(--color-text);
              overflow-wrap: anywhere;
            }
          }
        }
      }
    }

    .restore-empty {
      display: flex;
      flex: 1;
      align-items: center;
      justify-content: center;
      padding: 12px;
      color: var(--color-text-muted);
    }

    .restore-empty-preview {
      border: 1px solid var(--color-line);
      border-radius: 9px;
      background: var(--color-panel-soft);
    }

    .restore-footer {
      display: flex;
      flex: none;
      align-items: center;
      justify-content: space-between;
      gap: 14px;
      padding-top: 2px;

      .restore-summary {
        display: flex;
        flex-direction: column;
        gap: 3px;
        color: var(--color-text);
        font-size: var(--font-size-sm);

        .restore-hint {
          color: var(--color-text-muted);
        }
      }

      .restore-actions {
        display: flex;
        flex: none;
        gap: 8px;
        margin-left: auto;

        .restore-action {
          min-height: 39px;
          padding: 0 19px;
          border: 1px solid var(--color-line);
          border-radius: 8px;
          background: var(--color-panel);
          color: var(--color-text);
          cursor: pointer;

          &.restore-action-primary {
            border-color: var(--color-primary-solid);
            background: var(--color-primary-solid);
            color: #fff;
          }

          &:disabled {
            cursor: not-allowed;
            opacity: 0.55;
          }
        }
      }
    }
  }
}
</style>
