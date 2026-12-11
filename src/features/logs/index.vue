<template>
  <section class="logs-view">
    <header class="logs-view-header">
      <div class="logs-view-title">
        <span class="logs-view-mark">{{
          activeTab === "ai" ? "AI 请求追踪" : "应用诊断"
        }}</span>
        <h1 class="logs-view-heading">
          {{ activeTab === "ai" ? "大模型请求日志" : "调试日志" }}
        </h1>
        <p class="logs-view-path">
          {{
            activeTab === "ai"
              ? "完整记录请求原文、协议转换、上游收发和客户端响应，自动保留最近 3 小时。"
              : filePath || "记录调用详情和前后端异常，按日期保存最近 7 天。"
          }}
        </p>
      </div>
      <div v-if="activeTab === 'app'" class="logs-view-actions">
        <button
          class="logs-view-action-button"
          type="button"
          @click="emit('refresh', selectedDate)"
        >
          <RefreshCw :size="15" />
          刷新
        </button>
        <button
          class="logs-view-action-button"
          type="button"
          :disabled="!filteredLogs.length"
          @click="exportLogs"
        >
          <Download :size="15" />
          导出筛选结果
        </button>
        <button
          class="logs-view-action-button"
          type="button"
          @click="emit('clear')"
        >
          清空
        </button>
      </div>
    </header>

    <div class="logs-view-tabs">
      <button
        type="button"
        :class="{ 'is-active': activeTab === 'app' }"
        @click="activeTab = 'app'"
      >
        应用日志
      </button>
      <button
        type="button"
        :class="{ 'is-active': activeTab === 'ai' }"
        @click="openAiLogs"
      >
        大模型请求
        <span>{{ aiLogs.length }}</span>
      </button>
    </div>

    <section v-if="activeTab === 'ai'" class="ai-logs-panel">
      <div class="ai-logs-toolbar">
        <div class="ai-logs-retention">
          <strong>最近 3 小时</strong>
          <span>自动清理超过 3 小时的请求原文和详情</span>
        </div>
        <button
          class="logs-view-action-button"
          type="button"
          :disabled="aiLoading"
          @click="loadAiLogs"
        >
          <RefreshCw :size="15" />
          刷新
        </button>
      </div>

      <div class="ai-logs-filters">
        <input
          v-model="aiKeyword"
          class="logs-view-search"
          type="search"
          aria-label="搜索大模型请求"
          placeholder="搜索模型、服务商、请求 ID 或错误信息"
        />
        <select
          v-model="aiStatusFilter"
          class="logs-view-select"
          aria-label="请求状态"
        >
          <option value="all">全部状态</option>
          <option value="success">成功</option>
          <option value="error">失败</option>
          <option value="pending">进行中</option>
        </select>
        <span>{{ filteredAiLogs.length }} 条请求</span>
      </div>

      <div v-if="aiError" class="ai-logs-message ai-logs-error">
        {{ aiError }}
      </div>
      <div v-else-if="aiLoading && !aiLogs.length" class="ai-logs-message">
        正在读取 AI 请求日志……
      </div>
      <div v-else-if="filteredAiLogs.length" class="ai-logs-list">
        <article
          v-for="item in pagedAiLogs"
          :key="item.id"
          class="ai-log-item"
          :class="{ 'ai-log-item-error': item.ok === false }"
        >
          <div class="ai-log-summary">
            <div class="ai-log-summary-main">
              <div class="ai-log-title-row">
                <strong>{{
                  item.requestedModel || item.physicalModel || "未知模型"
                }}</strong>
                <span class="ai-log-status" :class="formatAiStatusClass(item)">
                  {{ formatAiStatus(item) }}
                </span>
              </div>
              <div class="ai-log-meta">
                <span>{{ item.protocol || "未知协议" }}</span>
                <span>{{ item.providerName || "未知服务商" }}</span>
                <span
                  v-if="
                    item.physicalModel &&
                    item.physicalModel !== item.requestedModel
                  "
                >
                  上游模型：{{ item.physicalModel }}
                </span>
                <span>{{ formatLogTime(item.createdAt) }}</span>
                <span>{{ item.latencyMs ?? "—" }} ms</span>
                <span
                  >客户端 HTTP
                  {{
                    item.clientResponseStatusCode || item.statusCode || "—"
                  }}</span
                >
                <span v-if="item.upstreamStatusCode"
                  >上游 HTTP {{ item.upstreamStatusCode }}</span
                >
                <span
                  >{{ item.inputTokens || 0 }} 输入 /
                  {{ item.outputTokens || 0 }} 输出</span
                >
              </div>
              <p v-if="item.errorMessage" class="ai-log-error-text">
                {{ item.errorMessage }}
              </p>
              <span class="ai-log-id">Trace ID：{{ item.id }}</span>
            </div>
            <button
              class="ai-log-detail-toggle"
              type="button"
              @click="toggleAiLog(item)"
            >
              {{ selectedAiLogId === item.id ? "收起链路" : "查看完整链路" }}
            </button>
          </div>

          <div v-if="selectedAiLogId === item.id" class="ai-log-detail">
            <div v-if="aiDetailLoading" class="ai-logs-message">
              正在读取请求详情……
            </div>
            <template v-else-if="aiLogDetail">
              <div class="ai-log-detail-heading">
                <div>
                  <strong>请求转换链路</strong>
                  <span
                    >{{ aiLogDetail.upstreamMethod || "POST" }}
                    {{
                      aiLogDetail.upstreamUrl ||
                      aiLogDetail.upstreamPath ||
                      "上游地址未记录"
                    }}</span
                  >
                </div>
                <button
                  class="ai-log-detail-toggle"
                  type="button"
                  @click="copyAiLog"
                >
                  <Copy :size="14" />
                  复制完整记录
                </button>
              </div>

              <div v-if="aiLogDetail.stages?.length" class="ai-log-stages">
                <details
                  v-for="(stage, index) in aiLogDetail.stages"
                  :key="`${stage.name}-${index}`"
                  class="ai-log-stage"
                  :open="index === 0"
                >
                  <summary>
                    <span class="ai-log-stage-index">{{ index + 1 }}</span>
                    <strong>{{ stage.label || stage.name }}</strong>
                    <time>{{ formatLogTime(stage.at) }}</time>
                  </summary>
                  <pre>{{ formatLogPayload(stage.data) }}</pre>
                </details>
              </div>

              <div class="ai-log-payloads">
                <template v-for="field in aiDetailFields" :key="field.key">
                  <details
                    v-if="
                      aiLogDetail[field.key] !== undefined &&
                      aiLogDetail[field.key] !== null
                    "
                    class="ai-log-payload"
                    :open="
                      field.key === 'upstreamResponseBody' &&
                      aiLogDetail.ok === false
                    "
                  >
                    <summary>{{ field.label }}</summary>
                    <pre>{{ formatAiField(aiLogDetail[field.key]) }}</pre>
                  </details>
                </template>
              </div>

              <details class="ai-log-full-record">
                <summary>完整记录 JSON</summary>
                <pre>{{ formatLogPayload(aiLogDetail) }}</pre>
              </details>
            </template>
            <div v-else class="ai-logs-message ai-logs-error">
              {{ aiDetailError || "请求详情不可用，可能已超过 3 小时保留期。" }}
            </div>
          </div>
        </article>
      </div>
      <div v-else class="logs-view-empty">
        {{
          aiLoading
            ? "正在读取 AI 请求日志……"
            : "最近 3 小时没有大模型请求记录。"
        }}
      </div>

      <div v-if="filteredAiLogs.length" class="ai-logs-pagination">
        <span
          >{{ (aiPage - 1) * aiPageSize + 1 }}-{{
            Math.min(aiPage * aiPageSize, filteredAiLogs.length)
          }}
          / {{ filteredAiLogs.length }}</span
        >
        <button
          class="logs-view-page-button"
          type="button"
          :disabled="aiPage <= 1"
          @click="aiPage--"
        >
          上一页
        </button>
        <span>{{ aiPage }} / {{ aiPageCount }}</span>
        <button
          class="logs-view-page-button"
          type="button"
          :disabled="aiPage >= aiPageCount"
          @click="aiPage++"
        >
          下一页
        </button>
      </div>
    </section>

    <div v-if="activeTab === 'app'" class="logs-view-filters">
      <label class="logs-view-filter">
        <span class="logs-view-filter-label">日期</span>
        <select
          :value="selectedDate"
          class="logs-view-select"
          aria-label="日期"
          @change="emit('refresh', $event.target.value)"
        >
          <option value="">最近 7 天</option>
          <option v-for="date in dates" :key="date" :value="date">
            {{ date }}
          </option>
        </select>
      </label>
      <label class="logs-view-filter">
        <span class="logs-view-filter-label">分类</span>
        <select
          v-model="scopeFilter"
          class="logs-view-select"
          aria-label="分类"
        >
          <option value="all">全部</option>
          <option v-for="scope in scopeOptions" :key="scope" :value="scope">
            {{ formatLogScope(scope) }}
          </option>
        </select>
      </label>
      <label class="logs-view-filter">
        <span class="logs-view-filter-label">服务</span>
        <select
          v-model="serviceFilter"
          class="logs-view-select"
          aria-label="服务"
        >
          <option value="all">全部</option>
          <option
            v-for="service in serviceOptions"
            :key="service"
            :value="service"
          >
            {{ service }}
          </option>
        </select>
      </label>
      <label class="logs-view-filter">
        <span class="logs-view-filter-label">状态</span>
        <select
          v-model="statusFilter"
          class="logs-view-select"
          aria-label="状态"
        >
          <option value="all">全部</option>
          <option value="success">成功</option>
          <option value="error">失败</option>
          <option value="pending">进行中</option>
        </select>
      </label>
      <span data-emphasis class="logs-view-count"
        >{{ filteredLogs.length }} 条</span
      >
    </div>

    <div v-if="activeTab === 'app'" class="logs-view-query">
      <input
        v-model="keyword"
        class="logs-view-search"
        type="search"
        aria-label="搜索调试日志"
        placeholder="搜索接口、错误、调用编号或参数内容"
      />
      <span class="logs-view-hint">
        {{
          hasMore
            ? "当前仅展示最近 1000 条，可按日期缩小范围；磁盘日志保留 7 天。"
            : "按日期存储，过期日志自动彻底删除。"
        }}
      </span>
    </div>

    <div
      v-if="activeTab === 'app' && filteredLogs.length"
      class="logs-view-list"
    >
      <article
        v-for="item in pagedLogs"
        :key="item.id"
        :class="[
          'logs-view-item',
          { 'logs-view-item-error': item.status === 'error' }
        ]"
      >
        <div class="logs-view-item-head">
          <span data-emphasis class="logs-view-item-title">{{
            formatLogTitle(item)
          }}</span>
          <div class="logs-view-item-actions">
            <span class="logs-view-item-status">{{
              formatLogStatus(item.status)
            }}</span>
            <button
              class="logs-view-copy"
              type="button"
              aria-label="复制日志详情"
              @click="copyLog(item)"
            >
              <Copy :size="14" />
              复制
            </button>
          </div>
        </div>
        <p v-if="item.message" class="logs-view-item-message">
          {{ item.message }}
        </p>
        <div class="logs-view-meta">
          <span class="logs-view-meta-item">{{
            formatLogTime(item.createdAt)
          }}</span>
          <span class="logs-view-meta-item">{{
            formatLogScope(item.scope)
          }}</span>
          <span class="logs-view-meta-item">{{
            item.service || "未知服务"
          }}</span>
          <span class="logs-view-meta-item">{{
            item.method || item.channel
          }}</span>
          <span class="logs-view-meta-item">{{ item.action }}</span>
          <span class="logs-view-meta-item">{{ item.durationMs || 0 }}ms</span>
          <span class="logs-view-meta-item">{{ item.traceId }}</span>
          <span v-if="item.context?.window" class="logs-view-meta-item"
            >窗口：{{ item.context.window }}</span
          >
          <span v-if="item.context?.view" class="logs-view-meta-item"
            >页面：{{ item.context.view }}</span
          >
        </div>
        <details class="logs-view-details" :open="item.status === 'error'">
          <summary class="logs-view-detail-summary">
            参数、结果、错误与运行环境
          </summary>
          <template v-for="field in detailFields" :key="field.key">
            <template
              v-if="item[field.key] !== undefined && item[field.key] !== null"
            >
              <p class="logs-view-detail-label">{{ field.label }}</p>
              <pre class="logs-view-payload">{{
                formatLogPayload(item[field.key])
              }}</pre>
            </template>
          </template>
        </details>
      </article>
    </div>

    <div
      v-if="activeTab === 'app' && filteredLogs.length"
      class="logs-view-pagination"
    >
      <span class="logs-view-page-range">
        {{ pageStart }}-{{ pageEnd }} / {{ filteredLogs.length }}
      </span>
      <select v-model.number="pageSize" class="logs-view-page-select">
        <option :value="20">20 条/页</option>
        <option :value="50">50 条/页</option>
        <option :value="100">100 条/页</option>
      </select>
      <button
        class="logs-view-page-button"
        type="button"
        :disabled="currentPage <= 1"
        @click="goPage(currentPage - 1)"
      >
        上一页
      </button>
      <span data-emphasis class="logs-view-page-current">
        {{ currentPage }} / {{ pageCount }}
      </span>
      <button
        class="logs-view-page-button"
        type="button"
        :disabled="currentPage >= pageCount"
        @click="goPage(currentPage + 1)"
      >
        下一页
      </button>
    </div>

    <div
      v-if="activeTab === 'app' && !filteredLogs.length"
      class="logs-view-empty"
    >
      暂无调用日志。
    </div>
  </section>
</template>

<script setup>
import { computed, ref, watch } from "vue"
import { Copy, Download, RefreshCw } from "lucide-vue-next"
import { createMessage } from "@/utils/message"
import { multiProtocolGatewayApi } from "@/api/modules/multi-protocol-gateway"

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

const activeTab = ref("app")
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

const filteredAiLogs = computed(() => {
  const keyword = aiKeyword.value.trim().toLowerCase()
  return aiLogs.value.filter((item) => {
    const status =
      item.ok === true ? "success" : item.ok === false ? "error" : "pending"
    return (
      (aiStatusFilter.value === "all" || aiStatusFilter.value === status) &&
      (!keyword || JSON.stringify(item).toLowerCase().includes(keyword))
    )
  })
})

const aiPageCount = computed(() =>
  Math.max(1, Math.ceil(filteredAiLogs.value.length / aiPageSize))
)

const pagedAiLogs = computed(() => {
  const page = Math.min(aiPage.value, aiPageCount.value)
  const start = (page - 1) * aiPageSize
  return filteredAiLogs.value.slice(start, start + aiPageSize)
})

watch([aiKeyword, aiStatusFilter, aiLogs], () => {
  aiPage.value = 1
})

const scopeFilter = ref("all")
const serviceFilter = ref("all")
const statusFilter = ref("all")
const page = ref(1)
const pageSize = ref(20)
const keyword = ref("")
const detailFields = [
  { key: "payload", label: "请求参数" },
  { key: "result", label: "返回结果（过大内容会注明截断）" },
  { key: "error", label: "错误详情" },
  { key: "context", label: "调用来源与运行环境" }
]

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

const filteredLogs = computed(() =>
  callLogs.value.filter((item) => {
    const scope = item.scope || "backend"
    const service = item.service || "未知服务"

    return (
      (scopeFilter.value === "all" || scopeFilter.value === scope) &&
      (serviceFilter.value === "all" || serviceFilter.value === service) &&
      (statusFilter.value === "all" || statusFilter.value === item.status) &&
      (!keyword.value.trim() ||
        JSON.stringify(item)
          .toLowerCase()
          .includes(keyword.value.trim().toLowerCase()))
    )
  })
)

const pageCount = computed(() =>
  Math.max(1, Math.ceil(filteredLogs.value.length / pageSize.value))
)

const currentPage = computed(() => Math.min(page.value, pageCount.value))

const pageStart = computed(() => {
  if (!filteredLogs.value.length) {
    return 0
  }

  return (currentPage.value - 1) * pageSize.value + 1
})

const pageEnd = computed(() =>
  Math.min(currentPage.value * pageSize.value, filteredLogs.value.length)
)

const pagedLogs = computed(() =>
  filteredLogs.value.slice(pageStart.value - 1, pageEnd.value)
)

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
  }
)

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

function formatLogPayload(value) {
  return JSON.stringify(value, null, 2)
}

function formatLogScope(value) {
  if (value === "backend") {
    return "后端"
  }

  if (value === "renderer") {
    return "渲染进程"
  }

  return value || "未知"
}

function formatLogStatus(value) {
  if (value === "success") {
    return "成功"
  }

  if (value === "error") {
    return "失败"
  }

  if (value === "pending") {
    return "进行中"
  }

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
  } catch (error) {
    if (request !== aiLoadRequest) return
    aiError.value = error?.message || "读取 AI 请求日志失败"
  } finally {
    if (request === aiLoadRequest) aiLoading.value = false
  }
}

function openAiLogs() {
  activeTab.value = "ai"
  loadAiLogs()
}

async function toggleAiLog(item) {
  if (selectedAiLogId.value === item.id) {
    selectedAiLogId.value = ""
    aiLogDetail.value = null
    aiDetailError.value = ""
    return
  }
  selectedAiLogId.value = item.id
  aiLogDetail.value = null
  aiDetailError.value = ""
  aiDetailLoading.value = true
  try {
    aiLogDetail.value = await multiProtocolGatewayApi.getLogDetail({
      logId: item.id
    })
  } catch (error) {
    aiDetailError.value = error?.message || "读取请求详情失败"
  } finally {
    aiDetailLoading.value = false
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

function formatAiField(value) {
  return typeof value === "string" ? value : formatLogPayload(value)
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
  gap: 14px;
  overflow: hidden;

  .logs-view-header {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: space-between;
    gap: 18px;
    padding: 12px;
    border: 1px solid var(--color-line);
    border-radius: 8px;
    background: var(--color-panel);

    .logs-view-title {
      display: flex;
      min-width: 0;
      flex-direction: column;
      gap: 4px;

      .logs-view-mark {
        color: var(--color-text-soft);
        font-size: var(--font-size-xs);
        letter-spacing: 0.14em;
      }

      .logs-view-heading {
        margin: 0;
        color: var(--color-primary);
        font-size: var(--font-size-xl);
      }

      .logs-view-path {
        margin: 0;
        color: var(--color-text-muted);
        font-size: var(--font-size-base);
      }
    }

    .logs-view-actions {
      display: flex;
      gap: 8px;

      .logs-view-action-button {
        display: inline-flex;
        height: 36px;
        align-items: center;
        gap: 6px;
        padding: 0 12px;
        border: 1px solid var(--color-line);
        border-radius: 8px;
        background: var(--color-panel-soft);
        color: var(--color-primary);
        cursor: pointer;

        &:disabled {
          cursor: not-allowed;
          opacity: 0.5;
        }
      }
    }
  }

  .logs-view-filters {
    display: flex;
    flex: none;
    align-items: end;
    gap: 10px;
    padding: 14px;
    border: 1px solid var(--color-line);
    border-radius: 8px;
    background: var(--color-panel);

    .logs-view-filter {
      display: flex;
      flex-direction: column;
      gap: 6px;

      .logs-view-filter-label {
        color: var(--color-text-muted);
        font-size: var(--font-size-sm);
      }

      .logs-view-select {
        width: 140px;
        height: 34px;
        padding: 0 10px;
        border: 1px solid var(--color-line);
        border-radius: 8px;
        background: var(--color-panel-soft);
        color: var(--color-primary);
      }
    }

    .logs-view-count {
      margin-left: auto;
      color: var(--color-text-muted);
      font-size: var(--font-size-base);
    }
  }

  .logs-view-query {
    display: flex;
    flex: none;
    align-items: center;
    gap: 12px;

    .logs-view-search {
      min-width: 0;
      height: 34px;
      flex: 1;
      padding: 0 10px;
      border: 1px solid var(--color-line);
      border-radius: 8px;
      background: var(--color-panel);
      color: var(--color-primary);
    }

    .logs-view-hint {
      max-width: 360px;
      color: var(--color-text-muted);
      font-size: var(--font-size-xs);
    }
  }

  .logs-view-list {
    display: flex;
    flex: 1;
    min-height: 0;
    flex-direction: column;
    gap: 10px;
    overflow: auto;
    padding-right: 4px;

    .logs-view-item {
      padding: 14px;
      border: 1px solid var(--color-line);
      border-radius: 8px;
      background: var(--color-panel);

      .logs-view-item-head,
      .logs-view-meta {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 12px;
      }

      .logs-view-item-title {
        color: var(--color-primary);
        font-size: var(--font-size-lg);
      }

      .logs-view-item-status {
        color: var(--color-text-muted);
        font-size: var(--font-size-sm);
      }

      .logs-view-item-actions {
        display: flex;
        align-items: center;
        gap: 12px;

        .logs-view-copy {
          display: inline-flex;
          align-items: center;
          gap: 5px;
          padding: 4px 8px;
          border: 1px solid var(--color-line);
          border-radius: 6px;
          background: var(--color-panel-soft);
          color: var(--color-primary);
          cursor: pointer;
        }
      }

      .logs-view-item-message {
        margin: 8px 0 0;
        color: var(--color-danger);
        font-size: var(--font-size-base);
      }

      .logs-view-meta {
        justify-content: flex-start;
        flex-wrap: wrap;
        margin-top: 8px;

        .logs-view-meta-item {
          color: var(--color-text-soft);
          font-size: var(--font-size-sm);
        }
      }

      .logs-view-details {
        margin-top: 10px;

        .logs-view-detail-summary {
          color: var(--color-primary);
          cursor: pointer;
          font-size: var(--font-size-sm);
        }

        .logs-view-detail-label {
          margin: 12px 0 4px;
          color: var(--color-text-muted);
          font-size: var(--font-size-sm);
        }

        .logs-view-payload {
          overflow: auto;
          max-height: 260px;
          margin: 0;
          padding: 10px;
          border-radius: 8px;
          background: var(--color-panel-soft);
          color: var(--color-text-muted);
          font-size: var(--font-size-sm);
          line-height: 1.55;
        }
      }
    }

    .logs-view-item-error {
      border-color: var(--color-danger-line);
      background: var(--color-danger-soft);
    }
  }

  .logs-view-pagination {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: flex-end;
    gap: 10px;
    padding: 12px 14px;
    border: 1px solid var(--color-line);
    border-radius: 8px;
    background: var(--color-panel);
    color: var(--color-text-muted);
    font-size: var(--font-size-base);

    .logs-view-page-select,
    .logs-view-page-button {
      height: 32px;
      padding: 0 10px;
      border: 1px solid var(--color-line);
      border-radius: 8px;
      background: var(--color-panel-soft);
      color: var(--color-primary);
      cursor: pointer;
    }

    .logs-view-page-button {
      &:disabled {
        cursor: not-allowed;
        opacity: 0.48;
      }
    }
  }

  .logs-view-empty {
    display: flex;
    min-height: 300px;
    align-items: center;
    justify-content: center;
    border: 1px dashed var(--color-line-strong);
    border-radius: 8px;
    background: var(--color-panel);
    color: var(--color-text-muted);
  }
}

.logs-view-tabs {
  display: flex;
  flex: none;
  gap: 6px;
  padding: 4px;
  border: 1px solid var(--color-line);
  border-radius: 8px;
  background: var(--color-panel);

  button {
    display: inline-flex;
    min-height: 34px;
    align-items: center;
    gap: 8px;
    padding: 0 12px;
    border: 1px solid transparent;
    border-radius: 6px;
    background: transparent;
    color: var(--color-text-muted);
    cursor: pointer;

    span {
      color: var(--color-text-soft);
      font-size: var(--font-size-xs);
    }

    &.is-active {
      border-color: var(--color-line);
      background: var(--color-panel-soft);
      color: var(--color-primary);
    }
  }
}

.ai-logs-panel {
  display: flex;
  min-height: 0;
  flex: 1;
  flex-direction: column;
  gap: 10px;
  overflow: hidden;
}

.ai-logs-toolbar,
.ai-logs-filters,
.ai-log-summary,
.ai-log-detail-heading {
  display: flex;
  flex: none;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
}

.ai-logs-toolbar,
.ai-logs-filters {
  padding: 10px 12px;
  border: 1px solid var(--color-line);
  border-radius: 8px;
  background: var(--color-panel);
}

.ai-logs-retention {
  display: flex;
  min-width: 0;
  flex-direction: column;
  gap: 3px;

  strong {
    color: var(--color-primary);
    font-size: var(--font-size-base);
  }

  span {
    color: var(--color-text-muted);
    font-size: var(--font-size-xs);
  }
}

.ai-logs-toolbar .logs-view-action-button,
.ai-log-detail-toggle {
  display: inline-flex;
  min-height: 32px;
  flex: none;
  align-items: center;
  justify-content: center;
  gap: 6px;
  padding: 0 10px;
  border: 1px solid var(--color-line);
  border-radius: 6px;
  background: var(--color-panel-soft);
  color: var(--color-primary);
  cursor: pointer;

  &:disabled {
    cursor: not-allowed;
    opacity: 0.5;
  }
}

.ai-logs-filters {
  justify-content: flex-start;

  .logs-view-search {
    min-width: 0;
    height: 34px;
    flex: 1;
    padding: 0 10px;
    border: 1px solid var(--color-line);
    border-radius: 6px;
    background: var(--color-panel-soft);
    color: var(--color-primary);
  }

  .logs-view-select {
    height: 34px;
    padding: 0 10px;
    border: 1px solid var(--color-line);
    border-radius: 6px;
    background: var(--color-panel-soft);
    color: var(--color-primary);
  }

  > span {
    flex: none;
    color: var(--color-text-muted);
    font-size: var(--font-size-sm);
  }
}

.ai-logs-list {
  display: flex;
  min-height: 0;
  flex: 1;
  flex-direction: column;
  gap: 8px;
  overflow: auto;
  padding-right: 4px;
}

.ai-log-item {
  flex: none;
  overflow: hidden;
  border: 1px solid var(--color-line);
  border-radius: 8px;
  background: var(--color-panel);
}

.ai-log-item-error {
  border-color: var(--color-danger-line);
}

.ai-log-summary {
  align-items: flex-start;
  padding: 12px;
}

.ai-log-summary-main {
  display: flex;
  min-width: 0;
  flex: 1;
  flex-direction: column;
  gap: 7px;
}

.ai-log-title-row {
  display: flex;
  align-items: center;
  gap: 10px;
  color: var(--color-primary);
  font-size: var(--font-size-base);
}

.ai-log-status {
  font-size: var(--font-size-xs);

  &.is-success {
    color: var(--color-success, var(--color-text-muted));
  }

  &.is-error {
    color: var(--color-danger);
  }

  &.is-pending {
    color: var(--color-text-muted);
  }
}

.ai-log-meta {
  display: flex;
  flex-wrap: wrap;
  gap: 6px 14px;
  color: var(--color-text-muted);
  font-size: var(--font-size-xs);
}

.ai-log-error-text {
  margin: 0;
  color: var(--color-danger);
  font-size: var(--font-size-sm);
}

.ai-log-id {
  overflow-wrap: anywhere;
  color: var(--color-text-soft);
  font-size: var(--font-size-xs);
}

.ai-log-detail {
  display: flex;
  flex-direction: column;
  gap: 10px;
  padding: 12px;
  border-top: 1px solid var(--color-line);
  background: var(--color-panel-soft);
}

.ai-log-detail-heading {
  align-items: flex-start;

  > div {
    display: flex;
    min-width: 0;
    flex-direction: column;
    gap: 4px;

    strong {
      color: var(--color-primary);
      font-size: var(--font-size-base);
    }

    span {
      overflow-wrap: anywhere;
      color: var(--color-text-muted);
      font-size: var(--font-size-xs);
    }
  }
}

.ai-log-stages {
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.ai-log-stage,
.ai-log-payload,
.ai-log-full-record {
  min-width: 0;
  border: 1px solid var(--color-line);
  border-radius: 6px;
  background: var(--color-panel);
}

.ai-log-stage > summary,
.ai-log-payload > summary,
.ai-log-full-record > summary {
  display: flex;
  min-height: 36px;
  align-items: center;
  gap: 10px;
  padding: 7px 10px;
  color: var(--color-primary);
  cursor: pointer;
  font-size: var(--font-size-sm);
  list-style-position: inside;
}

.ai-log-stage > summary time {
  margin-left: auto;
  color: var(--color-text-soft);
  font-size: var(--font-size-xs);
}

.ai-log-stage-index {
  display: inline-flex;
  width: 20px;
  height: 20px;
  flex: none;
  align-items: center;
  justify-content: center;
  border-radius: 50%;
  background: var(--color-panel-soft);
  color: var(--color-text-muted);
  font-size: var(--font-size-xs);
}

.ai-log-stage pre,
.ai-log-payload pre,
.ai-log-full-record pre {
  max-height: 420px;
  overflow: auto;
  margin: 0;
  padding: 10px;
  border-top: 1px solid var(--color-line);
  color: var(--color-text-muted);
  font-size: var(--font-size-xs);
  line-height: 1.55;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}

.ai-log-payloads {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 8px;
}

.ai-logs-message {
  padding: 18px;
  border: 1px solid var(--color-line);
  border-radius: 8px;
  background: var(--color-panel);
  color: var(--color-text-muted);
  text-align: center;
}

.ai-logs-error {
  color: var(--color-danger);
}

.ai-logs-pagination {
  display: flex;
  flex: none;
  align-items: center;
  justify-content: flex-end;
  gap: 12px;
  padding: 8px 12px;
  border: 1px solid var(--color-line);
  border-radius: 8px;
  background: var(--color-panel);
  color: var(--color-text-muted);
  font-size: var(--font-size-sm);
}

@media (max-width: 760px) {
  .ai-log-summary {
    flex-direction: column;
  }

  .ai-log-detail-toggle {
    align-self: flex-start;
  }

  .ai-log-payloads {
    grid-template-columns: minmax(0, 1fr);
  }

  .ai-logs-filters {
    flex-wrap: wrap;

    .logs-view-search {
      flex-basis: 100%;
    }
  }
}
</style>
