<template>
  <section class="logs-view">
    <header class="logs-view-head">
      <div class="logs-view-title">
        <h1 class="logs-view-heading">日志管理</h1>
        <div class="logs-view-tabs" role="tablist" aria-label="日志类型">
          <button
            type="button"
            role="tab"
            class="logs-view-tab"
            :class="{ 'is-active': activeTab === 'app' }"
            :aria-selected="activeTab === 'app'"
            @click="activeTab = 'app'"
          >
            <span>应用日志</span>
            <span class="logs-view-tab-badge">{{ callLogs.length }}</span>
          </button>
          <button
            type="button"
            role="tab"
            class="logs-view-tab"
            :class="{ 'is-active': activeTab === 'ai' }"
            :aria-selected="activeTab === 'ai'"
            @click="openAiLogs"
          >
            <span>大模型请求</span>
            <span class="logs-view-tab-badge">{{ aiLogs.length }}</span>
          </button>
        </div>
      </div>

      <ThemeSlot
        name="page.accent"
        :context="{ viewId: 'logs', align: 'end' }"
      />
      <div v-if="activeTab === 'app'" class="logs-view-actions">
        <button
          class="logs-btn"
          type="button"
          title="刷新日志"
          @click="emit('refresh', selectedDate)"
        >
          <RefreshCw :size="14" />
          刷新
        </button>
        <button
          class="logs-btn"
          type="button"
          :disabled="!filteredLogs.length"
          title="导出当前筛选结果为 JSON"
          @click="exportLogs"
        >
          <Download :size="14" />
          导出
        </button>
        <div
          v-if="confirmingClear"
          class="logs-clear-confirm"
          role="group"
          aria-label="确认清空日志"
        >
          <span class="logs-clear-confirm-text">确认清空？</span>
          <button
            class="logs-btn"
            type="button"
            @click="confirmingClear = false"
          >
            取消
          </button>
          <button
            class="logs-btn danger-solid"
            type="button"
            @click="confirmClearLogs"
          >
            确认清空
          </button>
        </div>
        <button
          v-else
          class="logs-btn danger"
          type="button"
          title="清空日志"
          @click="confirmingClear = true"
        >
          <Trash2 :size="14" />
          清空
        </button>
      </div>

      <div v-else class="logs-view-actions">
        <span class="logs-retention-pill">保留最近 3 小时</span>
        <button
          class="logs-btn"
          type="button"
          :disabled="aiLoading"
          title="刷新大模型请求日志"
          @click="refreshAiLogs"
        >
          <RefreshCw :size="14" :class="{ 'is-spinning': aiLoading }" />
          刷新
        </button>
      </div>
    </header>

    <section v-if="activeTab === 'app'" class="logs-filter-card">
      <div class="logs-filter-top">
        <label class="logs-search-box">
          <Search :size="15" class="logs-search-icon" aria-hidden="true" />
          <input
            ref="appSearchInputRef"
            v-model="keyword"
            class="logs-search-input"
            type="text"
            aria-label="搜索调试日志"
            placeholder="搜索接口、错误、调用编号或参数内容…（按 / 或 Ctrl+K 聚焦）"
          />
          <button
            v-if="keyword"
            class="logs-search-clear"
            type="button"
            aria-label="清除搜索"
            @click="keyword = ''"
          >
            <X :size="13" />
          </button>
        </label>

        <select
          :value="selectedDate"
          class="logs-select"
          aria-label="日期"
          @change="emit('refresh', $event.target.value)"
        >
          <option value="">最近 7 天</option>
          <option v-for="date in dates" :key="date" :value="date">
            {{ date }}
          </option>
        </select>

        <select v-model="scopeFilter" class="logs-select" aria-label="分类">
          <option value="all">全部分类</option>
          <option v-for="scope in scopeOptions" :key="scope" :value="scope">
            {{ formatLogScope(scope) }}
          </option>
        </select>

        <select v-model="serviceFilter" class="logs-select" aria-label="服务">
          <option value="all">全部服务</option>
          <option
            v-for="service in serviceOptions"
            :key="service"
            :value="service"
          >
            {{ service }}
          </option>
        </select>

        <button
          v-if="hasAppActiveFilters"
          class="logs-reset-btn"
          type="button"
          @click="resetAppFilters"
        >
          <RotateCcw :size="13" />
          重置
        </button>
      </div>

      <div class="logs-filter-bottom">
        <div class="logs-status-pills" role="group" aria-label="状态筛选">
          <button
            v-for="tab in appStatusTabs"
            :key="tab.id"
            type="button"
            class="logs-status-pill-btn"
            :class="{
              'is-active': statusFilter === tab.id,
              'is-danger': tab.id === 'error' && tab.count > 0
            }"
            :aria-pressed="statusFilter === tab.id"
            @click="statusFilter = tab.id"
          >
            <span>{{ tab.label }}</span>
            <span class="logs-status-pill-count">{{ tab.count }}</span>
          </button>
        </div>

        <span
          class="logs-filter-hint"
          :title="filePath || '按日期存储，过期日志自动彻底删除。'"
        >
          {{
            hasMore
              ? "仅展示最近 1000 条，可按日期缩小范围"
              : filePath || "按日期保存最近 7 天"
          }}
        </span>
      </div>
    </section>

    <section v-else class="logs-filter-card">
      <div class="logs-filter-top">
        <label class="logs-search-box">
          <Search :size="15" class="logs-search-icon" aria-hidden="true" />
          <input
            ref="aiSearchInputRef"
            v-model="aiKeyword"
            class="logs-search-input"
            type="text"
            aria-label="搜索大模型请求"
            placeholder="搜索模型、服务商、协议、Trace ID 或错误信息…（按 / 或 Ctrl+K 聚焦）"
          />
          <button
            v-if="aiKeyword"
            class="logs-search-clear"
            type="button"
            aria-label="清除搜索"
            @click="aiKeyword = ''"
          >
            <X :size="13" />
          </button>
        </label>

        <button
          v-if="hasAiActiveFilters"
          class="logs-reset-btn"
          type="button"
          @click="resetAiFilters"
        >
          <RotateCcw :size="13" />
          重置
        </button>
      </div>

      <div class="logs-filter-bottom">
        <div class="logs-status-pills" role="group" aria-label="请求状态筛选">
          <button
            v-for="tab in aiStatusTabs"
            :key="tab.id"
            type="button"
            class="logs-status-pill-btn"
            :class="{
              'is-active': aiStatusFilter === tab.id,
              'is-danger': tab.id === 'error' && tab.count > 0
            }"
            :aria-pressed="aiStatusFilter === tab.id"
            @click="aiStatusFilter = tab.id"
          >
            <span>{{ tab.label }}</span>
            <span class="logs-status-pill-count">{{ tab.count }}</span>
          </button>
        </div>

        <span class="logs-filter-hint">
          支持 ↑ / ↓ 切换记录，点击详情字段可快速筛选
        </span>
      </div>
    </section>

    <div
      ref="workspaceRef"
      class="logs-workspace"
      :class="{ 'is-resizing': isResizing }"
      :style="{ '--logs-split-width': `${splitRatio}%` }"
    >
      <template v-if="activeTab === 'app'">
        <section class="logs-list-shell">
          <div class="logs-list-bar">
            <span class="logs-list-bar-title">调用记录</span>
            <span class="logs-list-bar-count">
              {{ filteredLogs.length }} / {{ callLogs.length }} 条
            </span>
          </div>

          <div v-if="filteredLogs.length" ref="appListRef" class="logs-list">
            <div
              v-for="item in pagedLogs"
              :key="item.id"
              :data-log-id="item.id"
              class="log-row"
              :class="{
                'is-selected': selectedAppLog?.id === item.id,
                'is-error': item.status === 'error'
              }"
              role="button"
              tabindex="0"
              @click="selectedAppLogId = item.id"
              @keydown.enter.prevent="selectedAppLogId = item.id"
            >
              <div class="log-row-top">
                <span
                  class="log-row-dot"
                  :class="`is-${item.status || 'unknown'}`"
                  aria-hidden="true"
                />
                <span class="log-row-title">{{ formatLogTitle(item) }}</span>
                <button
                  class="log-row-copy"
                  type="button"
                  title="复制该条日志 JSON"
                  aria-label="复制该条日志 JSON"
                  @click.stop="copyLog(item)"
                >
                  <Copy :size="12" />
                </button>
                <span class="log-row-latency"
                  >{{ item.durationMs || 0 }}ms</span
                >
              </div>
              <div class="log-row-meta">
                <span class="log-row-tag">{{
                  formatLogScope(item.scope)
                }}</span>
                <span>{{ item.service || "未知服务" }}</span>
                <span class="log-row-time">{{
                  formatShortTime(item.createdAt)
                }}</span>
              </div>
              <p v-if="item.message" class="log-row-error">
                {{ item.message }}
              </p>
            </div>
          </div>

          <div v-else class="logs-list-empty">
            <ThemeSlot name="empty.logs" />
            <p class="logs-list-empty-title">暂无匹配的调用日志</p>
            <button
              v-if="hasAppActiveFilters"
              class="logs-btn"
              type="button"
              @click="resetAppFilters"
            >
              重置筛选条件
            </button>
          </div>

          <footer v-if="filteredLogs.length" class="logs-pagination">
            <span class="logs-page-range">
              {{ pageStart }}-{{ pageEnd }} / {{ filteredLogs.length }}
            </span>
            <select
              v-model.number="pageSize"
              class="logs-page-select"
              aria-label="每页条数"
            >
              <option :value="20">20 / 页</option>
              <option :value="50">50 / 页</option>
              <option :value="100">100 / 页</option>
            </select>
            <div class="logs-page-nav">
              <button
                class="logs-page-btn"
                type="button"
                :disabled="currentPage <= 1"
                aria-label="上一页"
                @click="goPage(currentPage - 1)"
              >
                <ChevronLeft :size="14" />
              </button>
              <span class="logs-page-num"
                >{{ currentPage }} / {{ pageCount }}</span
              >
              <button
                class="logs-page-btn"
                type="button"
                :disabled="currentPage >= pageCount"
                aria-label="下一页"
                @click="goPage(currentPage + 1)"
              >
                <ChevronRight :size="14" />
              </button>
            </div>
          </footer>
        </section>

        <div
          class="logs-resizer"
          role="separator"
          aria-orientation="vertical"
          aria-label="调整列表与详情宽度，双击恢复默认"
          title="拖拽调整宽度，双击恢复默认"
          @mousedown="startResize"
          @dblclick="resetSplitRatio"
        />

        <AppLogDetail
          class="logs-detail-pane"
          :log="selectedAppLog"
          :title="selectedAppLog ? formatLogTitle(selectedAppLog) : ''"
          :time-label="
            selectedAppLog ? formatLogTime(selectedAppLog.createdAt) : ''
          "
          :scope-label="
            selectedAppLog ? formatLogScope(selectedAppLog.scope) : ''
          "
          :status-label="
            selectedAppLog ? formatLogStatus(selectedAppLog.status) : ''
          "
          @copy="copyLog"
          @quick-filter="applyAppQuickFilter"
        />
      </template>

      <template v-else>
        <section class="logs-list-shell">
          <div class="logs-list-bar">
            <span class="logs-list-bar-title">请求记录</span>
            <span class="logs-list-bar-count">
              {{ filteredAiLogs.length }} / {{ aiLogs.length }} 条
            </span>
          </div>

          <div v-if="aiError" class="logs-list-empty is-error">
            {{ aiError }}
          </div>
          <div v-else-if="aiLoading && !aiLogs.length" class="logs-list-empty">
            正在读取 AI 请求日志……
          </div>
          <div
            v-else-if="filteredAiLogs.length"
            ref="aiListRef"
            class="logs-list"
          >
            <div
              v-for="item in pagedAiLogs"
              :key="item.id"
              :data-log-id="item.id"
              class="log-row"
              :class="{
                'is-selected': selectedAiLogId === item.id,
                'is-error': item.ok === false
              }"
              role="button"
              tabindex="0"
              @click="selectAiLog(item)"
              @keydown.enter.prevent="selectAiLog(item)"
            >
              <div class="log-row-top">
                <span
                  class="log-row-dot"
                  :class="formatAiStatusClass(item)"
                  aria-hidden="true"
                />
                <span class="log-row-title">
                  {{ item.requestedModel || item.physicalModel || "未知模型" }}
                </span>
                <button
                  class="log-row-copy"
                  type="button"
                  title="复制该条摘要 JSON"
                  aria-label="复制该条摘要 JSON"
                  @click.stop="copyLog(item)"
                >
                  <Copy :size="12" />
                </button>
                <span
                  v-if="item.clientResponseStatusCode || item.statusCode"
                  class="log-row-http"
                  :class="formatAiStatusClass(item)"
                >
                  {{ item.clientResponseStatusCode || item.statusCode }}
                </span>
                <span class="log-row-latency"
                  >{{ item.latencyMs ?? "—" }}ms</span
                >
              </div>
              <div class="log-row-meta">
                <span class="log-row-tag">{{
                  item.protocol || "未知协议"
                }}</span>
                <span>{{ item.providerName || "未知服务商" }}</span>
                <span>
                  {{ item.inputTokens || 0 }}/{{ item.outputTokens || 0 }} tok
                </span>
                <span class="log-row-time">{{
                  formatShortTime(item.createdAt)
                }}</span>
              </div>
              <p v-if="item.errorMessage" class="log-row-error">
                {{ item.errorMessage }}
              </p>
            </div>
          </div>
          <div v-else class="logs-list-empty">
            <p class="logs-list-empty-title">
              {{
                aiLoading
                  ? "正在读取 AI 请求日志……"
                  : hasAiActiveFilters
                    ? "没有匹配的大模型请求"
                    : "最近 3 小时没有大模型请求记录"
              }}
            </p>
            <button
              v-if="hasAiActiveFilters"
              class="logs-btn"
              type="button"
              @click="resetAiFilters"
            >
              重置筛选条件
            </button>
          </div>

          <footer v-if="filteredAiLogs.length" class="logs-pagination">
            <span class="logs-page-range">
              {{ (aiPage - 1) * aiPageSize + 1 }}-{{
                Math.min(aiPage * aiPageSize, filteredAiLogs.length)
              }}
              / {{ filteredAiLogs.length }}
            </span>
            <div class="logs-page-nav">
              <button
                class="logs-page-btn"
                type="button"
                :disabled="aiPage <= 1"
                aria-label="上一页"
                @click="aiPage--"
              >
                <ChevronLeft :size="14" />
              </button>
              <span class="logs-page-num"
                >{{ aiPage }} / {{ aiPageCount }}</span
              >
              <button
                class="logs-page-btn"
                type="button"
                :disabled="aiPage >= aiPageCount"
                aria-label="下一页"
                @click="aiPage++"
              >
                <ChevronRight :size="14" />
              </button>
            </div>
          </footer>
        </section>

        <div
          class="logs-resizer"
          role="separator"
          aria-orientation="vertical"
          aria-label="调整列表与详情宽度，双击恢复默认"
          title="拖拽调整宽度，双击恢复默认"
          @mousedown="startResize"
          @dblclick="resetSplitRatio"
        />

        <AiLogDetail
          class="logs-detail-pane"
          :item="selectedAiLogItem"
          :detail="aiLogDetail"
          :loading="aiDetailLoading"
          :error="aiDetailError"
          :time-label="
            selectedAiLogItem ? formatLogTime(selectedAiLogItem.createdAt) : ''
          "
          :status-label="
            selectedAiLogItem ? formatAiStatus(selectedAiLogItem) : ''
          "
          :status-class="
            selectedAiLogItem ? formatAiStatusClass(selectedAiLogItem) : ''
          "
          :detail-fields="aiDetailFields"
          :format-time="formatLogTime"
          @copy="copyAiLog"
          @quick-filter="applyAiQuickFilter"
        />
      </template>
    </div>
  </section>
</template>

<script setup>
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue"
import ThemeSlot from "@/components/ThemeSlot.vue"
import {
  ChevronLeft,
  ChevronRight,
  Copy,
  Download,
  RefreshCw,
  RotateCcw,
  Search,
  Trash2,
  X
} from "lucide-vue-next"
import { createMessage } from "@/utils/message"
import { multiProtocolGatewayApi } from "@/api/modules/multi-protocol-gateway"
import AppLogDetail from "./components/AppLogDetail.vue"
import AiLogDetail from "./components/AiLogDetail.vue"

const props = defineProps({
  logs: {
    type: Array,
    default: () => []
  },
  filePath: {
    type: String,
    default: ""
  },
  dates: { type: Array, default: () => [] },
  selectedDate: { type: String, default: "" },
  hasMore: { type: Boolean, default: false }
})

const emit = defineEmits(["refresh", "clear"])

const splitStorageKey = "ai-manager-logs-split-ratio"
const defaultSplitRatio = 43

function readSplitRatio() {
  try {
    const raw = Number(window.localStorage.getItem(splitStorageKey))
    if (Number.isFinite(raw) && raw >= 28 && raw <= 65) return raw
  } catch {
    // 忽略本地存储读取异常
  }
  return defaultSplitRatio
}

const activeTab = ref("app")
const confirmingClear = ref(false)
const workspaceRef = ref(null)
const appListRef = ref(null)
const aiListRef = ref(null)
const appSearchInputRef = ref(null)
const aiSearchInputRef = ref(null)
const splitRatio = ref(readSplitRatio())
const isResizing = ref(false)

// 大模型请求详情内存缓存，避免来回切换已看记录时重复请求和闪烁
const aiDetailCache = new Map()

const aiLogs = ref([])
const aiLoading = ref(false)
const aiError = ref("")
const aiKeyword = ref("")
const aiStatusFilter = ref("all")
const aiPage = ref(1)
const aiPageSize = 50
const selectedAiLogId = ref("")
const aiLogDetail = ref(null)
const aiDetailLoading = ref(false)
const aiDetailError = ref("")
let aiLoadRequest = 0
let aiDetailRequest = 0

const aiDetailFields = [
  { key: "requestSource", label: "请求来源" },
  { key: "requestMethod", label: "客户端请求方法" },
  { key: "requestPath", label: "客户端请求路径" },
  { key: "requestContentType", label: "客户端 Content-Type" },
  { key: "clientIp", label: "客户端 IP" },
  { key: "clientRequestId", label: "客户端请求 ID" },
  { key: "sessionId", label: "会话 ID" },
  { key: "userAgent", label: "客户端 User-Agent" },
  { key: "requestedModel", label: "客户端请求模型" },
  { key: "physicalModel", label: "实际调用模型" },
  { key: "upstreamProtocol", label: "上游协议" },
  { key: "sentReasoningEffort", label: "实际推理档位" },
  { key: "sentReasoningBudget", label: "实际推理预算" },
  { key: "requestHeaders", label: "客户端原始请求头（敏感值已脱敏）" },
  { key: "requestBodyCaptureComplete", label: "客户端请求体是否完整记录" },
  { key: "requestBodyLimitBytes", label: "客户端请求体记录上限（字节）" },
  { key: "requestBody", label: "客户端原始请求体" },
  { key: "canonicalRequest", label: "转换后的统一内部请求" },
  { key: "upstreamUrl", label: "实际上游请求地址" },
  { key: "upstreamStatusCode", label: "上游 HTTP 状态码" },
  { key: "clientResponseStatusCode", label: "客户端 HTTP 状态码" },
  { key: "upstreamRequestId", label: "上游请求 ID" },
  {
    key: "upstreamRequestHeaders",
    label: "实际发送的上游请求头（敏感值已脱敏）"
  },
  { key: "upstreamRequestBody", label: "转换后的上游请求体" },
  { key: "upstreamResponseHeaders", label: "上游原始响应头（敏感值已脱敏）" },
  { key: "upstreamResponseTruncated", label: "上游响应体是否被截断" },
  { key: "upstreamResponseBody", label: "上游原始响应体" },
  { key: "parsedResponse", label: "解析后的模型响应数据" },
  { key: "clientResponseHeaders", label: "返回客户端的响应头" },
  { key: "responseBody", label: "转换后的客户端响应体" },
  { key: "transportError", label: "网络传输错误" },
  { key: "errorMessage", label: "最终错误信息" }
]

const aiBaseFiltered = computed(() => {
  const kw = aiKeyword.value.trim().toLowerCase()
  if (!kw) return aiLogs.value
  return aiLogs.value.filter((item) =>
    JSON.stringify(item).toLowerCase().includes(kw)
  )
})

const aiStatusTabs = computed(() => {
  const list = aiBaseFiltered.value
  let success = 0
  let error = 0
  let pending = 0
  for (const item of list) {
    if (item.ok === true) success++
    else if (item.ok === false) error++
    else pending++
  }
  return [
    { id: "all", label: "全部", count: list.length },
    { id: "success", label: "成功", count: success },
    { id: "error", label: "失败", count: error },
    { id: "pending", label: "进行中", count: pending }
  ]
})

const filteredAiLogs = computed(() =>
  aiBaseFiltered.value.filter((item) => {
    const status =
      item.ok === true ? "success" : item.ok === false ? "error" : "pending"
    return aiStatusFilter.value === "all" || aiStatusFilter.value === status
  })
)

const hasAiActiveFilters = computed(
  () => Boolean(aiKeyword.value.trim()) || aiStatusFilter.value !== "all"
)

const aiPageCount = computed(() =>
  Math.max(1, Math.ceil(filteredAiLogs.value.length / aiPageSize))
)

const pagedAiLogs = computed(() => {
  const current = Math.min(aiPage.value, aiPageCount.value)
  const start = (current - 1) * aiPageSize
  return filteredAiLogs.value.slice(start, start + aiPageSize)
})

const selectedAiLogItem = computed(
  () =>
    filteredAiLogs.value.find((item) => item.id === selectedAiLogId.value) ||
    null
)

watch([aiKeyword, aiStatusFilter, aiLogs], () => {
  aiPage.value = 1
  scrollListTop(aiListRef.value)
})

watch(aiPage, () => {
  scrollListTop(aiListRef.value)
})

function resetAiFilters() {
  aiKeyword.value = ""
  aiStatusFilter.value = "all"
}

const scopeFilter = ref("all")
const serviceFilter = ref("all")
const statusFilter = ref("all")
const page = ref(1)
const pageSize = ref(20)
const keyword = ref("")
const selectedAppLogId = ref("")

// 开始和结束共用调用编号，已结束的调用合成一条；中断的调用仍显示为进行中。
const callLogs = computed(() => {
  const completed = new Set(
    props.logs
      .filter((item) => item.action === "finish" && item.traceId)
      .map((item) => `${item.scope}:${item.traceId}`)
  )
  return props.logs.filter(
    (item) =>
      item.action !== "start" ||
      !item.traceId ||
      !completed.has(`${item.scope}:${item.traceId}`)
  )
})

const scopeOptions = computed(() =>
  [...new Set(props.logs.map((item) => item.scope || "backend"))].sort()
)

const serviceOptions = computed(() =>
  [
    ...new Set(
      props.logs.map((item) => item.service || "未知服务").filter(Boolean)
    )
  ].sort()
)

const appBaseFiltered = computed(() => {
  const kw = keyword.value.trim().toLowerCase()
  return callLogs.value.filter((item) => {
    const scope = item.scope || "backend"
    const service = item.service || "未知服务"
    return (
      (scopeFilter.value === "all" || scopeFilter.value === scope) &&
      (serviceFilter.value === "all" || serviceFilter.value === service) &&
      (!kw || JSON.stringify(item).toLowerCase().includes(kw))
    )
  })
})

const appStatusTabs = computed(() => {
  const list = appBaseFiltered.value
  let success = 0
  let error = 0
  let pending = 0
  for (const item of list) {
    if (item.status === "success") success++
    else if (item.status === "error") error++
    else if (item.status === "pending") pending++
  }
  return [
    { id: "all", label: "全部", count: list.length },
    { id: "success", label: "成功", count: success },
    { id: "error", label: "失败", count: error },
    { id: "pending", label: "进行中", count: pending }
  ]
})

const filteredLogs = computed(() =>
  appBaseFiltered.value.filter(
    (item) => statusFilter.value === "all" || statusFilter.value === item.status
  )
)

const hasAppActiveFilters = computed(
  () =>
    Boolean(keyword.value.trim()) ||
    scopeFilter.value !== "all" ||
    serviceFilter.value !== "all" ||
    statusFilter.value !== "all"
)

const pageCount = computed(() =>
  Math.max(1, Math.ceil(filteredLogs.value.length / pageSize.value))
)

const currentPage = computed(() => Math.min(page.value, pageCount.value))

const pageStart = computed(() => {
  if (!filteredLogs.value.length) return 0
  return (currentPage.value - 1) * pageSize.value + 1
})

const pageEnd = computed(() =>
  Math.min(currentPage.value * pageSize.value, filteredLogs.value.length)
)

const pagedLogs = computed(() =>
  filteredLogs.value.slice(pageStart.value - 1, pageEnd.value)
)

const selectedAppLog = computed(() => {
  if (!pagedLogs.value.length) return null
  return (
    pagedLogs.value.find((item) => item.id === selectedAppLogId.value) ||
    pagedLogs.value[0]
  )
})

watch(
  [
    scopeFilter,
    serviceFilter,
    statusFilter,
    keyword,
    pageSize,
    () => props.logs
  ],
  () => {
    page.value = 1
    scrollListTop(appListRef.value)
  }
)

watch(currentPage, () => {
  scrollListTop(appListRef.value)
})

watch(activeTab, () => {
  confirmingClear.value = false
})

watch(
  pagedLogs,
  (list) => {
    if (!list.length) {
      selectedAppLogId.value = ""
      return
    }
    if (!list.some((item) => item.id === selectedAppLogId.value)) {
      selectedAppLogId.value = list[0].id
    }
  },
  { immediate: true }
)

function scrollListTop(container) {
  if (container) container.scrollTop = 0
}

function scrollSelectedIntoView(container, id) {
  if (!container || !id) return
  nextTick(() => {
    const row = container.querySelector(
      `[data-log-id="${CSS.escape(String(id))}"]`
    )
    row?.scrollIntoView({ block: "nearest" })
  })
}

function handleKeydown(event) {
  const tag = event.target?.tagName
  const isEditing =
    tag === "INPUT" ||
    tag === "TEXTAREA" ||
    tag === "SELECT" ||
    event.target?.isContentEditable

  // Ctrl+K 或非输入态按 / 聚焦搜索框
  if (
    ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "k") ||
    (!isEditing && event.key === "/")
  ) {
    event.preventDefault()
    const input =
      activeTab.value === "app"
        ? appSearchInputRef.value
        : aiSearchInputRef.value
    input?.focus()
    input?.select()
    return
  }

  if (event.key === "Escape") {
    if (confirmingClear.value) {
      confirmingClear.value = false
      return
    }
    if (activeTab.value === "app" && keyword.value) {
      keyword.value = ""
    } else if (activeTab.value === "ai" && aiKeyword.value) {
      aiKeyword.value = ""
    }
    return
  }

  if (isEditing || (event.key !== "ArrowDown" && event.key !== "ArrowUp")) {
    return
  }

  const delta = event.key === "ArrowDown" ? 1 : -1
  if (activeTab.value === "app") {
    const list = pagedLogs.value
    if (!list.length) return
    event.preventDefault()
    const idx = list.findIndex((item) => item.id === selectedAppLog.value?.id)
    const nextIdx = Math.min(Math.max(idx + delta, 0), list.length - 1)
    selectedAppLogId.value = list[nextIdx].id
    scrollSelectedIntoView(appListRef.value, list[nextIdx].id)
  } else {
    const list = pagedAiLogs.value
    if (!list.length) return
    event.preventDefault()
    const idx = list.findIndex((item) => item.id === selectedAiLogId.value)
    const nextIdx = Math.min(Math.max(idx + delta, 0), list.length - 1)
    selectAiLog(list[nextIdx])
    scrollSelectedIntoView(aiListRef.value, list[nextIdx].id)
  }
}

// 左右分栏拖拽调整
function startResize(event) {
  const workspace = workspaceRef.value
  if (!workspace) return
  event.preventDefault()
  isResizing.value = true
  const rect = workspace.getBoundingClientRect()

  function onMove(moveEvent) {
    const ratio = ((moveEvent.clientX - rect.left) / rect.width) * 100
    splitRatio.value = Math.min(Math.max(Math.round(ratio * 10) / 10, 28), 65)
  }

  function onUp() {
    isResizing.value = false
    window.removeEventListener("mousemove", onMove)
    window.removeEventListener("mouseup", onUp)
    try {
      window.localStorage.setItem(splitStorageKey, String(splitRatio.value))
    } catch {
      // 忽略本地存储写入异常
    }
  }

  window.addEventListener("mousemove", onMove)
  window.addEventListener("mouseup", onUp)
}

function resetSplitRatio() {
  splitRatio.value = defaultSplitRatio
  try {
    window.localStorage.removeItem(splitStorageKey)
  } catch {
    // 忽略本地存储异常
  }
}

onMounted(() => {
  window.addEventListener("keydown", handleKeydown)
})

onBeforeUnmount(() => {
  window.removeEventListener("keydown", handleKeydown)
})

function confirmClearLogs() {
  confirmingClear.value = false
  emit("clear")
}

function resetAppFilters() {
  keyword.value = ""
  scopeFilter.value = "all"
  serviceFilter.value = "all"
  statusFilter.value = "all"
}

function applyAppQuickFilter({ type, value }) {
  if (!value) return
  if (type === "scope") scopeFilter.value = value
  else if (type === "service") serviceFilter.value = value
  else if (type === "keyword") keyword.value = value
}

function applyAiQuickFilter(value) {
  if (!value) return
  aiKeyword.value = value
}

function formatLogTime(value) {
  const date = new Date(Number(value || 0))
  if (Number.isNaN(date.getTime())) return "时间未知"
  return new Intl.DateTimeFormat("zh-CN", {
    year: "numeric",
    month: "2-digit",
    day: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
    fractionalSecondDigits: 3
  }).format(date)
}

function formatShortTime(value) {
  const date = new Date(Number(value || 0))
  if (Number.isNaN(date.getTime())) return "—"
  return new Intl.DateTimeFormat("zh-CN", {
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit"
  }).format(date)
}

// 复制和导出都使用已落盘的脱敏内容，便于直接提供同一调用链的排查材料。
async function copyLog(item) {
  try {
    await navigator.clipboard.writeText(JSON.stringify(item, null, 2))
    createMessage.success("日志详情已复制")
  } catch {
    createMessage.error("日志复制失败，请使用导出功能")
  }
}

function exportLogs() {
  const blob = new Blob(
    [
      JSON.stringify(
        {
          exportedAt: new Date().toISOString(),
          date: props.selectedDate || "最近 7 天",
          logs: filteredLogs.value
        },
        null,
        2
      )
    ],
    { type: "application/json" }
  )
  const url = URL.createObjectURL(blob)
  const link = document.createElement("a")
  link.href = url
  link.download = `app-debug-${Date.now()}.json`
  link.click()
  URL.revokeObjectURL(url)
}

function formatLogScope(value) {
  if (value === "backend") return "后端"
  if (value === "renderer") return "渲染进程"
  return value || "未知"
}

function formatLogStatus(value) {
  if (value === "success") return "成功"
  if (value === "error") return "失败"
  if (value === "pending") return "进行中"
  return value || "未知"
}

function formatLogTitle(item) {
  const method = item.method || item.channel || ""
  return method.startsWith(`${item.service}:`)
    ? method
    : [item.service, method].filter(Boolean).join(".")
}

function goPage(nextPage) {
  page.value = Math.min(Math.max(nextPage, 1), pageCount.value)
}

async function loadAiLogs() {
  const request = ++aiLoadRequest
  aiLoading.value = true
  aiError.value = ""
  try {
    const result = await multiProtocolGatewayApi.getAiLogs()
    if (request !== aiLoadRequest) return
    aiLogs.value = result.logs || []
    if (
      aiLogs.value.length &&
      !aiLogs.value.some((item) => item.id === selectedAiLogId.value)
    ) {
      selectAiLog(aiLogs.value[0])
    } else if (!aiLogs.value.length) {
      selectedAiLogId.value = ""
      aiLogDetail.value = null
      aiDetailError.value = ""
    }
  } catch (error) {
    if (request !== aiLoadRequest) return
    aiError.value = error?.message || "读取 AI 请求日志失败"
  } finally {
    if (request === aiLoadRequest) aiLoading.value = false
  }
}

function refreshAiLogs() {
  aiDetailCache.clear()
  loadAiLogs()
}

function openAiLogs() {
  activeTab.value = "ai"
  loadAiLogs()
}

async function selectAiLog(item) {
  if (!item) return
  const request = ++aiDetailRequest
  selectedAiLogId.value = item.id
  aiDetailError.value = ""

  if (aiDetailCache.has(item.id)) {
    aiLogDetail.value = aiDetailCache.get(item.id)
    aiDetailLoading.value = false
    return
  }

  aiLogDetail.value = null
  aiDetailLoading.value = true
  try {
    const detail = await multiProtocolGatewayApi.getLogDetail({
      logId: item.id
    })
    if (request !== aiDetailRequest) return
    aiDetailCache.set(item.id, detail)
    aiLogDetail.value = detail
  } catch (error) {
    if (request !== aiDetailRequest) return
    aiDetailError.value = error?.message || "读取请求详情失败"
  } finally {
    if (request === aiDetailRequest) aiDetailLoading.value = false
  }
}

async function copyAiLog() {
  if (!aiLogDetail.value) return
  try {
    await navigator.clipboard.writeText(
      JSON.stringify(aiLogDetail.value, null, 2)
    )
    createMessage.success("AI 请求完整记录已复制")
  } catch {
    createMessage.error("复制失败")
  }
}

function formatAiStatus(item) {
  if (item.ok === true) return "成功"
  if (item.ok === false) return "失败"
  return "进行中"
}

function formatAiStatusClass(item) {
  if (item.ok === true) return "is-success"
  if (item.ok === false) return "is-error"
  return "is-pending"
}
</script>

<style scoped lang="less">
.logs-view {
  display: flex;
  height: 100%;
  min-height: 0;
  flex-direction: column;
  gap: 12px;
  overflow: hidden;

  .logs-view-head {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding-bottom: 10px;
    border-bottom: 1px solid var(--color-line-strong);

    .logs-view-title {
      display: flex;
      min-width: 0;
      align-items: center;
      gap: 14px;

      .logs-view-heading {
        margin: 0;
        color: var(--color-text);
        font-size: var(--font-size-xl);
        line-height: 1.2;
        white-space: nowrap;
      }

      .logs-view-tabs {
        display: inline-flex;
        align-items: center;
        gap: 3px;
        padding: 3px;
        border: 1px solid var(--color-line);
        border-radius: 8px;
        background: var(--color-panel-soft);

        .logs-view-tab {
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
          font-size: var(--font-size-base);
          white-space: nowrap;
          transition:
            background-color 0.15s ease,
            color 0.15s ease,
            border-color 0.15s ease;

          &:hover {
            color: var(--color-text);
          }

          &.is-active {
            border-color: var(--color-line);
            background: var(--color-panel);
            color: var(--color-primary);
            box-shadow: 0 1px 2px rgba(15, 23, 42, 0.05);

            .logs-view-tab-badge {
              background: var(--color-primary-soft);
              color: var(--color-primary);
            }
          }

          .logs-view-tab-badge {
            padding: 0 6px;
            border-radius: 999px;
            background: var(--color-panel-soft);
            color: var(--color-text-muted);
            font-size: var(--font-size-xs);
            font-variant-numeric: tabular-nums;
            line-height: 19px;
          }
        }
      }
    }

    .logs-view-actions {
      display: flex;
      flex: none;
      align-items: center;
      gap: 6px;

      .logs-retention-pill {
        padding: 4px 10px;
        border: 1px solid var(--color-line);
        border-radius: 999px;
        background: var(--color-panel-soft);
        color: var(--color-text-muted);
        font-size: var(--font-size-sm);
        white-space: nowrap;
      }

      .logs-clear-confirm {
        display: inline-flex;
        align-items: center;
        gap: 6px;
        padding-left: 8px;
        border-left: 1px solid var(--color-line);

        .logs-clear-confirm-text {
          color: var(--color-danger);
          font-size: var(--font-size-sm);
          white-space: nowrap;
        }
      }

      .is-spinning {
        animation: logs-spin 0.9s linear infinite;
      }
    }
  }

  .logs-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 5px;
    height: 36px;
    padding: 0 10px;
    border: 1px solid var(--color-line-strong);
    border-radius: 7px;
    background: var(--color-panel);
    color: var(--color-text);
    cursor: pointer;
    font-size: var(--font-size-base);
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

    &.danger {
      color: var(--color-danger);

      &:hover:not(:disabled) {
        border-color: var(--color-danger);
        background: var(--color-danger-soft);
        color: var(--color-danger);
      }
    }

    &.danger-solid {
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

  .logs-filter-card {
    display: flex;
    flex: none;
    flex-direction: column;
    gap: 10px;
    padding: 12px 14px;
    border: 1px solid var(--color-line-strong);
    border-radius: 10px;
    background: var(--color-panel);

    .logs-filter-top {
      display: flex;
      align-items: center;
      gap: 8px;

      .logs-search-box {
        display: flex;
        flex: 1;
        min-width: 0;
        height: 38px;
        align-items: center;
        gap: 8px;
        padding: 0 10px;
        border: 1px solid var(--color-line-strong);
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

        .logs-search-icon {
          flex: none;
        }

        .logs-search-input {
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

        .logs-search-clear {
          display: inline-grid;
          flex: none;
          width: 20px;
          height: 20px;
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

      .logs-select {
        height: 38px;
        min-width: 112px;
        max-width: 156px;
        padding: 0 10px;
        border: 1px solid var(--color-line-strong);
        border-radius: 8px;
        background: var(--color-panel);
        color: var(--color-text);
        font: inherit;
        font-size: var(--font-size-base);
        cursor: pointer;
        outline: none;

        &:focus {
          border-color: var(--color-primary);
        }
      }

      .logs-reset-btn {
        display: inline-flex;
        flex: none;
        align-items: center;
        gap: 4px;
        height: 38px;
        padding: 0 10px;
        border: 1px solid var(--color-line-strong);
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
    }

    .logs-filter-bottom {
      display: flex;
      align-items: center;
      justify-content: space-between;
      gap: 12px;

      .logs-status-pills {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 6px;

        .logs-status-pill-btn {
          display: inline-flex;
          align-items: center;
          gap: 6px;
          height: 30px;
          padding: 0 10px;
          border: 1px solid var(--color-line);
          border-radius: 999px;
          background: var(--color-panel);
          color: var(--color-text-muted);
          cursor: pointer;
          font-size: var(--font-size-sm);
          white-space: nowrap;
          transition:
            background-color 0.15s ease,
            border-color 0.15s ease,
            color 0.15s ease;

          &:hover {
            border-color: var(--color-line-strong);
            color: var(--color-text);
          }

          &.is-danger:not(.is-active) {
            border-color: var(--color-danger-line);
            color: var(--color-danger);
          }

          &.is-active {
            border-color: var(--color-primary-solid);
            background: var(--color-primary-solid);
            color: #ffffff;
          }

          .logs-status-pill-count {
            font-size: var(--font-size-xs);
            font-variant-numeric: tabular-nums;
            opacity: 0.85;
          }
        }
      }

      .logs-filter-hint {
        min-width: 0;
        overflow: hidden;
        color: var(--color-text-soft);
        font-size: var(--font-size-sm);
        text-overflow: ellipsis;
        white-space: nowrap;
      }
    }
  }

  .logs-workspace {
    display: flex;
    min-height: 0;
    flex: 1;
    overflow: hidden;

    &.is-resizing {
      user-select: none;
      cursor: col-resize;
    }

    .logs-list-shell {
      display: flex;
      width: var(--logs-split-width, 43%);
      min-width: 280px;
      min-height: 0;
      flex: none;
      flex-direction: column;
      overflow: hidden;
      border: 1px solid var(--color-line-strong);
      border-radius: 10px;
      background: var(--color-panel);

      .logs-list-bar {
        display: flex;
        flex: none;
        align-items: center;
        justify-content: space-between;
        gap: 8px;
        padding: 9px 14px;
        border-bottom: 1px solid var(--color-line);

        .logs-list-bar-title {
          color: var(--color-text);
          font-size: var(--font-size-sm);
        }

        .logs-list-bar-count {
          color: var(--color-text-muted);
          font-size: var(--font-size-sm);
          font-variant-numeric: tabular-nums;
        }
      }

      .logs-list {
        display: flex;
        min-height: 0;
        flex: 1;
        flex-direction: column;
        overflow: auto;

        .log-row {
          position: relative;
          display: flex;
          width: 100%;
          flex: none;
          flex-direction: column;
          gap: 5px;
          padding: 10px 14px;
          border-bottom: 1px solid var(--color-line);
          background: var(--color-panel);
          color: var(--color-text);
          cursor: pointer;
          text-align: left;
          outline: none;
          transition: background-color 0.12s ease;

          &:hover {
            background: var(--color-panel-soft);

            .log-row-top .log-row-copy {
              opacity: 1;
            }
          }

          &.is-error {
            background: color-mix(
              in srgb,
              var(--color-danger-soft) 55%,
              var(--color-panel)
            );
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

          .log-row-top {
            display: flex;
            min-width: 0;
            align-items: center;
            gap: 7px;

            .log-row-dot {
              width: 7px;
              height: 7px;
              flex: none;
              border-radius: 50%;
              background: var(--color-text-soft);

              &.is-success {
                background: var(--color-success);
              }

              &.is-error {
                background: var(--color-danger);
              }

              &.is-pending {
                background: var(--color-warning);
              }
            }

            .log-row-title {
              min-width: 0;
              flex: 1;
              overflow: hidden;
              color: var(--color-text);
              font-size: var(--font-size-base);
              text-overflow: ellipsis;
              white-space: nowrap;
            }

            .log-row-copy {
              display: inline-grid;
              flex: none;
              width: 22px;
              height: 22px;
              padding: 0;
              place-items: center;
              border: 1px solid var(--color-line);
              border-radius: 5px;
              background: var(--color-panel);
              color: var(--color-text-muted);
              cursor: pointer;
              opacity: 0;
              transition:
                opacity 0.12s ease,
                border-color 0.12s ease,
                color 0.12s ease;

              &:hover {
                border-color: var(--color-primary);
                color: var(--color-primary);
              }
            }

            .log-row-http {
              flex: none;
              padding: 1px 5px;
              border-radius: 4px;
              font-size: var(--font-size-xs);
              font-variant-numeric: tabular-nums;

              &.is-success {
                background: var(--color-success-soft);
                color: var(--color-success);
              }

              &.is-error {
                background: var(--color-danger-soft);
                color: var(--color-danger);
              }

              &.is-pending {
                background: var(--color-warning-soft);
                color: var(--color-warning);
              }
            }

            .log-row-latency {
              flex: none;
              color: var(--color-text-soft);
              font-size: var(--font-size-xs);
              font-variant-numeric: tabular-nums;
            }
          }

          .log-row-meta {
            display: flex;
            align-items: center;
            gap: 8px;
            padding-left: 14px;
            color: var(--color-text-muted);
            font-size: var(--font-size-sm);
            font-variant-numeric: tabular-nums;

            .log-row-tag {
              flex: none;
              padding: 1px 6px;
              border: 1px solid var(--color-line);
              border-radius: 4px;
              background: var(--color-panel);
              color: var(--color-text-muted);
              font-size: var(--font-size-xs);
            }

            .log-row-time {
              margin-left: auto;
              flex: none;
              color: var(--color-text-soft);
            }
          }

          .log-row-error {
            margin: 0;
            padding-left: 14px;
            overflow: hidden;
            color: var(--color-danger);
            font-size: var(--font-size-sm);
            text-overflow: ellipsis;
            white-space: nowrap;
          }
        }
      }

      .logs-list-empty {
        display: flex;
        min-height: 200px;
        flex: 1;
        flex-direction: column;
        align-items: center;
        justify-content: center;
        gap: 10px;
        padding: 24px;
        color: var(--color-text-muted);
        font-size: var(--font-size-base);
        text-align: center;

        &.is-error {
          color: var(--color-danger);
        }

        .logs-list-empty-title {
          margin: 0;
        }
      }

      .logs-pagination {
        display: flex;
        flex: none;
        align-items: center;
        justify-content: space-between;
        gap: 8px;
        padding: 8px 12px;
        border-top: 1px solid var(--color-line);
        background: var(--color-panel);
        color: var(--color-text-muted);
        font-size: var(--font-size-sm);
        font-variant-numeric: tabular-nums;

        .logs-page-select {
          height: 30px;
          padding: 0 6px;
          border: 1px solid var(--color-line);
          border-radius: 6px;
          background: var(--color-panel);
          color: var(--color-text);
          font-size: var(--font-size-sm);
          cursor: pointer;
        }

        .logs-page-nav {
          display: flex;
          align-items: center;
          gap: 6px;

          .logs-page-btn {
            display: inline-grid;
            width: 26px;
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

          .logs-page-num {
            min-width: 44px;
            text-align: center;
          }
        }
      }
    }

    .logs-resizer {
      position: relative;
      width: 12px;
      flex: none;
      cursor: col-resize;

      &::after {
        content: "";
        position: absolute;
        top: 50%;
        left: 50%;
        width: 3px;
        height: 36px;
        border-radius: 999px;
        background: var(--color-line);
        transform: translate(-50%, -50%);
        transition:
          background-color 0.15s ease,
          height 0.15s ease;
      }

      &:hover::after {
        height: 52px;
        background: var(--color-primary);
      }
    }

    .logs-detail-pane {
      flex: 1;
      min-width: 0;
    }
  }
}

@keyframes logs-spin {
  from {
    transform: rotate(0deg);
  }
  to {
    transform: rotate(360deg);
  }
}
</style>
