<template>
  <BaseModal
    class="restore-dialog"
    :class="{ 'restore-dialog-quick': isCompactView }"
    title="数据恢复"
    role="dialog"
    aria-modal="true"
    aria-label="选择要恢复的内容"
    @close="handleClose"
  >
    <form class="restore-form" @submit.prevent="submit">
      <template v-if="restorableItems.length || localOnly.length">
        <div v-if="viewMode === 'quick'" class="restore-quick-shell">
          <template v-if="selectableAll.length">
            <section class="restore-quick-hero" aria-label="恢复概览">
              <span class="restore-quick-icon" aria-hidden="true">
                <component :is="cloud ? Cloud : Archive" :size="22" />
              </span>
              <div class="restore-quick-copy">
                <h3 data-emphasis class="restore-quick-title">
                  发现 {{ selectableAll.length }} 项可恢复内容
                </h3>
                <p class="restore-quick-desc">
                  来源：{{ backupLabel
                  }}{{
                    quickModuleSummary ? ` · 包含 ${quickModuleSummary}` : ""
                  }}
                </p>
                <p v-if="disabledItemCount" class="restore-quick-note">
                  另有 {{ disabledItemCount }} 项不兼容将跳过
                </p>
              </div>
            </section>

            <section
              class="restore-quick-options"
              role="radiogroup"
              aria-label="恢复方式"
            >
              <button
                v-if="selectableAdded.length"
                class="restore-quick-option"
                :class="{
                  'restore-quick-option-active': activeStrategy === 'add-only'
                }"
                type="button"
                role="radio"
                :aria-checked="activeStrategy === 'add-only'"
                :disabled="loading"
                @click="applyStrategy('add-only')"
              >
                <span class="restore-quick-radio" aria-hidden="true"></span>
                <span class="restore-quick-option-body">
                  <span class="restore-quick-option-head">
                    <span data-emphasis>安全补全</span>
                    <span class="restore-quick-badge">推荐</span>
                  </span>
                  <span class="restore-quick-option-desc">
                    补回缺失的 {{ selectableAdded.length }} 项，不覆盖现有数据
                  </span>
                </span>
              </button>

              <button
                v-if="selectableConflicts.length"
                class="restore-quick-option"
                :class="{
                  'restore-quick-option-active':
                    activeStrategy === 'overwrite-all'
                }"
                type="button"
                role="radio"
                :aria-checked="activeStrategy === 'overwrite-all'"
                :disabled="loading"
                @click="applyStrategy('overwrite-all')"
              >
                <span class="restore-quick-radio" aria-hidden="true"></span>
                <span class="restore-quick-option-body">
                  <span class="restore-quick-option-head">
                    <span data-emphasis>全部还原为这份备份</span>
                  </span>
                  <span class="restore-quick-option-desc">
                    恢复全部 {{ selectableAll.length }} 项，覆盖
                    {{ selectableConflicts.length }} 项
                  </span>
                </span>
              </button>
            </section>

            <div
              v-if="activeStrategy === 'custom' && selectedKeys.size"
              class="restore-quick-custom"
              role="status"
            >
              <span class="restore-quick-custom-text">
                当前已自选：新增 {{ selectedAddedCount }} 项 · 覆盖
                {{ selectedConflictCount }} 项
              </span>
              <button
                class="restore-link-button"
                type="button"
                :disabled="loading"
                @click="openModulesView"
              >
                修改自选
              </button>
            </div>

            <div v-if="localOnly.length" class="restore-quick-safe">
              <ShieldCheck :size="16" aria-hidden="true" />
              <span class="restore-quick-safe-text">
                本机独有 {{ localOnly.length }} 项将自动保留
              </span>
              <button
                class="restore-link-button"
                type="button"
                @click="openLocalOnlyView"
              >
                查看保留项
              </button>
            </div>
          </template>

          <section
            v-else-if="restorableItems.length"
            class="restore-quick-hero"
            aria-label="无法恢复提示"
          >
            <span class="restore-quick-icon" aria-hidden="true">
              <Info :size="22" />
            </span>
            <div class="restore-quick-copy">
              <h3 data-emphasis class="restore-quick-title">
                这份备份中的内容暂时无法恢复
              </h3>
              <p class="restore-quick-desc">
                共
                {{ disabledItemCount }}
                项因插件未安装或版本不兼容被跳过，可点左下角查看具体原因。
              </p>
            </div>
          </section>

          <section v-else class="restore-quick-hero" aria-label="无需恢复提示">
            <span class="restore-quick-icon" aria-hidden="true">
              <ShieldCheck :size="22" />
            </span>
            <div class="restore-quick-copy">
              <h3 data-emphasis class="restore-quick-title">
                本机数据已是最新，无需恢复
              </h3>
              <p class="restore-quick-desc">
                备份中没有需要新增或覆盖的内容，本机独有的
                {{ localOnly.length }} 项数据会保持不变。
              </p>
              <button
                class="restore-link-button restore-quick-inline-link"
                type="button"
                @click="openLocalOnlyView"
              >
                查看本机独有项
              </button>
            </div>
          </section>
        </div>

        <div v-else-if="viewMode === 'modules'" class="restore-overview-shell">
          <header class="restore-modules-header">
            <button
              class="restore-back-button"
              type="button"
              @click="backToQuick"
            >
              <ArrowLeft :size="15" aria-hidden="true" />
              返回快速恢复
            </button>
            <h3 data-emphasis class="restore-modules-title">
              自选要恢复的内容
            </h3>
          </header>
          <section
            v-if="restorableItems.length"
            class="restore-strategy-bar"
            aria-label="恢复方式"
          >
            <button
              class="restore-strategy-card"
              :class="{
                'restore-strategy-active': activeStrategy === 'add-only'
              }"
              type="button"
              :aria-pressed="activeStrategy === 'add-only'"
              :disabled="loading || !selectableAdded.length"
              @click="applyStrategy('add-only')"
            >
              <span class="restore-strategy-head">
                <Sparkles :size="16" aria-hidden="true" />
                <span data-emphasis>仅补全缺失</span>
                <span class="restore-strategy-badge">推荐</span>
              </span>
              <span class="restore-strategy-desc">
                {{
                  selectableAdded.length
                    ? `新增本机没有的 ${selectableAdded.length} 项，不覆盖现有数据`
                    : "当前备份没有可新增的缺失项"
                }}
              </span>
            </button>
            <button
              class="restore-strategy-card"
              :class="{
                'restore-strategy-active': activeStrategy === 'overwrite-all'
              }"
              type="button"
              :aria-pressed="activeStrategy === 'overwrite-all'"
              :disabled="loading || !selectableAll.length"
              @click="applyStrategy('overwrite-all')"
            >
              <span class="restore-strategy-head">
                <RefreshCw :size="16" aria-hidden="true" />
                <span data-emphasis>完整覆盖</span>
              </span>
              <span class="restore-strategy-desc">
                恢复全部 {{ selectableAll.length }} 项{{
                  selectableConflicts.length
                    ? `（含覆盖 ${selectableConflicts.length} 项）`
                    : ""
                }}
              </span>
            </button>
            <button
              class="restore-strategy-clear"
              type="button"
              :disabled="loading || !selectedKeys.size"
              @click="clearSelection"
            >
              清空选择
            </button>
          </section>

          <div v-if="localOnly.length" class="restore-local-banner">
            <Info :size="15" aria-hidden="true" />
            <span class="restore-local-text">
              本机独有的 {{ localOnly.length }} 项数据将自动保留，不会被删除。
            </span>
            <button
              class="restore-link-button"
              type="button"
              @click="openLocalOnlyView"
            >
              查看清单
            </button>
          </div>

          <section
            v-if="moduleCards.length"
            class="restore-module-list"
            aria-label="可恢复的功能模块"
          >
            <div
              v-for="mod in moduleCards"
              :key="mod.id"
              class="restore-module-row"
              :class="{ 'restore-module-selected': mod.selectedCount > 0 }"
            >
              <label class="restore-module-check">
                <input
                  type="checkbox"
                  :checked="mod.checked"
                  :indeterminate="mod.indeterminate"
                  :aria-label="`恢复 ${mod.label}`"
                  :disabled="loading || !mod.selectable.length"
                  @change="selectItems(mod.selectable, $event.target.checked)"
                />
              </label>
              <button
                class="restore-module-main"
                type="button"
                @click="openModule(mod.id)"
              >
                <span class="restore-module-icon">
                  <component :is="mod.icon" :size="18" aria-hidden="true" />
                </span>
                <span class="restore-module-info">
                  <span data-emphasis class="restore-module-title">
                    {{ mod.label }}
                  </span>
                  <span class="restore-module-desc">{{ mod.description }}</span>
                </span>
                <span class="restore-module-tags">
                  <span
                    v-if="mod.addedCount"
                    class="restore-tag restore-tag-added"
                  >
                    新增 {{ mod.addedCount }} 项
                  </span>
                  <span
                    v-if="mod.conflictCount"
                    class="restore-tag restore-tag-conflict"
                  >
                    覆盖 {{ mod.conflictCount }} 项
                  </span>
                  <span
                    v-if="mod.disabledCount"
                    class="restore-tag restore-tag-muted"
                  >
                    无法恢复 {{ mod.disabledCount }} 项
                  </span>
                </span>
                <span class="restore-module-action">
                  查看明细
                  <ChevronRight :size="15" aria-hidden="true" />
                </span>
              </button>
            </div>
          </section>

          <div v-else class="restore-empty restore-empty-preview">
            备份中没有需要新增或覆盖的数据，本机独有数据会自动保留。
          </div>
        </div>

        <section
          v-else-if="viewMode === 'module-detail' && activeModule"
          class="restore-subview"
          aria-label="模块恢复明细"
        >
          <header class="restore-subview-header">
            <div class="restore-subview-left">
              <button
                class="restore-back-button"
                type="button"
                @click="backToModules"
              >
                <ArrowLeft :size="15" aria-hidden="true" />
                返回模块列表
              </button>
              <h3 data-emphasis class="restore-subview-title">
                {{ activeModule.label }}
              </h3>
              <span class="restore-subview-meta">
                已选 {{ activeModule.selectedCount }} /
                {{ activeModule.selectable.length }} 项
              </span>
            </div>
            <div class="restore-subview-controls">
              <div class="restore-filters" role="group" aria-label="状态筛选">
                <button
                  v-for="filter in moduleFilters"
                  :key="filter.id"
                  class="restore-filter"
                  type="button"
                  :aria-pressed="detailFilter === filter.id"
                  @click="detailFilter = filter.id"
                >
                  {{ filter.label }}
                  <span class="restore-filter-count">{{ filter.count }}</span>
                </button>
              </div>
              <label class="restore-search">
                <Search :size="14" aria-hidden="true" />
                <input
                  v-model="searchText"
                  type="search"
                  placeholder="搜索名称或分类"
                  aria-label="搜索明细条目"
                />
              </label>
            </div>
          </header>

          <div class="restore-list-toolbar">
            <label class="restore-select-all">
              <input
                type="checkbox"
                :checked="allModuleFilteredSelected"
                :indeterminate="
                  moduleFilteredSelectedCount > 0 && !allModuleFilteredSelected
                "
                :disabled="loading || !moduleFilteredSelectable.length"
                @change="
                  selectItems(moduleFilteredSelectable, $event.target.checked)
                "
              />
              <span>
                全选当前列表（{{ moduleFilteredSelectable.length }} 项）
              </span>
            </label>
          </div>

          <div
            v-if="filteredModuleItems.length"
            class="restore-item-list"
            role="list"
          >
            <div
              v-for="entry in filteredModuleItems"
              :key="entry.item.key"
              class="restore-item-row"
              role="listitem"
            >
              <input
                type="checkbox"
                :checked="selectedKeys.has(entry.item.key)"
                :aria-label="`恢复 ${entry.item.name}`"
                :disabled="loading || entry.item.restoreDisabled"
                @change="toggleSingleItem(entry.item, $event.target.checked)"
              />
              <button
                class="restore-item-button"
                type="button"
                @click="openItemCompare(entry.item.key)"
              >
                <span class="restore-item-name" :title="entry.item.name">
                  {{ entry.item.name }}
                </span>
                <span v-if="entry.subLabel" class="restore-item-sublabel">
                  {{ entry.subLabel }}
                </span>
                <span
                  class="restore-tag"
                  :class="
                    entry.item.restoreDisabled
                      ? 'restore-tag-muted'
                      : entry.item.status === 'conflict'
                        ? 'restore-tag-conflict'
                        : 'restore-tag-added'
                  "
                >
                  {{
                    entry.item.restoreDisabled
                      ? "无法恢复"
                      : entry.item.status === "conflict"
                        ? "将覆盖"
                        : "新增"
                  }}
                </span>
                <span class="restore-item-inspect">
                  对比
                  <ChevronRight :size="14" aria-hidden="true" />
                </span>
              </button>
            </div>
          </div>
          <div v-else class="restore-empty">没有匹配的条目</div>
        </section>

        <section
          v-else-if="viewMode === 'local-only'"
          class="restore-subview"
          aria-label="本机独有记录"
        >
          <header class="restore-subview-header">
            <div class="restore-subview-left">
              <button
                class="restore-back-button"
                type="button"
                @click="backFromLocalOnly"
              >
                <ArrowLeft :size="15" aria-hidden="true" />
                {{
                  localOnlyReturnMode === "quick"
                    ? "返回快速恢复"
                    : "返回模块列表"
                }}
              </button>
              <h3 data-emphasis class="restore-subview-title">
                本机独有内容（自动保留）
              </h3>
              <span class="restore-subview-meta">
                共 {{ localOnly.length }} 项
              </span>
            </div>
            <label class="restore-search">
              <Search :size="14" aria-hidden="true" />
              <input
                v-model="searchText"
                type="search"
                placeholder="搜索本机独有项"
                aria-label="搜索本机独有项"
              />
            </label>
          </header>

          <div
            v-if="filteredLocalOnlyItems.length"
            class="restore-item-list"
            role="list"
          >
            <div
              v-for="entry in filteredLocalOnlyItems"
              :key="entry.item.key"
              class="restore-item-row"
              role="listitem"
            >
              <button
                class="restore-item-button"
                type="button"
                @click="openItemCompare(entry.item.key)"
              >
                <span class="restore-item-name" :title="entry.item.name">
                  {{ entry.item.name }}
                </span>
                <span class="restore-item-sublabel">
                  {{ entry.moduleLabel
                  }}{{ entry.subLabel ? ` · ${entry.subLabel}` : "" }}
                </span>
                <span class="restore-tag restore-tag-muted">仅本机</span>
                <span class="restore-item-inspect">
                  查看
                  <ChevronRight :size="14" aria-hidden="true" />
                </span>
              </button>
            </div>
          </div>
          <div v-else class="restore-empty">没有匹配的本机独有记录</div>
        </section>

        <section
          v-else-if="viewMode === 'item-compare' && activeEntry"
          class="restore-subview"
          aria-label="单条内容对比"
        >
          <header class="restore-subview-header">
            <div class="restore-subview-left">
              <button
                class="restore-back-button"
                type="button"
                @click="backFromCompare"
              >
                <ArrowLeft :size="15" aria-hidden="true" />
                返回列表
              </button>
              <h3 data-emphasis class="restore-subview-title">
                {{ activeEntry.item.name }}
              </h3>
              <span v-if="activeEntry.subLabel" class="restore-item-sublabel">
                {{ activeEntry.moduleLabel }} · {{ activeEntry.subLabel }}
              </span>
            </div>
            <div class="restore-compare-actions">
              <label
                v-if="
                  activeEntry.item.status === 'conflict' &&
                  changedRows.length < compareRows.length
                "
                class="restore-toggle-check"
              >
                <input v-model="showSame" type="checkbox" />
                显示相同字段
              </label>
              <label
                v-if="
                  activeEntry.item.status !== 'local-only' &&
                  !activeEntry.item.restoreDisabled
                "
                class="restore-toggle-check restore-decision-check"
              >
                <input
                  type="checkbox"
                  :checked="selectedKeys.has(activeEntry.item.key)"
                  :disabled="loading"
                  @change="
                    toggleSingleItem(activeEntry.item, $event.target.checked)
                  "
                />
                <span data-emphasis>
                  {{
                    selectedKeys.has(activeEntry.item.key)
                      ? "已勾选恢复此项"
                      : "恢复此项"
                  }}
                </span>
              </label>
            </div>
          </header>

          <div class="restore-difference-note">
            <Info :size="16" aria-hidden="true" />
            <span data-emphasis class="restore-difference-title">
              {{ differenceNote.title }}
            </span>
            <span class="restore-difference-text">
              {{ differenceNote.text }}
            </span>
          </div>

          <div class="restore-compare-scroll">
            <div class="restore-comparison" tabindex="0" aria-label="内容对照">
              <div data-emphasis class="restore-column-head">
                <Laptop :size="16" aria-hidden="true" />
                <span>本机当前</span>
              </div>
              <div
                data-emphasis
                class="restore-column-head restore-column-backup"
              >
                <component
                  :is="cloud ? Cloud : Archive"
                  :size="16"
                  aria-hidden="true"
                />
                <span>{{
                  cloud ? `云端（${backupLabel}）` : backupLabel
                }}</span>
              </div>

              <template v-if="activeEntry.item.status !== 'conflict'">
                <div
                  class="restore-cell"
                  :class="{
                    'restore-cell-missing': activeEntry.item.status === 'added'
                  }"
                >
                  {{
                    activeEntry.item.status === "added"
                      ? "本机没有此项目"
                      : formatSingleContent(activeEntry.item.currentContent)
                  }}
                </div>
                <div
                  class="restore-cell restore-cell-backup"
                  :class="{
                    'restore-cell-missing':
                      activeEntry.item.status === 'local-only'
                  }"
                >
                  {{
                    activeEntry.item.status === "local-only"
                      ? `${backupSide}没有此项目`
                      : formatSingleContent(activeEntry.item.backupContent)
                  }}
                </div>
              </template>
              <template v-else>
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
                    <span v-if="row.label" class="restore-field">
                      {{ row.label }}
                    </span>
                    <span
                      class="restore-value"
                      :class="{
                        'restore-cell-missing': row[side] === undefined
                      }"
                    >
                      {{ formatCompareValue(row.field, row[side]) }}
                    </span>
                  </div>
                </template>
                <p
                  v-if="!visibleCompareRows.length"
                  class="restore-compare-empty"
                >
                  此项目可展示的内容一致。
                </p>
              </template>
            </div>

            <div
              v-if="
                activeEntry.item.currentContent ||
                activeEntry.item.backupContent
              "
              class="restore-raw-block"
            >
              <button
                class="restore-raw-toggle"
                type="button"
                :aria-expanded="showRawData"
                @click="showRawData = !showRawData"
              >
                <component
                  :is="showRawData ? ChevronDown : ChevronRight"
                  :size="15"
                  aria-hidden="true"
                />
                <span>{{ showRawData ? "收起原始数据" : "查看原始数据" }}</span>
              </button>
              <div v-if="showRawData" class="restore-raw-grid">
                <div class="restore-raw-pane">
                  <span class="restore-raw-label">本机原始数据</span>
                  <pre class="restore-raw-pre">{{
                    activeEntry.item.currentContent || "（空）"
                  }}</pre>
                </div>
                <div class="restore-raw-pane">
                  <span class="restore-raw-label"
                    >{{ backupSide }}原始数据</span
                  >
                  <pre class="restore-raw-pre">{{
                    activeEntry.item.backupContent || "（空）"
                  }}</pre>
                </div>
              </div>
            </div>
          </div>
        </section>
      </template>

      <div v-else class="restore-empty restore-empty-preview">
        本机与此备份没有可恢复的差异
      </div>

      <footer class="restore-footer">
        <template v-if="viewMode === 'quick'">
          <button
            v-if="restorableItems.length"
            class="restore-custom-entry"
            type="button"
            :disabled="loading"
            @click="openModulesView"
          >
            <SlidersHorizontal :size="14" aria-hidden="true" />
            <span>自选要恢复的内容</span>
            <ChevronRight :size="14" aria-hidden="true" />
          </button>
          <div class="restore-actions">
            <button
              class="restore-action"
              type="button"
              :disabled="loading"
              @click="handleClose"
            >
              {{ selectableAll.length ? "取消" : "关闭" }}
            </button>
            <button
              v-if="selectableAll.length"
              class="restore-action restore-action-primary"
              type="submit"
              :disabled="loading || !selectedKeys.size"
            >
              {{ quickSubmitLabel }}
            </button>
          </div>
        </template>
        <template v-else>
          <div class="restore-summary" aria-live="polite">
            <span v-if="selectedKeys.size" data-emphasis>
              将新增 {{ selectedAddedCount }} 项 · 覆盖
              {{ selectedConflictCount }} 项
            </span>
            <span v-else data-emphasis>尚未选择要恢复的内容</span>
            <span v-if="localOnly.length" class="restore-hint">
              本机独有 {{ localOnly.length }} 项将自动保留
            </span>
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
              {{ loading ? "恢复中…" : `开始恢复（${selectedKeys.size} 项）` }}
            </button>
          </div>
        </template>
      </footer>
    </form>
  </BaseModal>
</template>

<script setup>
import { computed, ref, watch } from "vue"
import {
  Archive,
  ArrowLeft,
  BarChart3,
  Calendar,
  ChevronDown,
  ChevronRight,
  Cloud,
  FileText,
  Folder,
  Info,
  Laptop,
  Puzzle,
  RefreshCw,
  Search,
  Server,
  Settings,
  ShieldCheck,
  SlidersHorizontal,
  Sparkles,
  StickyNote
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

const viewMode = ref("quick")
const activeModuleId = ref("")
const compareReturnMode = ref("module-detail")
const localOnlyReturnMode = ref("quick")
const activeItemKey = ref("")
const detailFilter = ref("all")
const searchText = ref("")
const selectedKeys = ref(new Set())
const showSame = ref(false)
const showRawData = ref(false)

const moduleMeta = [
  {
    id: "providers",
    label: "服务商与账号",
    description: "服务商配置、模型、Agent 授权与官方账号凭据",
    icon: Server
  },
  {
    id: "skills",
    label: "技能",
    description: "技能索引、分组、仓库与安装文件",
    icon: Sparkles
  },
  {
    id: "prompts",
    label: "提示词与规则",
    description: "自定义提示词、规则与运行配置",
    icon: FileText
  },
  {
    id: "quick-notes",
    label: "速记便签",
    description: "便签内容、分组、修订记录与提醒",
    icon: StickyNote
  },
  {
    id: "calendar",
    label: "日历",
    description: "日历规则与修订记录",
    icon: Calendar
  },
  {
    id: "usage",
    label: "用量与计费",
    description: "模型价格配置与使用统计记录",
    icon: BarChart3
  },
  {
    id: "settings",
    label: "应用设置",
    description: "应用配置、云同步与网页端 MCP 设置",
    icon: Settings
  },
  {
    id: "plugins",
    label: "插件数据",
    description: "已安装插件导出的业务数据",
    icon: Puzzle
  },
  {
    id: "other",
    label: "其他数据",
    description: "其余备份文件与杂项配置",
    icon: Folder
  }
]
const moduleMetaMap = Object.fromEntries(
  moduleMeta.map((item) => [item.id, item])
)
const databaseModuleMap = {
  providers: ["providers", "服务商配置"],
  service_provider_configs: ["providers", "服务商配置"],
  service_provider_models: ["providers", "模型"],
  service_provider_agent_bindings: ["providers", "Agent 授权"],
  service_agent_model_routes: ["providers", "模型别名"],
  skills: ["skills", "技能索引"],
  skill_groups: ["skills", "分组"],
  skill_repositories: ["skills", "仓库"],
  rules: ["prompts", "规则"],
  app_metadata: ["settings", "应用配置"],
  usage_pricing_items: ["usage", "模型费用"],
  usage_requests: ["usage", "使用记录"],
  quick_notes: ["quick-notes", "便签"],
  quick_note_folders: ["quick-notes", "分组"],
  quick_note_revisions: ["quick-notes", "修订记录"],
  quick_note_captures: ["quick-notes", "采集记录"],
  quick_note_reminders: ["quick-notes", "提醒"],
  quick_note_calendar_rules: ["calendar", "日历规则"],
  quick_note_calendar_rule_revisions: ["calendar", "修订记录"]
}
const storageModuleMap = {
  "providers.json": ["providers", "服务商配置"],
  "runtime-models.json": ["providers", "模型"],
  "runtime-profiles.json": ["providers", "运行配置"],
  "runtime-provider-state.json": ["providers", "运行配置"],
  "runtime-provider-keys.json": ["providers", "凭据"],
  "codex-accounts.json": ["providers", "Codex 官方账号"],
  "codex-active-account-id.json": ["providers", "Codex 官方账号"],
  "skills.json": ["skills", "技能索引"],
  "skill-groups.json": ["skills", "分组"],
  "skill-repositories.json": ["skills", "仓库"],
  "installs.json": ["skills", "安装记录"],
  "rules.json": ["prompts", "规则"],
  "prompt-runtime-state.json": ["prompts", "运行配置"]
}
const folderModuleMap = {
  skills: "skills",
  prompts: "prompts",
  profiles: "prompts",
  plugins: "plugins"
}
const fieldLabels = {
  name: "名称",
  title: "标题",
  email: "邮箱",
  accountId: "账号 ID",
  account_id: "账号 ID",
  baseUrl: "接口地址",
  base_url: "接口地址",
  proxy: "网络代理",
  enabled: "启用状态",
  disabled: "禁用状态",
  note: "备注",
  description: "说明",
  model: "模型",
  models: "模型列表",
  plan: "套餐",
  plan_type: "套餐类型",
  status: "状态",
  kind: "类型",
  type: "类型",
  content: "内容",
  updatedAt: "更新时间",
  updated_at: "更新时间",
  createdAt: "创建时间",
  created_at: "创建时间",
  expiresAt: "过期时间",
  expires_at: "过期时间",
  upstreamProtocol: "上游协议",
  upstream_protocol: "上游协议",
  authMode: "认证方式",
  auth_mode: "认证方式"
}

const conflicts = computed(() => props.preview.conflicts || [])
const additions = computed(() => props.preview.added || [])
const localOnly = computed(() => props.preview.localOnly || [])
const restorableItems = computed(() => [...conflicts.value, ...additions.value])
const backupSide = computed(() => (props.cloud ? "云端" : "备份"))
const selectableAdded = computed(() =>
  additions.value.filter((item) => !item.restoreDisabled)
)
const selectableConflicts = computed(() =>
  conflicts.value.filter((item) => !item.restoreDisabled)
)
const selectableAll = computed(() =>
  restorableItems.value.filter((item) => !item.restoreDisabled)
)
const annotatedRestorable = computed(() =>
  restorableItems.value.map((item) => classifyItem(item))
)
const annotatedLocalOnly = computed(() =>
  localOnly.value.map((item) => classifyItem(item))
)

const moduleCards = computed(() => {
  const buckets = new Map()
  for (const entry of annotatedRestorable.value) {
    let bucket = buckets.get(entry.moduleId)
    if (!bucket) {
      const meta = moduleMetaMap[entry.moduleId] || moduleMetaMap.other
      bucket = {
        ...meta,
        entries: [],
        selectable: [],
        addedCount: 0,
        conflictCount: 0,
        disabledCount: 0
      }
      buckets.set(entry.moduleId, bucket)
    }
    bucket.entries.push(entry)
    if (entry.item.restoreDisabled) {
      bucket.disabledCount += 1
    } else {
      bucket.selectable.push(entry.item)
      if (entry.item.status === "conflict") bucket.conflictCount += 1
      else bucket.addedCount += 1
    }
  }
  return moduleMeta
    .map((meta) => buckets.get(meta.id))
    .filter(Boolean)
    .map((bucket) => {
      const selectedCount = bucket.selectable.filter((item) =>
        selectedKeys.value.has(item.key)
      ).length
      const checked =
        bucket.selectable.length > 0 &&
        selectedCount === bucket.selectable.length
      return {
        ...bucket,
        selectedCount,
        checked,
        indeterminate: selectedCount > 0 && !checked
      }
    })
})

const activeModule = computed(() =>
  moduleCards.value.find((mod) => mod.id === activeModuleId.value)
)
const moduleFilters = computed(() => {
  const entries = activeModule.value?.entries || []
  return [
    { id: "all", label: "全部", count: entries.length },
    {
      id: "added",
      label: "新增",
      count: entries.filter((e) => e.item.status === "added").length
    },
    {
      id: "conflict",
      label: "有差异",
      count: entries.filter((e) => e.item.status === "conflict").length
    }
  ]
})
const query = computed(() => searchText.value.trim().toLowerCase())
const filteredModuleItems = computed(() => {
  const entries = activeModule.value?.entries || []
  return entries.filter(({ item, subLabel }) => {
    if (detailFilter.value !== "all" && item.status !== detailFilter.value) {
      return false
    }
    if (!query.value) return true
    return `${item.name} ${subLabel} ${item.path}`
      .toLowerCase()
      .includes(query.value)
  })
})
const moduleFilteredSelectable = computed(() =>
  filteredModuleItems.value
    .map((entry) => entry.item)
    .filter((item) => !item.restoreDisabled)
)
const moduleFilteredSelectedCount = computed(
  () =>
    moduleFilteredSelectable.value.filter((item) =>
      selectedKeys.value.has(item.key)
    ).length
)
const allModuleFilteredSelected = computed(
  () =>
    moduleFilteredSelectable.value.length > 0 &&
    moduleFilteredSelectedCount.value === moduleFilteredSelectable.value.length
)
const filteredLocalOnlyItems = computed(() => {
  if (!query.value) return annotatedLocalOnly.value
  return annotatedLocalOnly.value.filter(({ item, moduleLabel, subLabel }) =>
    `${moduleLabel} ${subLabel} ${item.name} ${item.path}`
      .toLowerCase()
      .includes(query.value)
  )
})
const activeEntry = computed(() => {
  if (!activeItemKey.value) return null
  return (
    annotatedRestorable.value.find((e) => e.item.key === activeItemKey.value) ||
    annotatedLocalOnly.value.find((e) => e.item.key === activeItemKey.value) ||
    null
  )
})
const selectedConflictCount = computed(
  () =>
    selectableConflicts.value.filter((item) => selectedKeys.value.has(item.key))
      .length
)
const selectedAddedCount = computed(
  () => selectedKeys.value.size - selectedConflictCount.value
)
const disabledItemCount = computed(
  () => restorableItems.value.filter((item) => item.restoreDisabled).length
)
const isCompactView = computed(
  () =>
    viewMode.value === "quick" ||
    (!restorableItems.value.length && !localOnly.value.length)
)
const quickModuleSummary = computed(() => {
  const names = moduleCards.value
    .filter((mod) => mod.selectable.length > 0)
    .map((mod) => mod.label)
  if (!names.length) return ""
  return names.length > 3
    ? `${names.slice(0, 3).join("、")} 等`
    : names.join("、")
})
const quickSubmitLabel = computed(() => {
  if (props.loading) return "恢复中…"
  if (!selectedKeys.value.size) return "请选择恢复方式"
  if (selectedConflictCount.value > 0) {
    return `覆盖并恢复（${selectedKeys.value.size} 项）`
  }
  return `一键恢复（${selectedKeys.value.size} 项）`
})

// 根据当前勾选集合反推命中的快捷策略，优先识别无覆盖的「安全补全」。
const activeStrategy = computed(() => {
  if (
    selectableAdded.value.length > 0 &&
    selectedKeys.value.size === selectableAdded.value.length &&
    selectableAdded.value.every((item) => selectedKeys.value.has(item.key))
  ) {
    return "add-only"
  }
  if (
    selectableAll.value.length > 0 &&
    selectedKeys.value.size === selectableAll.value.length &&
    selectableAll.value.every((item) => selectedKeys.value.has(item.key))
  ) {
    return "overwrite-all"
  }
  return "custom"
})

const compareRows = computed(() => {
  const item = activeEntry.value?.item
  if (item?.status !== "conflict") return []
  const currentObject = readCompareObject(item.currentContent)
  const backupObject = readCompareObject(item.backupContent)
  if (currentObject && backupObject) {
    const fields = new Set([
      ...Object.keys(currentObject),
      ...Object.keys(backupObject)
    ])
    return Array.from(fields, (field) => {
      const current = Object.hasOwn(currentObject, field)
        ? stringifyFieldValue(currentObject[field])
        : undefined
      const backup = Object.hasOwn(backupObject, field)
        ? stringifyFieldValue(backupObject[field])
        : undefined
      return {
        key: field,
        field,
        label: fieldLabels[field] || field,
        current,
        backup,
        changed: current !== backup
      }
    })
  }
  const currentLines = (item.currentContent || "").split(/\r?\n/)
  const backupLines = (item.backupContent || "").split(/\r?\n/)
  return Array.from(
    { length: Math.max(currentLines.length, backupLines.length) },
    (_, index) => ({
      key: index,
      field: "",
      label: "",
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
  const item = activeEntry.value?.item
  if (!item) return { title: "", text: "" }
  if (item.restoreDisabled) {
    return {
      title: "无法恢复",
      text: item.backupContent || "当前版本无法识别此备份数据。"
    }
  }
  if (item.status === "added") {
    return {
      title: `仅${backupSide.value}存在`,
      text: "勾选后将直接新增到本机，不影响现有数据。"
    }
  }
  if (item.status === "local-only") {
    return {
      title: "仅本机存在",
      text: "本次恢复会自动保留此项，不会被删除。"
    }
  }
  const labels = changedRows.value.map((row) => row.label).filter(Boolean)
  if (labels.length) {
    const summary = labels.slice(0, 3).join("、")
    return {
      title: "检测到差异",
      text:
        labels.length > 3
          ? `${summary}等 ${labels.length} 个字段不同，勾选后将使用${backupSide.value}内容覆盖。`
          : `${summary}不同，勾选后将使用${backupSide.value}内容覆盖。`
    }
  }
  return {
    title: "检测到差异",
    text: changedRows.value.length
      ? `共 ${changedRows.value.length} 行内容不同，勾选后将使用${backupSide.value}内容覆盖。`
      : `勾选后将使用${backupSide.value}内容覆盖。`
  }
})

// 每次打开新预览时默认进入极简一键确认卡：有缺失项时预选「安全补全」，否则预选「全部还原」。
watch(
  () => props.preview,
  () => {
    viewMode.value = "quick"
    activeModuleId.value = ""
    activeItemKey.value = ""
    detailFilter.value = "all"
    searchText.value = ""
    showSame.value = false
    showRawData.value = false
    const initialItems = selectableAdded.value.length
      ? selectableAdded.value
      : selectableAll.value
    selectedKeys.value = new Set(initialItems.map((item) => item.key))
  },
  { immediate: true }
)

function classifyItem(item) {
  const path = (item.path || "").replaceAll("\\", "/")
  const parts = path.split("/").filter(Boolean)
  const [root, entry, table] = parts
  let moduleId = "other"
  let subLabel = item.type || ""
  if (root === "storage") {
    if (entry === "ai-manager.db" && Object.hasOwn(databaseModuleMap, table)) {
      ;[moduleId, subLabel] = databaseModuleMap[table]
    } else if (Object.hasOwn(storageModuleMap, entry)) {
      ;[moduleId, subLabel] = storageModuleMap[entry]
    }
  } else if (Object.hasOwn(folderModuleMap, root)) {
    moduleId = folderModuleMap[root]
    subLabel = parts.slice(1, -1).join(" / ") || item.type || ""
  } else if (root === "app-settings.json") {
    moduleId = "settings"
    subLabel = "云同步设置"
  } else if (root === "web-mcp") {
    moduleId = "settings"
    subLabel = "网页端 MCP"
  } else if (root === "providers" || root === "service-providers") {
    moduleId = "providers"
    subLabel = item.type ? `凭据 · ${item.type}` : "凭据"
  }
  const meta = moduleMetaMap[moduleId] || moduleMetaMap.other
  return { item, moduleId: meta.id, moduleLabel: meta.label, subLabel }
}

function applyStrategy(mode) {
  if (props.loading) return
  if (mode === "add-only") {
    selectedKeys.value = new Set(selectableAdded.value.map((item) => item.key))
  } else if (mode === "overwrite-all") {
    selectedKeys.value = new Set(selectableAll.value.map((item) => item.key))
  }
}

function clearSelection() {
  if (props.loading) return
  selectedKeys.value = new Set()
}

function selectItems(entries, checked) {
  const next = new Set(selectedKeys.value)
  for (const item of entries) {
    if (item.restoreDisabled) continue
    if (checked) next.add(item.key)
    else next.delete(item.key)
  }
  selectedKeys.value = next
}

function toggleSingleItem(item, checked) {
  selectItems([item], checked)
}

function openModulesView() {
  activeItemKey.value = ""
  searchText.value = ""
  showSame.value = false
  showRawData.value = false
  viewMode.value = "modules"
}

function backToQuick() {
  activeItemKey.value = ""
  searchText.value = ""
  showSame.value = false
  showRawData.value = false
  viewMode.value = "quick"
}

function openModule(moduleId) {
  activeModuleId.value = moduleId
  detailFilter.value = "all"
  searchText.value = ""
  viewMode.value = "module-detail"
}

function openLocalOnlyView() {
  localOnlyReturnMode.value = viewMode.value === "quick" ? "quick" : "modules"
  searchText.value = ""
  viewMode.value = "local-only"
}

function backFromLocalOnly() {
  activeItemKey.value = ""
  searchText.value = ""
  showSame.value = false
  showRawData.value = false
  viewMode.value = localOnlyReturnMode.value
}

function backToModules() {
  activeItemKey.value = ""
  searchText.value = ""
  showSame.value = false
  showRawData.value = false
  viewMode.value = "modules"
}

function openItemCompare(key) {
  compareReturnMode.value = viewMode.value
  activeItemKey.value = key
  showSame.value = false
  showRawData.value = false
  viewMode.value = "item-compare"
}

function backFromCompare() {
  activeItemKey.value = ""
  showSame.value = false
  showRawData.value = false
  viewMode.value = compareReturnMode.value
}

function readCompareObject(content) {
  if (!content?.trimStart().startsWith("{")) return null
  try {
    const parsed = JSON.parse(content)
    return parsed && typeof parsed === "object" && !Array.isArray(parsed)
      ? parsed
      : null
  } catch {
    return null
  }
}

function stringifyFieldValue(value) {
  if (value === null || value === undefined) return "空"
  if (typeof value === "boolean") return value ? "是" : "否"
  if (typeof value === "string" || typeof value === "number")
    return String(value)
  return JSON.stringify(value, null, 2)
}

function formatCompareValue(field, value) {
  if (value === undefined) return "—"
  if (
    [
      "expiresAt",
      "expires_at",
      "updatedAt",
      "updated_at",
      "createdAt",
      "created_at",
      "过期时间"
    ].includes(field) &&
    /^\d{10}(\d{3})?$/.test(value)
  ) {
    return formatDateTime(Number(value) * (value.length === 10 ? 1000 : 1))
  }
  return value
}

function formatSingleContent(content) {
  if (!content) return "空内容"
  const obj = readCompareObject(content)
  if (!obj) return content
  const lines = Object.entries(obj)
    .slice(0, 8)
    .map(
      ([key, value]) =>
        `${fieldLabels[key] || key}：${formatCompareValue(key, stringifyFieldValue(value))}`
    )
  if (Object.keys(obj).length > 8) {
    lines.push("…（完整内容可展开下方原始数据查看）")
  }
  return lines.join("\n")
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
    --restore-gutter: 24px;
    width: min(980px, 100%);
    border-radius: 14px;
    .base-modal__header {
      align-items: center;
      padding: 12px var(--restore-gutter) 8px;
    }
    .base-modal__content {
      padding: 0 var(--restore-gutter) 20px;
    }
  }
  &.restore-dialog-quick {
    :deep(.base-modal__panel) {
      width: min(560px, 100%);
    }
    .restore-form {
      height: auto;
      max-height: calc(100vh - 150px);
    }
  }
  .restore-form {
    display: flex;
    height: min(680px, calc(100vh - 150px));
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
    .restore-quick-shell {
      display: flex;
      flex-direction: column;
      gap: 12px;
      .restore-quick-hero {
        display: flex;
        align-items: flex-start;
        gap: 12px;
        padding: 14px 16px;
        border: 1px solid var(--color-line);
        border-radius: 12px;
        background: var(--color-panel-soft);
        .restore-quick-icon {
          display: flex;
          width: 42px;
          height: 42px;
          flex: none;
          align-items: center;
          justify-content: center;
          border: 1px solid var(--color-line);
          border-radius: 10px;
          background: var(--color-panel);
          color: var(--color-primary);
        }
        .restore-quick-copy {
          display: flex;
          min-width: 0;
          flex: 1;
          flex-direction: column;
          gap: 4px;
          .restore-quick-title {
            margin: 0;
            color: var(--color-text);
            font-size: var(--font-size-lg);
          }
          .restore-quick-desc {
            margin: 0;
            color: var(--color-text-muted);
            font-size: var(--font-size-sm);
            line-height: 1.5;
          }
          .restore-quick-note {
            margin: 2px 0 0;
            color: var(--color-warning);
            font-size: var(--font-size-xs);
          }
          .restore-quick-inline-link {
            align-self: flex-start;
            margin-top: 4px;
          }
        }
      }
      .restore-quick-options {
        display: flex;
        flex-direction: column;
        gap: 8px;
        .restore-quick-option {
          display: flex;
          align-items: flex-start;
          gap: 12px;
          padding: 13px 14px;
          border: 1px solid var(--color-line);
          border-radius: 10px;
          background: var(--color-panel);
          color: var(--color-text);
          cursor: pointer;
          text-align: left;
          &:hover:not(:disabled) {
            border-color: var(--color-primary);
          }
          &:disabled {
            cursor: not-allowed;
            opacity: 0.55;
          }
          &.restore-quick-option-active {
            border-color: var(--color-primary);
            background: var(--color-primary-soft);
            .restore-quick-radio {
              border-color: var(--color-primary-solid);
              background: radial-gradient(
                circle,
                var(--color-primary-solid) 45%,
                transparent 50%
              );
            }
          }
          .restore-quick-radio {
            width: 16px;
            height: 16px;
            flex: none;
            margin-top: 2px;
            border: 2px solid var(--color-line-strong);
            border-radius: 50%;
            background: var(--color-panel);
          }
          .restore-quick-option-body {
            display: flex;
            min-width: 0;
            flex: 1;
            flex-direction: column;
            gap: 3px;
            .restore-quick-option-head {
              display: flex;
              align-items: center;
              gap: 6px;
              font-size: var(--font-size-base);
              color: var(--color-text);
              .restore-quick-badge {
                padding: 1px 7px;
                border-radius: 999px;
                background: var(--color-primary-solid);
                color: #fff;
                font-size: var(--font-size-xs);
              }
            }
            .restore-quick-option-desc {
              color: var(--color-text-muted);
              font-size: var(--font-size-xs);
              line-height: 1.45;
            }
          }
        }
      }
      .restore-quick-custom {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 10px;
        padding: 9px 12px;
        border: 1px solid var(--color-primary);
        border-radius: 9px;
        background: var(--color-primary-soft);
        color: var(--color-text);
        font-size: var(--font-size-xs);
        .restore-quick-custom-text {
          min-width: 0;
          flex: 1;
        }
      }
      .restore-quick-safe {
        display: flex;
        align-items: center;
        gap: 8px;
        padding: 9px 12px;
        border: 1px solid var(--color-line);
        border-radius: 9px;
        background: var(--color-panel-soft);
        color: var(--color-text-muted);
        font-size: var(--font-size-xs);
        :deep(svg) {
          flex: none;
          color: var(--color-success);
        }
        .restore-quick-safe-text {
          min-width: 0;
          flex: 1;
          line-height: 1.45;
        }
      }
    }
    .restore-link-button {
      flex: none;
      padding: 0;
      border: 0;
      background: transparent;
      color: var(--color-primary);
      cursor: pointer;
      font-size: var(--font-size-xs);
      white-space: nowrap;
    }
    .restore-back-button {
      display: inline-flex;
      flex: none;
      align-items: center;
      gap: 4px;
      padding: 6px 10px;
      border: 1px solid var(--color-line);
      border-radius: 8px;
      background: var(--color-panel-soft);
      color: var(--color-text);
      cursor: pointer;
      font-size: var(--font-size-xs);
      &:hover {
        border-color: var(--color-primary);
        color: var(--color-primary);
      }
    }
    .restore-overview-shell {
      display: flex;
      min-height: 0;
      flex: 1;
      flex-direction: column;
      gap: 12px;
      .restore-modules-header {
        display: flex;
        flex: none;
        align-items: center;
        gap: 10px;
        padding-bottom: 10px;
        border-bottom: 1px solid var(--color-line);
        .restore-modules-title {
          margin: 0;
          font-size: var(--font-size-base);
        }
      }
      .restore-strategy-bar {
        display: flex;
        flex: none;
        align-items: stretch;
        gap: 10px;
        .restore-strategy-card {
          display: flex;
          min-width: 0;
          flex: 1;
          flex-direction: column;
          gap: 4px;
          padding: 12px 14px;
          border: 1px solid var(--color-line);
          border-radius: 10px;
          background: var(--color-panel-soft);
          color: var(--color-text);
          cursor: pointer;
          text-align: left;
          &:hover:not(:disabled) {
            border-color: var(--color-primary);
          }
          &:disabled {
            cursor: not-allowed;
            opacity: 0.5;
          }
          &.restore-strategy-active {
            border-color: var(--color-primary);
            background: var(--color-primary-soft);
          }
          .restore-strategy-head {
            display: flex;
            align-items: center;
            gap: 6px;
            font-size: var(--font-size-base);
            color: var(--color-text);
            :deep(svg) {
              color: var(--color-primary);
            }
            .restore-strategy-badge {
              padding: 1px 6px;
              border-radius: 999px;
              background: var(--color-primary-solid);
              color: #fff;
              font-size: var(--font-size-xs);
            }
          }
          .restore-strategy-desc {
            color: var(--color-text-muted);
            font-size: var(--font-size-xs);
            line-height: 1.4;
          }
        }
        .restore-strategy-clear {
          flex: none;
          padding: 0 14px;
          border: 1px solid var(--color-line);
          border-radius: 10px;
          background: var(--color-panel);
          color: var(--color-text-muted);
          cursor: pointer;
          font-size: var(--font-size-sm);
          &:hover:not(:disabled) {
            color: var(--color-text);
            border-color: var(--color-line-strong);
          }
          &:disabled {
            cursor: not-allowed;
            opacity: 0.5;
          }
        }
      }
      .restore-local-banner {
        display: flex;
        flex: none;
        align-items: center;
        gap: 8px;
        padding: 9px 12px;
        border: 1px solid var(--color-line);
        border-radius: 9px;
        background: var(--color-panel-soft);
        color: var(--color-text-muted);
        font-size: var(--font-size-sm);
        :deep(svg) {
          flex: none;
          color: var(--color-primary);
        }
        .restore-local-text {
          min-width: 0;
          flex: 1;
        }
        .restore-link-button {
          flex: none;
          padding: 0;
          border: 0;
          background: transparent;
          color: var(--color-primary);
          cursor: pointer;
          font-size: var(--font-size-sm);
        }
      }
      .restore-module-list {
        display: flex;
        min-height: 0;
        flex: 1;
        flex-direction: column;
        gap: 8px;
        overflow: auto;
        padding-right: 2px;
        .restore-module-row {
          display: flex;
          flex: none;
          align-items: center;
          border: 1px solid var(--color-line);
          border-radius: 10px;
          background: var(--color-panel);
          &:hover {
            border-color: var(--color-primary);
          }
          &.restore-module-selected {
            background: color-mix(
              in srgb,
              var(--color-primary-soft),
              var(--color-panel) 55%
            );
          }
          .restore-module-check {
            display: flex;
            align-items: center;
            padding: 14px 4px 14px 14px;
            cursor: pointer;
          }
          .restore-module-main {
            display: flex;
            min-width: 0;
            flex: 1;
            align-items: center;
            gap: 12px;
            padding: 12px 14px 12px 10px;
            border: 0;
            background: transparent;
            color: var(--color-text);
            cursor: pointer;
            text-align: left;
            .restore-module-icon {
              display: flex;
              width: 36px;
              height: 36px;
              flex: none;
              align-items: center;
              justify-content: center;
              border: 1px solid var(--color-line);
              border-radius: 9px;
              background: var(--color-panel-soft);
              color: var(--color-primary);
            }
            .restore-module-info {
              display: flex;
              min-width: 0;
              flex: 1;
              flex-direction: column;
              gap: 3px;
              .restore-module-title {
                font-size: var(--font-size-base);
                color: var(--color-text);
              }
              .restore-module-desc {
                overflow: hidden;
                color: var(--color-text-muted);
                font-size: var(--font-size-xs);
                text-overflow: ellipsis;
                white-space: nowrap;
              }
            }
            .restore-module-tags {
              display: flex;
              flex: none;
              align-items: center;
              gap: 6px;
            }
            .restore-module-action {
              display: inline-flex;
              flex: none;
              align-items: center;
              gap: 2px;
              color: var(--color-primary);
              font-size: var(--font-size-xs);
              white-space: nowrap;
            }
          }
        }
      }
    }
    .restore-subview {
      display: flex;
      min-height: 0;
      flex: 1;
      flex-direction: column;
      gap: 10px;
      .restore-subview-header {
        display: flex;
        flex: none;
        align-items: center;
        justify-content: space-between;
        gap: 12px;
        flex-wrap: wrap;
        padding-bottom: 10px;
        border-bottom: 1px solid var(--color-line);
        .restore-subview-left {
          display: flex;
          min-width: 0;
          align-items: center;
          gap: 10px;
          .restore-back-button {
            display: inline-flex;
            flex: none;
            align-items: center;
            gap: 4px;
            padding: 6px 10px;
            border: 1px solid var(--color-line);
            border-radius: 8px;
            background: var(--color-panel-soft);
            color: var(--color-text);
            cursor: pointer;
            font-size: var(--font-size-xs);
            &:hover {
              border-color: var(--color-primary);
              color: var(--color-primary);
            }
          }
          .restore-subview-title {
            margin: 0;
            font-size: var(--font-size-base);
            overflow-wrap: anywhere;
          }
          .restore-subview-meta {
            color: var(--color-text-muted);
            font-size: var(--font-size-xs);
            white-space: nowrap;
          }
        }
        .restore-subview-controls {
          display: flex;
          align-items: center;
          gap: 10px;
          .restore-filters {
            display: flex;
            overflow: hidden;
            border: 1px solid var(--color-line);
            border-radius: 999px;
            .restore-filter {
              min-height: 32px;
              padding: 4px 11px;
              border: 0;
              background: transparent;
              color: var(--color-text);
              cursor: pointer;
              font-size: var(--font-size-xs);
              white-space: nowrap;
              & + .restore-filter {
                border-left: 1px solid var(--color-line);
              }
              &[aria-pressed="true"] {
                background: var(--color-primary-soft);
                color: var(--color-primary);
              }
              .restore-filter-count {
                margin-left: 3px;
                color: var(--color-text-muted);
              }
            }
          }
        }
        .restore-compare-actions {
          display: flex;
          align-items: center;
          gap: 12px;
          .restore-toggle-check {
            display: inline-flex;
            align-items: center;
            gap: 6px;
            color: var(--color-text-muted);
            cursor: pointer;
            font-size: var(--font-size-sm);
            &.restore-decision-check {
              padding: 5px 10px;
              border: 1px solid var(--color-line);
              border-radius: 8px;
              background: var(--color-panel-soft);
              color: var(--color-text);
            }
          }
        }
      }
      .restore-search {
        display: flex;
        width: 210px;
        min-height: 32px;
        align-items: center;
        gap: 6px;
        padding: 0 11px;
        border: 1px solid var(--color-line);
        border-radius: 999px;
        color: var(--color-text-muted);
        &:focus-within {
          border-color: var(--color-primary);
        }
        input {
          width: 100%;
          min-width: 0;
          padding: 3px 0;
          border: 0;
          outline: 0;
          background: transparent;
          color: var(--color-text);
          font-size: var(--font-size-xs);
        }
      }
      .restore-list-toolbar {
        display: flex;
        flex: none;
        align-items: center;
        padding: 2px 4px;
        .restore-select-all {
          display: inline-flex;
          align-items: center;
          gap: 8px;
          color: var(--color-text-muted);
          cursor: pointer;
          font-size: var(--font-size-sm);
        }
      }
      .restore-item-list {
        display: flex;
        min-height: 0;
        flex: 1;
        flex-direction: column;
        overflow: auto;
        border: 1px solid var(--color-line);
        border-radius: 10px;
        background: var(--color-panel);
        .restore-item-row {
          display: flex;
          flex: none;
          min-width: 0;
          align-items: center;
          gap: 10px;
          padding: 0 12px;
          border-bottom: 1px solid var(--color-line);
          &:last-child {
            border-bottom: 0;
          }
          &:hover {
            background: var(--color-primary-soft);
          }
          .restore-item-button {
            display: flex;
            min-width: 0;
            flex: 1;
            align-items: center;
            gap: 10px;
            padding: 10px 0;
            border: 0;
            background: transparent;
            color: var(--color-text);
            cursor: pointer;
            text-align: left;
            .restore-item-name {
              min-width: 0;
              flex: 1;
              overflow: hidden;
              font-size: var(--font-size-sm);
              text-overflow: ellipsis;
              white-space: nowrap;
            }
            .restore-item-inspect {
              display: inline-flex;
              flex: none;
              align-items: center;
              gap: 2px;
              color: var(--color-primary);
              font-size: var(--font-size-xs);
            }
          }
        }
      }
      .restore-difference-note {
        display: flex;
        flex: none;
        align-items: center;
        gap: 8px;
        padding: 8px 12px;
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
      .restore-compare-scroll {
        display: flex;
        min-height: 0;
        flex: 1;
        flex-direction: column;
        gap: 10px;
        overflow: auto;
        .restore-comparison {
          display: grid;
          grid-template-columns: repeat(2, minmax(0, 1fr));
          align-content: start;
          border: 1px solid var(--color-line);
          border-radius: 10px;
          background: var(--color-panel-soft);
          .restore-column-head {
            display: flex;
            min-width: 0;
            min-height: 38px;
            align-items: center;
            gap: 7px;
            padding: 8px 14px;
            border-bottom: 1px solid var(--color-line);
            color: var(--color-text);
            font-size: var(--font-size-sm);
            &.restore-column-backup {
              border-left: 1px solid var(--color-line);
              background: var(--color-primary-soft);
              color: var(--color-primary);
            }
          }
          .restore-cell {
            min-width: 0;
            padding: 8px 14px;
            border-top: 1px solid var(--color-line);
            color: var(--color-text);
            font-size: var(--font-size-sm);
            line-height: 1.5;
            overflow-wrap: anywhere;
            white-space: pre-wrap;
            &:nth-child(3),
            &:nth-child(4) {
              border-top: 0;
            }
            &.restore-cell-backup {
              border-left: 1px solid var(--color-line);
              background: var(--color-primary-soft);
            }
            &.restore-cell-backup.restore-cell-different {
              background: color-mix(
                in srgb,
                var(--color-primary-soft),
                var(--color-primary) 6%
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
              font-size: var(--font-size-xs);
            }
            .restore-value {
              font-size: var(--font-size-sm);
            }
          }
          .restore-compare-empty {
            grid-column: 1 / -1;
            padding: 12px 14px;
            margin: 0;
            color: var(--color-text-muted);
            font-size: var(--font-size-sm);
          }
        }
        .restore-raw-block {
          display: flex;
          flex-direction: column;
          gap: 8px;
          .restore-raw-toggle {
            display: inline-flex;
            align-self: flex-start;
            align-items: center;
            gap: 5px;
            padding: 5px 10px;
            border: 1px solid var(--color-line);
            border-radius: 7px;
            background: var(--color-panel);
            color: var(--color-text-muted);
            cursor: pointer;
            font-size: var(--font-size-xs);
            &:hover {
              color: var(--color-text);
              border-color: var(--color-line-strong);
            }
          }
          .restore-raw-grid {
            display: grid;
            grid-template-columns: repeat(2, minmax(0, 1fr));
            gap: 10px;
            .restore-raw-pane {
              display: flex;
              min-width: 0;
              flex-direction: column;
              gap: 4px;
              .restore-raw-label {
                color: var(--color-text-muted);
                font-size: var(--font-size-xs);
              }
              .restore-raw-pre {
                margin: 0;
                padding: 10px 12px;
                max-height: 220px;
                overflow: auto;
                border: 1px solid var(--color-line);
                border-radius: 8px;
                background: var(--color-panel-soft);
                font-family: Consolas, monospace;
                font-size: var(--font-size-xs);
                line-height: 1.5;
                white-space: pre-wrap;
                word-break: break-all;
              }
            }
          }
        }
      }
    }
    .restore-item-sublabel {
      flex: none;
      padding: 2px 7px;
      border-radius: 5px;
      background: var(--color-panel-soft);
      color: var(--color-text-muted);
      font-size: var(--font-size-xs);
      white-space: nowrap;
    }
    .restore-tag {
      flex: none;
      padding: 2px 8px;
      border-radius: 999px;
      font-size: var(--font-size-xs);
      white-space: nowrap;
      &.restore-tag-added {
        background: var(--color-success-soft);
        color: var(--color-success);
      }
      &.restore-tag-conflict {
        background: var(--color-warning-soft);
        color: var(--color-warning);
      }
      &.restore-tag-muted {
        background: var(--color-panel-soft);
        color: var(--color-text-muted);
      }
    }
    .restore-empty {
      display: flex;
      flex: 1;
      align-items: center;
      justify-content: center;
      padding: 16px;
      color: var(--color-text-muted);
      font-size: var(--font-size-sm);
    }
    .restore-empty-preview {
      border: 1px solid var(--color-line);
      border-radius: 10px;
      background: var(--color-panel-soft);
    }
    .restore-footer {
      display: flex;
      flex: none;
      align-items: center;
      justify-content: space-between;
      gap: 14px;
      padding-top: 8px;
      border-top: 1px solid var(--color-line);
      .restore-custom-entry {
        display: inline-flex;
        flex: none;
        align-items: center;
        gap: 5px;
        padding: 6px 8px;
        border: 0;
        border-radius: 7px;
        background: transparent;
        color: var(--color-text-muted);
        cursor: pointer;
        font-size: var(--font-size-sm);
        &:hover:not(:disabled) {
          background: var(--color-panel-soft);
          color: var(--color-primary);
        }
        &:disabled {
          cursor: not-allowed;
          opacity: 0.5;
        }
      }
      .restore-summary {
        display: flex;
        flex-direction: column;
        gap: 2px;
        color: var(--color-text);
        font-size: var(--font-size-sm);
        .restore-hint {
          color: var(--color-text-muted);
          font-size: var(--font-size-xs);
        }
      }
      .restore-actions {
        display: flex;
        flex: none;
        gap: 8px;
        margin-left: auto;
        .restore-action {
          min-height: 38px;
          padding: 0 18px;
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
