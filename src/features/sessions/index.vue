<template>
  <section class="sessions-view">
    <header class="sessions-view-head">
      <div class="sessions-view-title">
        <h1 class="sessions-view-heading">会话管理</h1>
        <span class="sessions-view-summary">
          {{ filteredSessions.length }} / {{ sessions.length }} 个会话
        </span>
        <span v-if="remoteSearching" class="sessions-view-tag">
          正在全文检索…
        </span>
        <span v-else-if="remoteSessions" class="sessions-view-tag is-active">
          全文检索结果
        </span>
      </div>

      <div class="sessions-view-actions">
        <button
          class="sessions-btn"
          type="button"
          title="打开会话回收站"
          @click="openRecycle"
        >
          <RotateCcw :size="15" />
          <span class="sessions-btn-label">回收站</span>
          <span v-if="recycledSessions.length" class="sessions-btn-badge">
            <span class="sessions-btn-badge-count">
              {{ recycledSessions.length }}
            </span>
          </span>
        </button>
        <button
          class="sessions-btn"
          type="button"
          title="刷新扫描本地 CLI 会话"
          @click="handleRefresh"
        >
          <RefreshCw :size="15" />
          <span class="sessions-btn-label">刷新扫描</span>
        </button>
      </div>
    </header>

    <section class="sessions-filter-card">
      <div class="sessions-filter-top">
        <label class="sessions-search-box">
          <Search :size="15" class="sessions-search-icon" aria-hidden="true" />
          <input
            ref="searchInputRef"
            v-model.trim="searchQuery"
            class="sessions-search-input"
            type="text"
            aria-label="搜索会话"
            placeholder="搜索标题、内容、项目或工具…"
            @keydown.enter="searchRemoteSessions"
          />
          <button
            v-if="searchQuery"
            class="sessions-search-clear"
            type="button"
            aria-label="清除搜索"
            @click="searchQuery = ''"
          >
            <X :size="14" />
          </button>
        </label>

        <div class="sessions-project-filter" @click.stop>
          <button
            class="sessions-project-trigger"
            type="button"
            :aria-expanded="projectDropdownOpen"
            @click="toggleProjectDropdown"
          >
            <FolderOpen :size="15" class="sessions-project-trigger-icon" />
            <span class="sessions-project-trigger-label">
              {{ selectedProjectOption.label }}
            </span>
            <ChevronDown :size="14" class="sessions-project-trigger-arrow" />
          </button>

          <div v-if="projectDropdownOpen" class="sessions-project-menu">
            <div class="sessions-project-menu-search">
              <Search :size="14" class="sessions-project-menu-search-icon" />
              <input
                ref="projectSearchInputRef"
                v-model.trim="projectSearchQuery"
                class="sessions-project-menu-input"
                type="text"
                placeholder="筛选项目名称或路径…"
              />
            </div>

            <div class="sessions-project-menu-list">
              <button
                class="sessions-project-item"
                :class="{ 'is-active': projectFilter === 'all' }"
                type="button"
                @click="selectProjectFilter('all')"
              >
                <div class="sessions-project-item-top">
                  <span class="sessions-project-name">全部项目</span>
                  <span class="sessions-project-count">
                    {{ cliFilteredSessions.length }}
                  </span>
                </div>
                <span class="sessions-project-path">
                  显示当前范围内的全部会话
                </span>
              </button>

              <button
                v-for="item in visibleProjectOptions"
                :key="item.value"
                class="sessions-project-item"
                :class="{ 'is-active': projectFilter === item.value }"
                type="button"
                @click="selectProjectFilter(item.value)"
              >
                <div class="sessions-project-item-top">
                  <span class="sessions-project-name">{{ item.name }}</span>
                  <span class="sessions-project-count">{{ item.count }}</span>
                </div>
                <span class="sessions-project-path" :title="item.path">
                  {{ item.path }}
                </span>
              </button>

              <div
                v-if="!visibleProjectOptions.length && projectSearchQuery"
                class="sessions-project-empty"
              >
                没有匹配的项目
              </div>
            </div>
          </div>
        </div>

        <button
          v-if="hasActiveFilters"
          class="sessions-reset-btn"
          type="button"
          @click="resetFilters"
        >
          <RotateCcw :size="14" />
          <span class="sessions-btn-label">重置</span>
        </button>
      </div>

      <div class="sessions-filter-bottom">
        <div class="sessions-cli-pills" role="group" aria-label="CLI 来源筛选">
          <button
            v-for="tab in cliTabs"
            :key="tab.id"
            class="sessions-cli-pill"
            :class="{ 'is-active': cliFilter === tab.id }"
            type="button"
            :aria-pressed="cliFilter === tab.id"
            @click="cliFilter = tab.id"
          >
            <AiIcon
              v-if="tab.icon"
              class="sessions-cli-pill-icon"
              :name="tab.icon"
              alt=""
            />
            <span class="sessions-cli-pill-label">{{ tab.label }}</span>
            <span class="sessions-cli-pill-count">{{ tab.count }}</span>
          </button>
        </div>

        <ThemeSlot
          name="page.accent"
          :context="{ viewId: 'sessions', align: 'end' }"
        />
      </div>
    </section>

    <section class="sessions-list-shell">
      <div class="sessions-list-bar">
        <span class="sessions-list-bar-title">会话列表</span>
        <div class="sessions-list-bar-right">
          <button
            v-if="groupByProject && groupedSessions.length > 1"
            class="sessions-group-toggle"
            type="button"
            @click="toggleAllWorkspaces"
          >
            {{ allWorkspacesCollapsed ? "全部展开" : "全部折叠" }}
          </button>
          <button
            class="sessions-group-toggle"
            :class="{ 'is-active': groupByProject }"
            type="button"
            :aria-pressed="groupByProject"
            @click="toggleGroupByProject"
          >
            按工作区分组
          </button>
          <span class="sessions-list-bar-count">
            {{
              groupByProject
                ? `${groupedSessions.length} 个工作区 · ${filteredSessions.length} 条`
                : `显示 ${pageStart}-${pageEnd} / ${filteredSessions.length} 条`
            }}
          </span>
        </div>
      </div>

      <div v-if="filteredSessions.length" ref="listRef" class="sessions-list">
        <section
          v-for="section in renderSections"
          :key="section.key"
          class="sessions-workspace-group"
        >
          <button
            v-if="!section.isFlat"
            class="sessions-workspace-header"
            :class="{ 'is-collapsed': isWorkspaceCollapsed(section.key) }"
            type="button"
            :aria-expanded="!isWorkspaceCollapsed(section.key)"
            @click="toggleWorkspace(section.key)"
          >
            <ChevronRight
              v-if="isWorkspaceCollapsed(section.key)"
              :size="14"
              class="sessions-workspace-chevron"
            />
            <ChevronDown v-else :size="14" class="sessions-workspace-chevron" />
            <FolderOpen :size="14" class="sessions-workspace-icon" />
            <span class="sessions-workspace-name" :title="section.path">
              {{ section.name }}
            </span>
            <span
              v-if="section.path && section.path !== section.name"
              class="sessions-workspace-path"
              :title="section.path"
            >
              {{ section.path }}
            </span>
            <span class="sessions-workspace-count">
              {{ section.items.length }}
            </span>
          </button>

          <template v-if="section.isFlat || !isWorkspaceCollapsed(section.key)">
            <article
              v-for="session in section.items"
              :key="session.id"
              :data-session-id="session.id"
              class="session-row"
              :class="{ 'is-selected': selectedSession?.id === session.id }"
              role="button"
              tabindex="0"
              @click="selectSession(session)"
              @keydown.enter.prevent="selectSession(session)"
            >
              <div class="session-row-main">
                <div class="session-row-title-line">
                  <AiIcon
                    v-if="iconMap[session.cli]"
                    class="session-row-cli-icon"
                    :name="iconMap[session.cli]"
                    :alt="`${session.cliName || session.cli} 图标`"
                  />
                  <span class="session-row-title" :title="session.title">
                    {{ session.title }}
                  </span>
                  <span class="session-row-tag">
                    {{ session.cliName || session.cli }}
                  </span>
                  <span
                    v-if="
                      session.sessionType && session.sessionType !== 'local'
                    "
                    class="session-row-tag is-subtle"
                  >
                    {{ session.sessionType }}
                  </span>
                  <span
                    v-if="session.readOnly"
                    class="session-row-tag is-readonly"
                  >
                    只读
                  </span>
                </div>

                <p class="session-row-summary">
                  {{ session.summary || "暂无摘要，点击查看会话消息。" }}
                </p>

                <div class="session-row-meta">
                  <template v-if="section.isFlat">
                    <span
                      class="session-row-meta-item"
                      :title="session.projectPath || '未识别项目'"
                    >
                      {{ session.projectName || "未识别项目" }}
                    </span>
                    <span>·</span>
                  </template>
                  <span class="session-row-meta-item">
                    {{ session.model || "未识别模型" }}
                  </span>
                  <span>·</span>
                  <span>{{ session.messageCount }} 条消息</span>
                  <template v-if="session.tokenCount > 0">
                    <span>·</span>
                    <span
                      >{{ formatTokenCount(session.tokenCount) }} tokens</span
                    >
                  </template>
                  <span>·</span>
                  <span>{{ formatDateTime(session.updatedAt) }}</span>
                </div>
              </div>

              <div class="session-row-actions" @click.stop>
                <button
                  class="session-row-icon-btn"
                  type="button"
                  title="查看详情"
                  aria-label="查看详情"
                  @click="selectSession(session)"
                >
                  <Eye :size="15" />
                </button>

                <template v-if="!session.readOnly">
                  <div
                    v-if="confirmingDeleteId === session.id"
                    class="session-row-delete-confirm"
                  >
                    <button
                      class="session-row-confirm-btn"
                      type="button"
                      @click="confirmingDeleteId = ''"
                    >
                      <span class="sessions-btn-label">取消</span>
                    </button>
                    <button
                      class="session-row-confirm-btn is-danger"
                      type="button"
                      @click="confirmDeleteSession(session)"
                    >
                      <span class="sessions-btn-label">移入回收站</span>
                    </button>
                  </div>
                  <button
                    v-else
                    class="session-row-icon-btn is-danger"
                    type="button"
                    title="移动到回收站"
                    aria-label="移动到回收站"
                    @click="confirmingDeleteId = session.id"
                  >
                    <Trash2 :size="15" />
                  </button>
                </template>
              </div>
            </article>
          </template>
        </section>
      </div>

      <div v-else class="sessions-list-empty">
        <ThemeSlot name="empty.sessions" />
        <p class="sessions-list-empty-title">没有匹配的会话</p>
        <p class="sessions-list-empty-desc">
          系统会扫描已检测 CLI 的本地会话目录并生成统一索引。
        </p>
        <button
          v-if="hasActiveFilters"
          class="sessions-btn"
          type="button"
          @click="resetFilters"
        >
          <span class="sessions-btn-label">重置筛选条件</span>
        </button>
      </div>

      <footer
        v-if="filteredSessions.length && !groupByProject"
        class="sessions-pagination"
      >
        <span class="sessions-page-range">
          第 {{ currentPage }} / {{ pageCount }} 页 · {{ pageStart }}-{{
            pageEnd
          }}
          /
          {{ filteredSessions.length }}
        </span>
        <div class="sessions-page-controls">
          <select
            v-model.number="pageSize"
            class="sessions-page-select"
            aria-label="每页条数"
          >
            <option v-for="item in pageSizeOptions" :key="item" :value="item">
              {{ item }} / 页
            </option>
          </select>
          <div class="sessions-page-nav">
            <button
              class="sessions-page-btn"
              type="button"
              title="上一页"
              aria-label="上一页"
              :disabled="currentPage <= 1"
              @click="currentPage -= 1"
            >
              <ChevronLeft :size="15" />
            </button>
            <span class="sessions-page-num">
              {{ currentPage }} / {{ pageCount }}
            </span>
            <button
              class="sessions-page-btn"
              type="button"
              title="下一页"
              aria-label="下一页"
              :disabled="currentPage >= pageCount"
              @click="currentPage += 1"
            >
              <ChevronRight :size="15" />
            </button>
          </div>
        </div>
      </footer>
    </section>

    <SessionDrawer
      :cli-icon="selectedSession ? iconMap[selectedSession.cli] || '' : ''"
      :messages="selectedMessages"
      :pending="detailPending"
      :session="selectedSession"
      @close="closeDrawer"
      @open-path="$emit('open-path', $event)"
      @filter-project="filterBySessionProject"
    />

    <BaseModal
      v-if="showRecycle"
      title="会话回收站"
      :description="`${filteredRecycledSessions.length} / ${recycledSessions.length} 个已移除的会话`"
      @close="closeRecycle"
    >
      <template #header>
        <div class="recycle-modal-head">
          <div class="recycle-modal-title-group">
            <h2 class="recycle-modal-heading">会话回收站</h2>
            <span class="recycle-modal-count">
              {{ filteredRecycledSessions.length }} /
              {{ recycledSessions.length }} 个已移除会话
            </span>
          </div>
          <div class="recycle-modal-actions">
            <button
              v-if="paths.sessionRecycleDir"
              class="sessions-btn"
              type="button"
              @click="$emit('open-path', paths.sessionRecycleDir)"
            >
              <FolderOpen :size="15" />
              <span class="sessions-btn-label">打开目录</span>
            </button>
            <button
              class="sessions-icon-btn"
              type="button"
              title="关闭"
              aria-label="关闭回收站"
              @click="closeRecycle"
            >
              <X :size="16" />
            </button>
          </div>
        </div>
      </template>

      <div class="recycle-modal-body">
        <div
          v-if="!recyclePending && recycledSessions.length"
          class="recycle-filter-bar"
        >
          <label class="sessions-search-box">
            <Search
              :size="15"
              class="sessions-search-icon"
              aria-hidden="true"
            />
            <input
              v-model.trim="recycleSearchQuery"
              class="sessions-search-input"
              type="text"
              placeholder="搜索标题、项目、路径或 CLI…"
            />
            <button
              v-if="recycleSearchQuery"
              class="sessions-search-clear"
              type="button"
              aria-label="清除搜索"
              @click="recycleSearchQuery = ''"
            >
              <X :size="13" />
            </button>
          </label>

          <select
            v-model="recycleCliFilter"
            class="recycle-select"
            aria-label="筛选回收站 CLI"
          >
            <option value="all">全部 CLI</option>
            <option v-for="item in recycleCliOptions" :key="item" :value="item">
              {{ item }}
            </option>
          </select>

          <select
            v-model="recycleProjectFilter"
            class="recycle-select"
            aria-label="筛选回收站项目"
          >
            <option value="all">全部项目</option>
            <option
              v-for="item in recycleProjectOptions"
              :key="item.value"
              :value="item.value"
            >
              {{ item.name }}
            </option>
          </select>

          <button
            v-if="hasRecycleFilters"
            class="sessions-reset-btn"
            type="button"
            @click="resetRecycleFilters"
          >
            <RotateCcw :size="14" />
            <span class="sessions-btn-label">重置</span>
          </button>
        </div>

        <div v-if="recyclePending" class="recycle-state">
          <RotateCcw :size="20" class="recycle-state-icon" />
          <span>正在读取回收站……</span>
        </div>
        <div v-else-if="!recycledSessions.length" class="recycle-state">
          <RotateCcw :size="20" class="recycle-state-icon" />
          <span>回收站为空。</span>
        </div>
        <div v-else-if="!filteredRecycledSessions.length" class="recycle-state">
          <RotateCcw :size="20" class="recycle-state-icon" />
          <span>没有匹配的回收站会话。</span>
        </div>
        <div v-else class="recycle-list">
          <article
            v-for="session in pagedRecycledSessions"
            :key="session.id"
            class="recycle-card"
          >
            <div class="recycle-card-main">
              <div class="recycle-card-title-row">
                <AiIcon
                  v-if="iconMap[session.cli]"
                  class="recycle-cli-icon"
                  :name="iconMap[session.cli]"
                  :alt="`${session.cliName || session.cli} 图标`"
                />
                <h3 class="recycle-card-title">{{ session.title }}</h3>
                <span class="recycle-card-cli">
                  {{ session.cliName || session.cli }}
                </span>
              </div>
              <p class="recycle-card-path" :title="session.originalPath">
                {{ session.originalPath }}
              </p>
              <div class="recycle-card-meta">
                <span>{{ session.projectName || "未识别项目" }}</span>
                <span>·</span>
                <span>删除于 {{ formatDateTime(session.recycledAt) }}</span>
              </div>
            </div>

            <div class="recycle-card-actions">
              <template v-if="confirmingPurgeId === session.id">
                <button
                  class="sessions-btn"
                  type="button"
                  @click="confirmingPurgeId = ''"
                >
                  <span class="sessions-btn-label">取消</span>
                </button>
                <button
                  class="sessions-btn is-danger-solid"
                  type="button"
                  @click="confirmPurgeRecycledSession(session)"
                >
                  <span class="sessions-btn-label">永久删除</span>
                </button>
              </template>
              <template v-else>
                <button
                  class="sessions-btn"
                  type="button"
                  @click="restoreRecycledSession(session)"
                >
                  <RotateCcw :size="14" />
                  <span class="sessions-btn-label">还原</span>
                </button>
                <button
                  class="sessions-icon-btn is-danger"
                  type="button"
                  title="永久删除"
                  aria-label="永久删除"
                  @click="confirmingPurgeId = session.id"
                >
                  <Trash2 :size="15" />
                </button>
              </template>
            </div>
          </article>
        </div>

        <footer
          v-if="!recyclePending && filteredRecycledSessions.length"
          class="recycle-pagination"
        >
          <span class="recycle-page-info">
            {{ recyclePageStart }}-{{ recyclePageEnd }} /
            {{ filteredRecycledSessions.length }}
          </span>
          <div class="recycle-page-controls">
            <select
              v-model.number="recyclePageSize"
              class="sessions-page-select"
              aria-label="回收站每页条数"
            >
              <option v-for="item in pageSizeOptions" :key="item" :value="item">
                {{ item }} / 页
              </option>
            </select>
            <div class="sessions-page-nav">
              <button
                class="sessions-page-btn"
                type="button"
                title="上一页"
                :disabled="recycleCurrentPage <= 1"
                @click="recycleCurrentPage -= 1"
              >
                <ChevronLeft :size="15" />
              </button>
              <span class="sessions-page-num">
                {{ recycleCurrentPage }} / {{ recyclePageCount }}
              </span>
              <button
                class="sessions-page-btn"
                type="button"
                title="下一页"
                :disabled="recycleCurrentPage >= recyclePageCount"
                @click="recycleCurrentPage += 1"
              >
                <ChevronRight :size="15" />
              </button>
            </div>
          </div>
        </footer>
      </div>
    </BaseModal>
  </section>
</template>

<script setup>
import Fuse from "fuse.js"
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue"
import ThemeSlot from "@/components/ThemeSlot.vue"
import {
  ChevronDown,
  ChevronLeft,
  ChevronRight,
  Eye,
  FolderOpen,
  RefreshCw,
  RotateCcw,
  Search,
  Trash2,
  X
} from "lucide-vue-next"
import AiIcon from "@/components/AiIcon.vue"
import BaseModal from "@/components/BaseModal.vue"
import { sessionApi } from "@/api"
import { formatDateTime } from "@/utils/formatters"
import { createMessage } from "@/utils/message"
import SessionDrawer from "./components/SessionDrawer.vue"

const props = defineProps({
  paths: {
    type: Object,
    required: true
  },
  sessions: {
    type: Array,
    required: true
  }
})

const emit = defineEmits(["delete-session", "open-path", "refresh"])

const iconMap = {
  claude: "claude.svg",
  "claude-desktop": "claude.svg",
  codex: "codex.svg",
  workbuddy: "codebuddy.svg",
  "workbuddy-ai": "codebuddy.svg",
  antigravity: "antigravity.svg"
  // 当前版本暂不启用 Gemini 和 OpenCode。
  // gemini: 'geminicli.svg',
  // opencode: 'opencode.svg'
}

const pageSizeOptions = [10, 20, 50, 100]

const searchQuery = ref("")
const cliFilter = ref("all")
const projectFilter = ref("all")
const projectDropdownOpen = ref(false)
const projectSearchQuery = ref("")
const remoteSessions = ref(null)
const remoteSearching = ref(false)
const selectedSession = ref(null)
const selectedMessages = ref([])
const detailPending = ref(false)
const confirmingDeleteId = ref("")
const showRecycle = ref(false)
const recyclePending = ref(false)
const recycledSessions = ref([])
const recycleSearchQuery = ref("")
const recycleCliFilter = ref("all")
const recycleProjectFilter = ref("all")
const recycleCurrentPage = ref(1)
const recyclePageSize = ref(20)
const confirmingPurgeId = ref("")
const currentPage = ref(1)
const pageSize = ref(20)
const groupByProject = ref(false)
const collapsedWorkspaces = ref(new Set())

const listRef = ref(null)
const searchInputRef = ref(null)
const projectSearchInputRef = ref(null)

// 会话消息内存缓存，避免重复打开已读会话时重复请求闪烁
const messagesCache = new Map()
let searchRequestSeq = 0
let detailRequestSeq = 0

const searchedSessions = computed(() => {
  if (remoteSessions.value) return remoteSessions.value
  if (!searchQuery.value) return props.sessions

  return new Fuse(props.sessions, {
    keys: [
      "title",
      "summary",
      "projectName",
      "projectPath",
      "model",
      "cliName",
      "externalSessionId",
      "accountUid",
      "sourceInstance",
      "sessionType"
    ],
    threshold: 0.36
  })
    .search(searchQuery.value)
    .map((item) => item.item)
})

const cliTabs = computed(() => {
  const counts = new Map()
  for (const item of searchedSessions.value) {
    const label = item.cliName || item.cli
    const existing = counts.get(label)
    if (existing) {
      existing.count += 1
    } else {
      counts.set(label, {
        label,
        count: 1,
        icon: iconMap[item.cli] || ""
      })
    }
  }
  const tabs = [
    { id: "all", label: "全部", count: searchedSessions.value.length, icon: "" }
  ]
  const sorted = Array.from(counts.values()).sort(
    (a, b) => b.count - a.count || a.label.localeCompare(b.label)
  )
  for (const item of sorted) {
    tabs.push({
      id: item.label,
      label: item.label,
      count: item.count,
      icon: item.icon
    })
  }
  return tabs
})

const cliFilteredSessions = computed(() =>
  searchedSessions.value.filter((item) => {
    if (cliFilter.value === "all") return true
    return (item.cliName || item.cli) === cliFilter.value
  })
)

const projectOptions = computed(() => {
  const options = new Map()
  for (const session of cliFilteredSessions.value) {
    const value = getProjectFilterValue(session)
    const existing = options.get(value)
    if (existing) {
      existing.count += 1
    } else {
      options.set(value, {
        value,
        name: resolveProjectName(session.projectPath),
        path: value === "unknown-project" ? "未识别项目路径" : value,
        count: 1
      })
    }
  }
  return Array.from(options.values()).sort((left, right) =>
    left.name.localeCompare(right.name, "zh-Hans-CN")
  )
})

const visibleProjectOptions = computed(() => {
  const kw = projectSearchQuery.value.toLowerCase()
  if (!kw) return projectOptions.value
  return projectOptions.value.filter(
    (item) =>
      item.name.toLowerCase().includes(kw) ||
      item.path.toLowerCase().includes(kw)
  )
})

const selectedProjectOption = computed(() => {
  if (projectFilter.value === "all") return { label: "全部项目" }
  const option = projectOptions.value.find(
    (item) => item.value === projectFilter.value
  )
  return { label: option?.name || "全部项目" }
})

const filteredSessions = computed(() =>
  cliFilteredSessions.value.filter((item) => {
    if (projectFilter.value === "all") return true
    return getProjectFilterValue(item) === projectFilter.value
  })
)

const hasActiveFilters = computed(
  () =>
    Boolean(searchQuery.value) ||
    cliFilter.value !== "all" ||
    projectFilter.value !== "all"
)

const pageCount = computed(() =>
  Math.max(1, Math.ceil(filteredSessions.value.length / pageSize.value))
)

const pageStart = computed(() => {
  if (!filteredSessions.value.length) return 0
  return (currentPage.value - 1) * pageSize.value + 1
})

const pageEnd = computed(() =>
  Math.min(currentPage.value * pageSize.value, filteredSessions.value.length)
)

const pagedSessions = computed(() =>
  filteredSessions.value.slice(pageStart.value - 1, pageEnd.value)
)

const groupedSessions = computed(() => {
  const map = new Map()
  for (const session of filteredSessions.value) {
    const key = getProjectFilterValue(session)
    const path = session.projectPath || ""
    const name = resolveProjectName(path)
    const existing = map.get(key)
    if (existing) {
      existing.items.push(session)
    } else {
      map.set(key, { key, name, path, items: [session], isFlat: false })
    }
  }
  return Array.from(map.values()).sort(
    (a, b) => (b.items[0]?.updatedAt || 0) - (a.items[0]?.updatedAt || 0)
  )
})

const renderSections = computed(() =>
  groupByProject.value
    ? groupedSessions.value
    : [{ key: "__flat__", isFlat: true, items: pagedSessions.value }]
)

const allWorkspacesCollapsed = computed(
  () =>
    groupedSessions.value.length > 0 &&
    groupedSessions.value.every((group) =>
      collapsedWorkspaces.value.has(group.key)
    )
)

function isWorkspaceCollapsed(key) {
  // 搜索时自动展开命中分组，避免结果被折叠隐藏。
  if (searchQuery.value.trim()) return false
  return collapsedWorkspaces.value.has(key)
}

function toggleWorkspace(key) {
  const next = new Set(collapsedWorkspaces.value)
  if (next.has(key)) {
    next.delete(key)
  } else {
    next.add(key)
  }
  collapsedWorkspaces.value = next
}

function toggleAllWorkspaces() {
  if (allWorkspacesCollapsed.value) {
    collapsedWorkspaces.value = new Set()
  } else {
    collapsedWorkspaces.value = new Set(
      groupedSessions.value.map((group) => group.key)
    )
  }
}

function toggleGroupByProject() {
  groupByProject.value = !groupByProject.value
  if (groupByProject.value) {
    // 默认仅展开最近活跃的前 3 个工作区，减少首屏滚动负担。
    const groups = groupedSessions.value
    collapsedWorkspaces.value =
      groups.length > 5
        ? new Set(groups.slice(3).map((group) => group.key))
        : new Set()
  }
  nextTick(() => {
    if (listRef.value) listRef.value.scrollTop = 0
  })
}

function formatTokenCount(value) {
  const num = Number(value || 0)
  if (num >= 1_000_000) return `${(num / 1_000_000).toFixed(1)}M`
  if (num >= 1_000) return `${(num / 1_000).toFixed(1)}k`
  return String(num)
}

const recycleCliOptions = computed(() =>
  Array.from(
    new Set(recycledSessions.value.map((item) => item.cliName || item.cli))
  )
)

const searchedRecycledSessions = computed(() => {
  if (!recycleSearchQuery.value) return recycledSessions.value
  return new Fuse(recycledSessions.value, {
    keys: [
      "title",
      "summary",
      "projectName",
      "projectPath",
      "originalPath",
      "model",
      "cliName",
      "cli"
    ],
    threshold: 0.36
  })
    .search(recycleSearchQuery.value)
    .map((item) => item.item)
})

const cliFilteredRecycledSessions = computed(() =>
  searchedRecycledSessions.value.filter((item) => {
    if (recycleCliFilter.value === "all") return true
    return (item.cliName || item.cli) === recycleCliFilter.value
  })
)

const recycleProjectOptions = computed(() => {
  const options = new Map()
  for (const session of cliFilteredRecycledSessions.value) {
    const value = getProjectFilterValue(session)
    if (!options.has(value)) {
      options.set(value, {
        value,
        name: resolveProjectName(session.projectPath),
        path: value === "unknown-project" ? "未识别项目路径" : value
      })
    }
  }
  return Array.from(options.values()).sort((left, right) =>
    left.name.localeCompare(right.name, "zh-Hans-CN")
  )
})

const filteredRecycledSessions = computed(() =>
  cliFilteredRecycledSessions.value.filter((item) => {
    if (recycleProjectFilter.value === "all") return true
    return getProjectFilterValue(item) === recycleProjectFilter.value
  })
)

const hasRecycleFilters = computed(
  () =>
    Boolean(recycleSearchQuery.value) ||
    recycleCliFilter.value !== "all" ||
    recycleProjectFilter.value !== "all"
)

const recyclePageCount = computed(() =>
  Math.max(
    1,
    Math.ceil(filteredRecycledSessions.value.length / recyclePageSize.value)
  )
)

const recyclePageStart = computed(() => {
  if (!filteredRecycledSessions.value.length) return 0
  return (recycleCurrentPage.value - 1) * recyclePageSize.value + 1
})

const recyclePageEnd = computed(() =>
  Math.min(
    recycleCurrentPage.value * recyclePageSize.value,
    filteredRecycledSessions.value.length
  )
)

const pagedRecycledSessions = computed(() =>
  filteredRecycledSessions.value.slice(
    recyclePageStart.value - 1,
    recyclePageEnd.value
  )
)

watch(searchQuery, (value) => {
  remoteSessions.value = null
  currentPage.value = 1
  clearTimeout(searchRemoteSessions.timer)
  if (!value) {
    remoteSearching.value = false
    return
  }
  searchRemoteSessions.timer = setTimeout(() => {
    searchRemoteSessions()
  }, 360)
})

watch([cliFilter, projectFilter], () => {
  currentPage.value = 1
  scrollListTop()
})

watch(cliFilter, () => {
  projectDropdownOpen.value = false
})

watch(projectOptions, (options) => {
  if (projectFilter.value === "all") return
  if (!options.some((item) => item.value === projectFilter.value)) {
    projectFilter.value = "all"
  }
})

watch(pageSize, () => {
  currentPage.value = 1
  scrollListTop()
})

watch(currentPage, () => {
  scrollListTop()
})

watch([recycleSearchQuery, recycleCliFilter, recycleProjectFilter], () => {
  recycleCurrentPage.value = 1
})

watch(recycleProjectOptions, (options) => {
  if (recycleProjectFilter.value === "all") return
  if (!options.some((item) => item.value === recycleProjectFilter.value)) {
    recycleProjectFilter.value = "all"
  }
})

watch(recyclePageSize, () => {
  recycleCurrentPage.value = 1
})

watch(
  () => filteredSessions.value.length,
  () => {
    if (currentPage.value > pageCount.value) {
      currentPage.value = pageCount.value
    }
  }
)

watch(
  () => filteredRecycledSessions.value.length,
  () => {
    if (recycleCurrentPage.value > recyclePageCount.value) {
      recycleCurrentPage.value = recyclePageCount.value
    }
  }
)

watch(
  () => props.sessions,
  () => {
    remoteSessions.value = null
    if (
      selectedSession.value &&
      !props.sessions.find((item) => item.id === selectedSession.value.id)
    ) {
      closeDrawer()
    }
  }
)

function scrollListTop() {
  if (listRef.value) listRef.value.scrollTop = 0
}

async function searchRemoteSessions() {
  const query = searchQuery.value
  if (!query) {
    remoteSessions.value = null
    remoteSearching.value = false
    return
  }
  const seq = ++searchRequestSeq
  remoteSearching.value = true
  try {
    const result = await sessionApi.searchSessions({ query })
    if (seq !== searchRequestSeq) return
    remoteSessions.value = result
    currentPage.value = 1
  } finally {
    if (seq === searchRequestSeq) remoteSearching.value = false
  }
}

function normalizeProjectPath(value) {
  return String(value || "")
    .trim()
    .replace(/\\/g, "/")
    .replace(/\/+$/, "")
}

function getProjectFilterValue(session) {
  return normalizeProjectPath(session.projectPath) || "unknown-project"
}

function resolveProjectName(projectPath) {
  const text = normalizeProjectPath(projectPath)
  const parts = text.split("/").filter(Boolean)
  return parts[parts.length - 1] || "未识别项目"
}

function toggleProjectDropdown() {
  projectDropdownOpen.value = !projectDropdownOpen.value
  if (projectDropdownOpen.value) {
    projectSearchQuery.value = ""
    nextTick(() => {
      projectSearchInputRef.value?.focus()
    })
  }
}

function selectProjectFilter(value) {
  projectFilter.value = value
  projectDropdownOpen.value = false
}

function filterBySessionProject(session) {
  projectFilter.value = getProjectFilterValue(session)
}

function resetFilters() {
  searchQuery.value = ""
  remoteSessions.value = null
  cliFilter.value = "all"
  projectFilter.value = "all"
  projectDropdownOpen.value = false
}

function handleRefresh() {
  messagesCache.clear()
  emit("refresh")
}

async function selectSession(session) {
  if (!session) return
  confirmingDeleteId.value = ""
  selectedSession.value = session
  const seq = ++detailRequestSeq

  if (messagesCache.has(session.id)) {
    selectedMessages.value = messagesCache.get(session.id)
    detailPending.value = false
    return
  }

  detailPending.value = true
  selectedMessages.value = []
  try {
    const messages = await sessionApi.loadSessionMessages({
      sessionId: session.id
    })
    if (seq !== detailRequestSeq) return
    messagesCache.set(session.id, messages || [])
    selectedMessages.value = messages || []
  } finally {
    if (seq === detailRequestSeq) detailPending.value = false
  }
}

function closeDrawer() {
  selectedSession.value = null
  selectedMessages.value = []
  detailPending.value = false
}

function confirmDeleteSession(session) {
  confirmingDeleteId.value = ""
  messagesCache.delete(session.id)
  if (selectedSession.value?.id === session.id) {
    closeDrawer()
  }
  emit("delete-session", session.id)
}

async function openRecycle() {
  showRecycle.value = true
  confirmingPurgeId.value = ""
  await loadRecycle()
}

function closeRecycle() {
  showRecycle.value = false
  confirmingPurgeId.value = ""
}

async function loadRecycle() {
  recyclePending.value = true
  try {
    recycledSessions.value = await sessionApi.listRecycledSessions()
  } finally {
    recyclePending.value = false
  }
}

function resetRecycleFilters() {
  recycleSearchQuery.value = ""
  recycleCliFilter.value = "all"
  recycleProjectFilter.value = "all"
  recycleCurrentPage.value = 1
}

async function restoreRecycledSession(session) {
  await sessionApi.restoreSession({ sessionId: session.id })
  createMessage.success("会话已还原")
  await loadRecycle()
  emit("refresh")
}

async function confirmPurgeRecycledSession(session) {
  confirmingPurgeId.value = ""
  await sessionApi.purgeSession({ sessionId: session.id })
  createMessage.success("会话已永久删除")
  await loadRecycle()
}

function handleKeydown(event) {
  const tag = event.target?.tagName
  const isEditing =
    tag === "INPUT" ||
    tag === "TEXTAREA" ||
    tag === "SELECT" ||
    event.target?.isContentEditable

  if (event.key === "Escape") {
    if (showRecycle.value) {
      closeRecycle()
      return
    }
    if (projectDropdownOpen.value) {
      projectDropdownOpen.value = false
      return
    }
    if (selectedSession.value) {
      closeDrawer()
      return
    }
    if (confirmingDeleteId.value) {
      confirmingDeleteId.value = ""
      return
    }
    if (searchQuery.value) {
      searchQuery.value = ""
    }
    return
  }

  if (showRecycle.value) return

  // Ctrl+K 或非输入态按 / 聚焦搜索框
  if (
    ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "k") ||
    (!isEditing && event.key === "/")
  ) {
    event.preventDefault()
    searchInputRef.value?.focus()
    searchInputRef.value?.select()
    return
  }

  // 抽屉打开时允许用方向键在当前页快速切换会话
  if (
    !isEditing &&
    selectedSession.value &&
    (event.key === "ArrowDown" || event.key === "ArrowUp")
  ) {
    const list = pagedSessions.value
    if (!list.length) return
    event.preventDefault()
    const delta = event.key === "ArrowDown" ? 1 : -1
    const idx = list.findIndex((item) => item.id === selectedSession.value?.id)
    if (idx < 0) return
    const nextIdx = Math.min(Math.max(idx + delta, 0), list.length - 1)
    selectSession(list[nextIdx])
  }
}

function closeProjectDropdown() {
  projectDropdownOpen.value = false
}

onMounted(() => {
  document.addEventListener("click", closeProjectDropdown)
  window.addEventListener("keydown", handleKeydown)
})

onBeforeUnmount(() => {
  clearTimeout(searchRemoteSessions.timer)
  document.removeEventListener("click", closeProjectDropdown)
  window.removeEventListener("keydown", handleKeydown)
})
</script>

<style scoped lang="less">
.sessions-view {
  display: flex;
  height: 100%;
  min-height: 0;
  flex-direction: column;
  gap: 12px;
  overflow: hidden;

  // 图标按盒子几何居中，文字按行盒居中时墨迹整体偏上（拉丁字体与中文字体偏移量还不一致）。
  // 用 text-box 把文字行盒裁到「大写字高 ~ 基线」后再参与 flex 居中，图标、文字、计数才会真正同轴；
  // 不支持 text-box 的旧内核会自动退回普通行盒居中，不影响布局。
  .sessions-btn-label,
  .sessions-btn-badge-count,
  .sessions-project-trigger-label,
  .sessions-cli-pill-label,
  .sessions-cli-pill-count {
    text-box: trim-both cap alphabetic;
  }

  // 会话标题是自由文本，中英混排时中文字形顶端高于大写字高，按字体文本度量裁切才能和图标同轴。
  .session-row-title {
    text-box: trim-both text alphabetic;
  }

  .sessions-view-head {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding-bottom: 10px;
    border-bottom: 1px solid var(--color-line);

    .sessions-view-title {
      display: flex;
      min-width: 0;
      align-items: center;
      gap: 10px;

      .sessions-view-heading {
        margin: 0;
        color: var(--color-text);
        font-size: var(--font-size-xl);
        line-height: 1.2;
        white-space: nowrap;
      }

      .sessions-view-summary {
        padding: 2px 9px;
        border: 1px solid var(--color-line);
        border-radius: 999px;
        background: var(--color-panel);
        color: var(--color-text-muted);
        font-size: var(--font-size-sm);
        font-variant-numeric: tabular-nums;
        white-space: nowrap;
      }

      .sessions-view-tag {
        padding: 2px 9px;
        border: 1px solid var(--color-line);
        border-radius: 999px;
        background: var(--color-panel-soft);
        color: var(--color-text-muted);
        font-size: var(--font-size-xs);
        white-space: nowrap;

        &.is-active {
          border-color: var(--color-info-line);
          background: var(--color-primary-soft);
          color: var(--color-primary);
        }
      }
    }

    .sessions-view-actions {
      display: flex;
      flex: none;
      align-items: center;
      gap: 8px;
    }
  }

  .sessions-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    height: 36px;
    padding: 0 12px;
    border: 1px solid var(--color-line);
    border-radius: 8px;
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

    .sessions-btn-badge {
      display: inline-flex;
      box-sizing: border-box;
      height: 18px;
      align-items: center;
      justify-content: center;
      padding: 0 6px;
      border-radius: 999px;
      background: var(--color-primary-soft);
      color: var(--color-primary);
      font-size: var(--font-size-xs);
      font-variant-numeric: tabular-nums;
      line-height: 1;
    }
  }

  .sessions-icon-btn {
    display: inline-grid;
    width: 34px;
    height: 34px;
    flex: none;
    padding: 0;
    place-items: center;
    border: 1px solid var(--color-line);
    border-radius: 8px;
    background: var(--color-panel);
    color: var(--color-text-muted);
    cursor: pointer;

    &:hover {
      border-color: var(--color-primary);
      background: var(--color-primary-soft);
      color: var(--color-primary);
    }

    &.is-danger {
      color: var(--color-danger);

      &:hover {
        border-color: var(--color-danger);
        background: var(--color-danger-soft);
        color: var(--color-danger);
      }
    }
  }

  .sessions-filter-card {
    display: flex;
    flex: none;
    flex-direction: column;
    gap: 10px;
    padding: 12px 14px;
    border: 1px solid var(--color-line);
    border-radius: 10px;
    background: var(--color-panel);

    .sessions-filter-top {
      display: flex;
      align-items: center;
      gap: 8px;

      .sessions-project-filter {
        position: relative;
        flex: none;

        .sessions-project-trigger {
          display: inline-flex;
          width: 220px;
          height: 38px;
          align-items: center;
          gap: 7px;
          padding: 0 10px;
          border: 1px solid var(--color-line);
          border-radius: 8px;
          background: var(--color-panel);
          color: var(--color-text);
          cursor: pointer;
          font: inherit;
          font-size: var(--font-size-sm);
          text-align: left;

          &:hover {
            border-color: var(--color-primary);
          }

          .sessions-project-trigger-icon,
          .sessions-project-trigger-arrow {
            flex: none;
            color: var(--color-text-muted);
          }

          .sessions-project-trigger-label {
            min-width: 0;
            flex: 1;
            // 裁到基线后行盒变矮，靠上下 padding 留出中文字形溢出墨迹的空间，避免被 overflow 裁掉。
            padding: 4px 0;
            overflow: hidden;
            text-overflow: ellipsis;
            white-space: nowrap;
          }
        }

        .sessions-project-menu {
          position: absolute;
          top: calc(100% + 6px);
          right: 0;
          z-index: 25;
          display: flex;
          width: 380px;
          max-height: 360px;
          flex-direction: column;
          overflow: hidden;
          border: 1px solid var(--color-line);
          border-radius: 10px;
          background: var(--color-panel);
          box-shadow: var(--shadow-panel);

          .sessions-project-menu-search {
            display: flex;
            flex: none;
            align-items: center;
            gap: 6px;
            padding: 8px 10px;
            border-bottom: 1px solid var(--color-line);
            color: var(--color-text-muted);

            .sessions-project-menu-search-icon {
              flex: none;
            }

            .sessions-project-menu-input {
              flex: 1;
              min-width: 0;
              border: 0;
              background: transparent;
              color: var(--color-text);
              font: inherit;
              font-size: var(--font-size-sm);
              outline: none;
            }
          }

          .sessions-project-menu-list {
            display: flex;
            min-height: 0;
            flex: 1;
            flex-direction: column;
            overflow: auto;

            .sessions-project-item {
              display: flex;
              flex-direction: column;
              gap: 3px;
              padding: 9px 12px;
              border: 0;
              border-bottom: 1px solid var(--color-line);
              background: transparent;
              color: var(--color-text);
              cursor: pointer;
              text-align: left;

              &:hover {
                background: var(--color-panel-soft);
              }

              &.is-active {
                background: var(--color-primary-soft);

                .sessions-project-item-top .sessions-project-name {
                  color: var(--color-primary);
                }
              }

              .sessions-project-item-top {
                display: flex;
                align-items: center;
                justify-content: space-between;
                gap: 8px;

                .sessions-project-name {
                  min-width: 0;
                  overflow: hidden;
                  font-size: var(--font-size-base);
                  text-overflow: ellipsis;
                  white-space: nowrap;
                }

                .sessions-project-count {
                  flex: none;
                  color: var(--color-text-soft);
                  font-size: var(--font-size-xs);
                  font-variant-numeric: tabular-nums;
                }
              }

              .sessions-project-path {
                overflow: hidden;
                color: var(--color-text-muted);
                font-size: var(--font-size-xs);
                text-overflow: ellipsis;
                white-space: nowrap;
              }
            }

            .sessions-project-empty {
              padding: 18px;
              color: var(--color-text-muted);
              font-size: var(--font-size-sm);
              text-align: center;
            }
          }
        }
      }
    }

    .sessions-filter-bottom {
      display: flex;
      align-items: center;
      justify-content: space-between;
      gap: 12px;

      .sessions-cli-pills {
        display: flex;
        flex: 1;
        min-width: 0;
        flex-wrap: wrap;
        align-items: center;
        gap: 6px;

        .sessions-cli-pill {
          display: inline-flex;
          align-items: center;
          gap: 5px;
          height: 28px;
          padding: 0 10px;
          border: 1px solid var(--color-line);
          border-radius: 999px;
          background: var(--color-panel);
          color: var(--color-text-muted);
          cursor: pointer;
          font-size: var(--font-size-xs);
          line-height: 1;
          white-space: nowrap;
          transition:
            background-color 0.15s ease,
            border-color 0.15s ease,
            color 0.15s ease;

          &:hover {
            border-color: var(--color-line-strong);
            color: var(--color-text);
          }

          &.is-active {
            border-color: var(--color-primary-solid);
            background: var(--color-primary-solid);
            color: #ffffff;
          }

          .sessions-cli-pill-icon {
            width: 13px;
            height: 13px;
            flex: none;
            object-fit: contain;
          }

          .sessions-cli-pill-count {
            font-size: var(--font-size-xs);
            font-variant-numeric: tabular-nums;
            opacity: 0.85;
          }
        }
      }
    }
  }

  .sessions-search-box {
    display: flex;
    flex: 1;
    min-width: 0;
    height: 38px;
    align-items: center;
    gap: 8px;
    padding: 0 12px;
    border: 1px solid var(--color-line);
    border-radius: 8px;
    background: var(--color-panel);
    color: var(--color-text-muted);
    transition:
      border-color 0.15s ease,
      box-shadow 0.15s ease;

    &:focus-within {
      border-color: var(--color-primary);
      box-shadow: 0 0 0 3px rgba(37, 99, 235, 0.12);
    }

    .sessions-search-icon {
      flex: none;
    }

    .sessions-search-input {
      flex: 1;
      min-width: 0;
      border: 0;
      background: transparent;
      color: var(--color-text);
      font: inherit;
      font-size: var(--font-size-base);
      outline: none;

      &::placeholder {
        color: var(--color-text-soft);
      }
    }

    .sessions-search-clear {
      display: inline-grid;
      flex: none;
      width: 22px;
      height: 22px;
      padding: 0;
      place-items: center;
      border: 0;
      border-radius: 50%;
      background: transparent;
      color: var(--color-text-muted);
      cursor: pointer;

      &:hover {
        background: var(--color-line);
        color: var(--color-text);
      }
    }
  }

  .sessions-reset-btn {
    display: inline-flex;
    flex: none;
    align-items: center;
    gap: 5px;
    height: 38px;
    padding: 0 12px;
    border: 1px solid var(--color-line);
    border-radius: 8px;
    background: var(--color-panel);
    color: var(--color-text-muted);
    cursor: pointer;
    font-size: var(--font-size-sm);
    white-space: nowrap;

    &:hover {
      border-color: var(--color-primary);
      color: var(--color-primary);
    }
  }

  .sessions-list-shell {
    display: flex;
    min-width: 0;
    min-height: 0;
    flex: 1;
    flex-direction: column;
    overflow: hidden;
    border: 1px solid var(--color-line);
    border-radius: 10px;
    background: var(--color-panel);

    .sessions-list-bar {
      display: flex;
      flex: none;
      align-items: center;
      justify-content: space-between;
      gap: 8px;
      padding: 10px 16px;
      border-bottom: 1px solid var(--color-line);

      .sessions-list-bar-title {
        color: var(--color-text);
        font-size: var(--font-size-sm);
      }

      .sessions-list-bar-right {
        display: flex;
        align-items: center;
        gap: 10px;
      }

      .sessions-group-toggle {
        height: 24px;
        padding: 0 9px;
        border: 1px solid var(--color-line);
        border-radius: 6px;
        background: var(--color-panel);
        color: var(--color-text-muted);
        font: inherit;
        font-size: var(--font-size-xs);
        cursor: pointer;
        transition:
          border-color 0.14s ease,
          background-color 0.14s ease,
          color 0.14s ease;

        &:hover {
          border-color: var(--color-line-strong);
          color: var(--color-text);
        }

        &.is-active {
          border-color: color-mix(
            in srgb,
            var(--color-primary) 45%,
            transparent
          );
          background: var(--color-primary-soft);
          color: var(--color-primary);
          font-weight: 500;
        }
      }

      .sessions-list-bar-count {
        color: var(--color-text-muted);
        font-size: var(--font-size-sm);
        font-variant-numeric: tabular-nums;
      }
    }

    .sessions-workspace-group {
      display: flex;
      flex-direction: column;
    }

    .sessions-workspace-header {
      position: sticky;
      top: 0;
      z-index: 2;
      display: flex;
      width: 100%;
      align-items: center;
      gap: 7px;
      padding: 8px 16px;
      border: 0;
      border-bottom: 1px solid var(--color-line);
      background: var(--color-panel-soft);
      color: var(--color-text);
      font: inherit;
      font-size: var(--font-size-xs);
      text-align: left;
      cursor: pointer;
      transition: background-color 0.14s ease;

      &:hover {
        background: color-mix(
          in srgb,
          var(--color-primary-soft) 60%,
          var(--color-panel-soft)
        );
      }

      &.is-collapsed {
        background: var(--color-panel);
      }
    }

    .sessions-workspace-chevron,
    .sessions-workspace-icon {
      flex: none;
      color: var(--color-text-muted);
    }

    .sessions-workspace-icon {
      color: var(--color-primary);
      opacity: 0.82;
    }

    .sessions-workspace-name {
      flex: none;
      font-weight: 600;
      color: var(--color-text);
    }

    .sessions-workspace-path {
      flex: 1;
      min-width: 0;
      overflow: hidden;
      color: var(--color-text-soft);
      font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
      text-overflow: ellipsis;
      white-space: nowrap;
    }

    .sessions-workspace-count {
      flex: none;
      margin-left: auto;
      padding: 1px 7px;
      border-radius: 999px;
      background: var(--color-panel);
      border: 1px solid var(--color-line);
      color: var(--color-text-muted);
      font-variant-numeric: tabular-nums;
    }

    .sessions-list {
      display: flex;
      min-height: 0;
      flex: 1;
      flex-direction: column;
      overflow: auto;

      .session-row {
        position: relative;
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 16px;
        padding: 14px 16px;
        border-bottom: 1px solid var(--color-line);
        background: var(--color-panel);
        color: var(--color-text);
        cursor: pointer;
        outline: none;
        transition: background-color 0.12s ease;

        &:hover {
          background: var(--color-panel-soft);
        }

        &.is-selected {
          background: var(--color-primary-soft);

          &::before {
            content: "";
            position: absolute;
            top: 0;
            bottom: 0;
            left: 0;
            width: 3px;
            background: var(--color-primary-solid);
          }
        }

        .session-row-main {
          display: flex;
          min-width: 0;
          flex: 1;
          flex-direction: column;
          gap: 6px;

          .session-row-title-line {
            display: flex;
            min-width: 0;
            align-items: center;
            gap: 8px;

            .session-row-cli-icon {
              width: 17px;
              height: 17px;
              flex: none;
            }

            .session-row-title {
              min-width: 0;
              // 同上：text-box 裁切后行盒只剩大写字高，补上下 padding 防止字形被 overflow 裁掉。
              padding: 5px 0;
              overflow: hidden;
              color: var(--color-text);
              font-size: var(--font-size-base);
              text-overflow: ellipsis;
              white-space: nowrap;
            }

            .session-row-tag {
              display: inline-flex;
              flex: none;
              align-items: center;
              justify-content: center;
              padding: 3px 8px;
              border: 1px solid var(--color-line);
              border-radius: 999px;
              background: var(--color-panel-soft);
              color: var(--color-text-muted);
              font-size: var(--font-size-xs);
              line-height: 1;
              white-space: nowrap;

              &.is-subtle {
                background: color-mix(
                  in srgb,
                  var(--color-primary) 8%,
                  var(--color-panel)
                );
                border-color: color-mix(
                  in srgb,
                  var(--color-primary) 22%,
                  transparent
                );
                color: var(--color-primary);
              }

              &.is-readonly {
                background: var(--color-panel);
                color: var(--color-text-soft);
              }
            }
          }

          .session-row-summary {
            margin: 0;
            overflow: hidden;
            color: var(--color-text-muted);
            font-size: var(--font-size-sm);
            text-overflow: ellipsis;
            white-space: nowrap;
          }

          .session-row-meta {
            display: flex;
            flex-wrap: wrap;
            align-items: center;
            gap: 6px;
            color: var(--color-text-soft);
            font-size: var(--font-size-xs);
            font-variant-numeric: tabular-nums;

            .session-row-meta-item {
              min-width: 0;
              max-width: 260px;
              overflow: hidden;
              text-overflow: ellipsis;
              white-space: nowrap;
            }
          }
        }

        .session-row-actions {
          display: flex;
          flex: none;
          align-items: center;
          gap: 8px;

          .session-row-icon-btn {
            display: inline-grid;
            width: 32px;
            height: 32px;
            padding: 0;
            place-items: center;
            border: 1px solid var(--color-line);
            border-radius: 7px;
            background: var(--color-panel);
            color: var(--color-text-muted);
            cursor: pointer;

            &:hover {
              border-color: var(--color-primary);
              background: var(--color-primary-soft);
              color: var(--color-primary);
            }

            &.is-danger {
              color: var(--color-danger);

              &:hover {
                border-color: var(--color-danger);
                background: var(--color-danger-soft);
                color: var(--color-danger);
              }
            }
          }

          .session-row-delete-confirm {
            display: inline-flex;
            align-items: center;
            gap: 6px;

            .session-row-confirm-btn {
              display: inline-flex;
              height: 30px;
              align-items: center;
              justify-content: center;
              padding: 0 10px;
              border: 1px solid var(--color-line);
              border-radius: 6px;
              background: var(--color-panel);
              color: var(--color-text-muted);
              cursor: pointer;
              font-size: var(--font-size-sm);
              white-space: nowrap;

              &.is-danger {
                border-color: var(--color-danger);
                background: var(--color-danger);
                color: #ffffff;
              }
            }
          }
        }
      }
    }

    .sessions-list-empty {
      display: flex;
      min-height: 220px;
      flex: 1;
      flex-direction: column;
      align-items: center;
      justify-content: center;
      gap: 10px;
      padding: 24px;
      color: var(--color-text-muted);
      text-align: center;

      .sessions-list-empty-title {
        margin: 0;
        color: var(--color-text);
        font-size: var(--font-size-base);
      }

      .sessions-list-empty-desc {
        margin: 0;
        font-size: var(--font-size-sm);
      }
    }

    .sessions-pagination {
      display: flex;
      flex: none;
      align-items: center;
      justify-content: space-between;
      gap: 12px;
      padding: 10px 16px;
      border-top: 1px solid var(--color-line);
      background: var(--color-panel);
      color: var(--color-text-muted);
      font-size: var(--font-size-sm);
      font-variant-numeric: tabular-nums;

      .sessions-page-controls {
        display: flex;
        align-items: center;
        gap: 10px;
      }
    }
  }

  .sessions-page-select {
    height: 30px;
    padding: 0 8px;
    border: 1px solid var(--color-line);
    border-radius: 6px;
    background: var(--color-panel);
    color: var(--color-text);
    font-size: var(--font-size-sm);
    cursor: pointer;
  }

  .sessions-page-nav {
    display: flex;
    align-items: center;
    gap: 6px;

    .sessions-page-btn {
      display: inline-grid;
      width: 30px;
      height: 30px;
      padding: 0;
      place-items: center;
      border: 1px solid var(--color-line);
      border-radius: 6px;
      background: var(--color-panel);
      color: var(--color-text);
      cursor: pointer;

      &:hover:not(:disabled) {
        border-color: var(--color-primary);
        color: var(--color-primary);
      }

      &:disabled {
        cursor: not-allowed;
        opacity: 0.45;
      }
    }

    .sessions-page-num {
      min-width: 52px;
      text-align: center;
    }
  }

  .recycle-modal-head {
    display: flex;
    width: 100%;
    align-items: center;
    justify-content: space-between;
    gap: 12px;

    .recycle-modal-title-group {
      display: flex;
      align-items: center;
      gap: 10px;

      .recycle-modal-heading {
        margin: 0;
        color: var(--color-text);
        font-size: var(--font-size-lg);
      }

      .recycle-modal-count {
        color: var(--color-text-muted);
        font-size: var(--font-size-sm);
        font-variant-numeric: tabular-nums;
      }
    }

    .recycle-modal-actions {
      display: flex;
      align-items: center;
      gap: 8px;
    }
  }

  .recycle-modal-body {
    display: flex;
    min-height: 0;
    flex: 1;
    flex-direction: column;
    gap: 12px;
    padding-top: 8px;

    .recycle-filter-bar {
      display: flex;
      flex: none;
      align-items: center;
      gap: 8px;

      .recycle-select {
        height: 38px;
        min-width: 130px;
        max-width: 180px;
        padding: 0 10px;
        border: 1px solid var(--color-line);
        border-radius: 8px;
        background: var(--color-panel);
        color: var(--color-text);
        font: inherit;
        font-size: var(--font-size-sm);
        cursor: pointer;
      }
    }

    .recycle-state {
      display: flex;
      min-height: 220px;
      flex: 1;
      flex-direction: column;
      align-items: center;
      justify-content: center;
      gap: 8px;
      border: 1px dashed var(--color-line);
      border-radius: 10px;
      color: var(--color-text-muted);
      font-size: var(--font-size-base);

      .recycle-state-icon {
        color: var(--color-text-soft);
      }
    }

    .recycle-list {
      display: flex;
      min-height: 0;
      flex: 1;
      flex-direction: column;
      gap: 8px;
      overflow: auto;

      .recycle-card {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 12px;
        padding: 12px 14px;
        border: 1px solid var(--color-line);
        border-radius: 8px;
        background: var(--color-panel);

        &:hover {
          background: var(--color-panel-soft);
        }

        .recycle-card-main {
          display: flex;
          min-width: 0;
          flex: 1;
          flex-direction: column;
          gap: 4px;

          .recycle-card-title-row {
            display: flex;
            min-width: 0;
            align-items: center;
            gap: 8px;

            .recycle-cli-icon {
              width: 16px;
              height: 16px;
              flex: none;
            }

            .recycle-card-title {
              margin: 0;
              min-width: 0;
              overflow: hidden;
              color: var(--color-text);
              font-size: var(--font-size-base);
              text-overflow: ellipsis;
              white-space: nowrap;
            }

            .recycle-card-cli {
              flex: none;
              padding: 1px 7px;
              border: 1px solid var(--color-line);
              border-radius: 4px;
              background: var(--color-panel-soft);
              color: var(--color-text-muted);
              font-size: var(--font-size-xs);
            }
          }

          .recycle-card-path {
            margin: 0;
            overflow: hidden;
            color: var(--color-text-muted);
            font-family:
              ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
            font-size: var(--font-size-xs);
            text-overflow: ellipsis;
            white-space: nowrap;
          }

          .recycle-card-meta {
            display: flex;
            align-items: center;
            gap: 6px;
            color: var(--color-text-soft);
            font-size: var(--font-size-xs);
            font-variant-numeric: tabular-nums;
          }
        }

        .recycle-card-actions {
          display: flex;
          flex: none;
          align-items: center;
          gap: 6px;
        }
      }
    }

    .recycle-pagination {
      display: flex;
      flex: none;
      align-items: center;
      justify-content: space-between;
      gap: 8px;
      padding-top: 8px;
      border-top: 1px solid var(--color-line);
      color: var(--color-text-muted);
      font-size: var(--font-size-sm);
      font-variant-numeric: tabular-nums;

      .recycle-page-controls {
        display: flex;
        align-items: center;
        gap: 10px;
      }
    }
  }
}
</style>
