<template>
  <BaseModal
    class="restore-dialog"
    title="选择要恢复的内容"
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
            placeholder="搜索模块或项目"
            aria-label="搜索恢复项目"
          />
        </label>
      </div>

      <div v-if="items.length" class="restore-workspace">
        <aside class="restore-entries" aria-label="恢复模块">
          <label class="restore-select-all">
            <input
              type="checkbox"
              :checked="allVisibleSelected"
              :indeterminate="visibleSelectedCount > 0 && !allVisibleSelected"
              :disabled="loading || !selectableItems.length"
              @change="selectItems(selectableItems, $event.target.checked)"
            />
            <span
              >全选当前结果
              <span class="restore-entry-count"
                >（{{ selectableItems.length }} 项）</span
              ></span
            >
          </label>
          <div class="restore-groups">
            <div
              v-for="group in visibleGroups"
              :key="group.key"
              class="restore-group"
              :class="{
                'restore-group-active': selectedGroup?.key === group.key
              }"
              :style="{ '--restore-depth': group.depth }"
            >
              <input
                type="checkbox"
                :checked="group.checked"
                :indeterminate="group.indeterminate"
                :aria-label="`恢复 ${group.trail.join(' / ')}`"
                :disabled="loading || !group.selectable.length"
                @change="selectItems(group.selectable, $event.target.checked)"
              />
              <button
                class="restore-group-button"
                type="button"
                :aria-current="
                  selectedGroup?.key === group.key ? 'true' : undefined
                "
                :aria-expanded="
                  group.children.size ? group.expanded : undefined
                "
                :title="group.trail.join(' / ')"
                @click="openGroup(group)"
              >
                <component
                  :is="
                    group.children.size
                      ? group.expanded
                        ? ChevronDown
                        : ChevronRight
                      : Folder
                  "
                  :size="15"
                  aria-hidden="true"
                />
                <span class="restore-group-name">{{ group.label }}</span>
                <span class="restore-group-count">{{ group.count }}</span>
              </button>
            </div>
          </div>
        </aside>

        <section v-if="activeItem" class="restore-detail" aria-label="项目差异">
          <header class="restore-detail-header">
            <div class="restore-detail-title">
              <h3 data-emphasis class="restore-name">{{ activeItem.name }}</h3>
              <button
                type="button"
                class="restore-path"
                @click="activeKey = ''"
              >
                <ArrowLeft :size="14" aria-hidden="true" />
                {{ selectedGroup.trail.join(" / ") }}
              </button>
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
        <section
          v-else-if="selectedGroup"
          class="restore-detail restore-overview"
          aria-label="分组概览"
        >
          <header class="restore-detail-header">
            <div class="restore-detail-title">
              <h3 data-emphasis class="restore-name">
                {{ selectedGroup.label }}
              </h3>
              <p v-if="selectedGroup.trail.length > 1" class="restore-path">
                {{ selectedGroup.trail.slice(0, -1).join(" / ") }}
              </p>
            </div>
          </header>
          <div class="restore-group-summary" aria-label="分组差异统计">
            <div
              v-for="filter in filters.slice(1)"
              :key="filter.id"
              class="restore-group-stat"
            >
              <span class="restore-stat-label">{{ filter.label }}</span>
              <span class="restore-stat-value" data-emphasis>{{
                selectedGroup.counts[filter.id]
              }}</span>
            </div>
          </div>
          <div v-if="selectedGroup.direct.length" class="restore-group-detail">
            <button
              class="restore-items-toggle"
              type="button"
              :aria-expanded="showGroupItems"
              aria-controls="restore-group-items"
              @click="showGroupItems = !showGroupItems"
            >
              <component
                :is="showGroupItems ? ChevronDown : ChevronRight"
                :size="15"
                aria-hidden="true"
              />
              {{ showGroupItems ? "收起本级条目" : "查看本级条目" }}
              <span>{{ selectedGroup.direct.length }} 项</span>
            </button>
            <div
              v-if="showGroupItems"
              id="restore-group-items"
              class="restore-group-items"
            >
              <div
                v-for="item in selectedGroup.direct"
                :key="item.key"
                class="restore-item"
              >
                <input
                  v-model="selectedKeys"
                  type="checkbox"
                  :value="item.key"
                  :aria-label="`恢复 ${item.name}`"
                  :disabled="loading || item.status === 'local-only' || item.restoreDisabled"
                />
                <button
                  class="restore-item-button"
                  type="button"
                  @click="activeKey = item.key"
                >
                  <span class="restore-item-name" :title="item.name">{{
                    item.name
                  }}</span>
                  <span class="restore-item-status">{{
                    item.restoreDisabled ? "无法恢复" : statusLabels[item.status]
                  }}</span>
                  <ChevronRight :size="14" aria-hidden="true" />
                </button>
              </div>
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
import {
  Archive,
  ArrowLeft,
  ChevronDown,
  ChevronRight,
  Cloud,
  Folder,
  Info,
  Laptop,
  Search
} from "lucide-vue-next"
import BaseModal from "@/components/BaseModal.vue"
import { formatDateTime } from "@/utils/formatters.js"

const props = defineProps({
  preview: { type: Object, required: true },
  backupLabel: { type: String, default: "本地备份" },
  cloud: { type: Boolean, default: false },
  loading: { type: Boolean, default: false }
})
const emit = defineEmits(["close", "submit"])

const activeFilter = ref("all")
const searchText = ref("")
const activeGroupKey = ref("")
const expandedGroups = ref(new Map())
const showGroupItems = ref(false)
const activeKey = ref("")
const selectedKeys = ref(new Set())
const showSame = ref(false)

const conflicts = computed(() => props.preview.conflicts || [])
const additions = computed(() => props.preview.added || [])
const localOnly = computed(() => props.preview.localOnly || [])
const restorableItems = computed(() => [...conflicts.value, ...additions.value])
const items = computed(() => [...restorableItems.value, ...localOnly.value])
const backupSide = computed(() => (props.cloud ? "云端" : "备份"))
const statusLabels = computed(() => ({
  conflict: "有差异",
  added: `仅${backupSide.value}`,
  "local-only": "仅本地"
}))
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
const databaseGroups = {
  providers: ["服务商", "服务商配置"],
  service_provider_configs: ["服务商", "服务商配置"],
  service_provider_models: ["服务商", "模型"],
  service_provider_agent_bindings: ["服务商", "Agent 授权"],
  service_agent_model_routes: ["服务商", "模型别名"],
  skills: ["技能", "技能索引"],
  skill_groups: ["技能", "分组"],
  skill_repositories: ["技能", "仓库"],
  rules: ["提示词与规则", "规则"],
  app_metadata: ["应用设置", "应用配置"],
  usage_pricing_items: ["用量与计费", "模型费用"],
  usage_requests: ["用量与计费", "使用记录"],
  quick_notes: ["速记便签", "便签"],
  quick_note_folders: ["速记便签", "分组"],
  quick_note_revisions: ["速记便签", "修订记录"],
  quick_note_captures: ["速记便签", "采集记录"],
  quick_note_reminders: ["速记便签", "提醒"],
  quick_note_calendar_rules: ["日历", "日历规则"],
  quick_note_calendar_rule_revisions: ["日历", "修订记录"]
}
const storageGroups = {
  "providers.json": databaseGroups.providers,
  "runtime-models.json": databaseGroups.service_provider_models,
  "runtime-profiles.json": ["服务商", "运行配置"],
  "runtime-provider-state.json": ["服务商", "运行配置"],
  "runtime-provider-keys.json": ["服务商", "凭据"],
  "codex-accounts.json": ["服务商", "Codex 官方账号"],
  "codex-active-account-id.json": ["服务商", "Codex 官方账号"],
  "skills.json": databaseGroups.skills,
  "skill-groups.json": databaseGroups.skill_groups,
  "skill-repositories.json": databaseGroups.skill_repositories,
  "installs.json": ["技能", "安装记录"],
  "rules.json": databaseGroups.rules,
  "prompt-runtime-state.json": ["提示词与规则", "运行配置"]
}
const folderGroups = {
  skills: "技能",
  prompts: "提示词与规则",
  profiles: "提示词与规则",
  "pets-disabled": "Codex 宠物",
  "codex-pets": "Codex 宠物",
  plugins: "插件数据"
}
const groupedItems = computed(() =>
  items.value.map((item) => ({ item, trail: restoreGroupTrail(item) }))
)
const query = computed(() => searchText.value.trim().toLowerCase())
const matchingItems = computed(() =>
  groupedItems.value.filter(
    ({ item, trail }) =>
      (activeFilter.value === "all" || activeFilter.value === item.status) &&
      (!query.value ||
        `${trail.join(" ")} ${item.name} ${item.path}`
          .toLowerCase()
          .includes(query.value))
  )
)
const groupTree = computed(() => {
  const roots = new Map()
  // 聚合同一路径前缀的记录，勾选仍使用各条记录原有的恢复键。
  for (const { item, trail } of matchingItems.value) {
    let siblings = roots
    trail.forEach((label, depth) => {
      let group = siblings.get(label)
      if (!group) {
        const path = trail.slice(0, depth + 1)
        group = {
          key: JSON.stringify(path),
          label,
          trail: path,
          depth,
          children: new Map(),
          selectable: [],
          direct: [],
          counts: { conflict: 0, added: 0, "local-only": 0 },
          count: 0
        }
        siblings.set(label, group)
      }
      group.count++
      group.counts[item.status]++
      if (item.status !== "local-only" && !item.restoreDisabled) group.selectable.push(item)
      if (depth === trail.length - 1) group.direct.push(item)
      siblings = group.children
    })
  }
  return roots
})
const visibleGroups = computed(() => {
  const rows = []
  function append(siblings) {
    for (const group of siblings.values()) {
      const selected = group.selectable.filter((item) =>
        selectedKeys.value.has(item.key)
      ).length
      const expanded =
        expandedGroups.value.get(group.key) ?? Boolean(query.value)
      const checked = selected > 0 && selected === group.selectable.length
      rows.push({
        ...group,
        expanded,
        checked,
        indeterminate: selected > 0 && !checked
      })
      if (expanded) append(group.children)
    }
  }
  append(groupTree.value)
  return rows
})
const selectedGroup = computed(
  () =>
    visibleGroups.value.find((group) => group.key === activeGroupKey.value) ||
    visibleGroups.value[0]
)
const activeItem = computed(() =>
  selectedGroup.value?.direct.find((item) => item.key === activeKey.value)
)
const selectableItems = computed(() =>
  matchingItems.value
    .map(({ item }) => item)
    .filter((item) => item.status !== "local-only" && !item.restoreDisabled)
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
  if (activeItem.value?.restoreDisabled) {
    return {
      title: "无法恢复",
      text: activeItem.value.backupContent || "当前插件无法识别此备份数据。"
    }
  }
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
    expandedGroups.value.clear()
    activeGroupKey.value = ""
    showGroupItems.value = false
    activeKey.value = ""
    selectedKeys.value = new Set()
    showSame.value = false
  }
)

watch([activeFilter, searchText], () => {
  activeKey.value = ""
  showGroupItems.value = false
  expandedGroups.value.clear()
})

function restoreGroupTrail(item) {
  const path = item.path.replaceAll("\\", "/")
  const parts = path.split("/").filter(Boolean)
  const [root, entry, table] = parts
  // 数据库路径是存储结构。使用业务模块和类型名称展示分组。
  if (root === "storage") {
    if (entry === "ai-manager.db" && Object.hasOwn(databaseGroups, table)) {
      return databaseGroups[table]
    }
    if (Object.hasOwn(storageGroups, entry)) return storageGroups[entry]
    return ["应用数据", item.type || "其他"]
  }
  if (Object.hasOwn(folderGroups, root)) {
    return [folderGroups[root], ...parts.slice(1, -1)]
  }
  if (root === "app-settings.json") return ["应用设置", "云同步"]
  if (root === "web-mcp") return ["网页端 MCP"]
  if (root === "providers" || root === "service-providers") {
    return ["服务商", "凭据", item.type]
  }
  const parents = (item.groupPath || "").split("/").filter(Boolean)
  return parents.length && parents[0] !== "根目录"
    ? ["其他文件", ...parents]
    : ["其他文件"]
}

function openGroup(group) {
  activeGroupKey.value = group.key
  activeKey.value = ""
  showGroupItems.value = false
  showSame.value = false
  if (group.children.size) {
    expandedGroups.value.set(group.key, !group.expanded)
  }
}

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

function selectItems(entries, checked) {
  for (const item of entries) {
    if (item.restoreDisabled) continue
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
      align-items: center;
      padding: 10px var(--restore-gutter) 8px;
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
        width: 30%;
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

        .restore-groups {
          flex: 1;
          overflow: auto;
          padding: 6px 7px 8px;

          .restore-group {
            display: flex;
            min-width: 0;
            min-height: 39px;
            align-items: center;
            gap: 7px;
            padding-left: calc(4px + min(var(--restore-depth), 5) * 12px);
            border-left: 3px solid transparent;
            border-radius: 6px 9px 9px 6px;

            &:hover,
            &.restore-group-active {
              background: var(--color-primary-soft);
            }

            &.restore-group-active {
              border-left-color: var(--color-primary);
            }

            .restore-group-button {
              display: flex;
              min-width: 0;
              flex: 1;
              align-items: center;
              gap: 7px;
              padding: 8px 6px 8px 0;
              border: 0;
              background: transparent;
              color: var(--color-text);
              cursor: pointer;
              text-align: left;

              > :deep(svg) {
                flex: none;
                color: var(--color-primary);
              }

              .restore-group-name {
                flex: 1;
                min-width: 0;
                overflow: hidden;
                font-size: var(--font-size-sm);
                text-overflow: ellipsis;
                white-space: nowrap;
              }

              .restore-group-count {
                flex: none;
                color: var(--color-text-muted);
                font-size: var(--font-size-xs);
                font-variant-numeric: tabular-nums;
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

            button.restore-path {
              display: inline-flex;
              max-width: 100%;
              align-items: center;
              gap: 5px;
              padding: 0;
              border: 0;
              background: transparent;
              color: var(--color-primary);
              cursor: pointer;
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

      .restore-overview {
        gap: 10px;

        .restore-group-summary {
          display: flex;
          flex: none;
          gap: 8px;

          .restore-group-stat {
            display: flex;
            min-width: 0;
            flex: 1;
            flex-direction: column;
            gap: 4px;
            padding: 11px 12px;
            border: 1px solid var(--color-line);
            border-radius: 8px;
            background: var(--color-panel-soft);

            .restore-stat-label {
              color: var(--color-text-muted);
              font-size: var(--font-size-xs);
            }

            .restore-stat-value {
              color: var(--color-text);
              font-size: var(--font-size-lg);
              font-variant-numeric: tabular-nums;
            }
          }
        }

        .restore-group-detail {
          display: flex;
          min-height: 0;
          flex-direction: column;
          gap: 6px;
          padding-bottom: 8px;

          .restore-items-toggle {
            display: flex;
            min-height: 36px;
            flex: none;
            align-items: center;
            gap: 6px;
            padding: 0 10px;
            border: 1px solid var(--color-line);
            border-radius: 7px;
            background: var(--color-panel);
            color: var(--color-text);
            cursor: pointer;
            text-align: left;

            :deep(svg) {
              color: var(--color-primary);
            }

            span {
              margin-left: auto;
              color: var(--color-text-muted);
              font-size: var(--font-size-xs);
            }
          }

          .restore-group-items {
            overflow: auto;
            padding-inline: 4px;

            .restore-item {
              display: flex;
              min-width: 0;
              align-items: center;
              gap: 8px;
              padding-inline: 6px;
              border-bottom: 1px solid var(--color-line);

              &:hover {
                background: var(--color-primary-soft);
              }

              .restore-item-button {
                display: flex;
                min-width: 0;
                flex: 1;
                align-items: center;
                gap: 8px;
                padding: 8px 0;
                border: 0;
                background: transparent;
                color: var(--color-text);
                cursor: pointer;
                text-align: left;

                .restore-item-name {
                  min-width: 0;
                  flex: 1;
                  overflow: hidden;
                  text-overflow: ellipsis;
                  white-space: nowrap;
                }

                .restore-item-status {
                  flex: none;
                  color: var(--color-text-muted);
                  font-size: var(--font-size-xs);
                }
              }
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
