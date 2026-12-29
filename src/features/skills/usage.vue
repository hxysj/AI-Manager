<template>
  <section class="skill-usage-view">
    <header class="skill-usage-toolbar">
      <div class="skill-usage-title-row">
        <span class="skill-usage-title">Skill 使用分析</span>
        <span class="skill-usage-count-pill">
          {{ formatNumber(summary.usedSkillCount) }} /
          {{ formatNumber(summary.skillCount) }} 已用
        </span>
        <span v-if="focusedSkill" class="skill-usage-focus-pill">
          <span class="skill-usage-focus-text">{{ focusedSkill }}</span>
          <button
            class="skill-usage-focus-clear"
            type="button"
            aria-label="取消聚焦"
            @click="focusedSkill = ''"
          >
            <X :size="12" />
          </button>
        </span>
      </div>

      <div class="skill-usage-actions">
        <button class="skill-usage-btn" type="button" @click="$emit('back')">
          <ArrowLeft :size="15" />
          <span class="skill-usage-btn-label">返回</span>
        </button>
        <button
          class="skill-usage-btn is-primary"
          type="button"
          :disabled="pending"
          @click="loadStats"
        >
          <RefreshCw :size="15" :class="{ 'is-spinning': pending }" />
          <span class="skill-usage-btn-label">
            {{ pending ? "分析中…" : "刷新" }}
          </span>
        </button>
      </div>
    </header>

    <section class="skill-usage-filters">
      <div class="skill-usage-filter-top">
        <label class="skill-usage-search">
          <Search :size="15" class="skill-usage-search-icon" />
          <input
            v-model.trim="searchQuery"
            class="skill-usage-search-input"
            type="text"
            placeholder="搜索 Skill、模型或来源…"
            aria-label="搜索 Skill"
          />
          <button
            v-if="searchQuery"
            class="skill-usage-search-clear"
            type="button"
            aria-label="清除搜索"
            @click="searchQuery = ''"
          >
            <X :size="13" />
          </button>
        </label>

        <div class="skill-usage-date-wrap">
          <el-date-picker
            v-model="dateTimeRange"
            type="datetimerange"
            :shortcuts="dateTimeShortcuts"
            :default-time="defaultDateTimeRange"
            clearable
            end-placeholder="结束时间"
            range-separator="至"
            start-placeholder="开始时间"
          />
        </div>

        <button
          v-if="hasActiveFilters"
          class="skill-usage-btn"
          type="button"
          @click="resetFilters"
        >
          <span class="skill-usage-btn-label">重置</span>
        </button>
      </div>

      <div class="skill-usage-filter-bottom">
        <div
          class="skill-usage-cli-pills"
          role="group"
          aria-label="CLI 来源筛选"
        >
          <button
            class="skill-usage-pill"
            :class="{ 'is-active': cliFilter === 'all' }"
            type="button"
            @click="cliFilter = 'all'"
          >
            <span class="skill-usage-pill-label">全部</span>
          </button>
          <button
            v-for="item in cliOptions"
            :key="item.id"
            class="skill-usage-pill"
            :class="{ 'is-active': cliFilter === item.id }"
            type="button"
            @click="cliFilter = item.id"
          >
            <AiIcon
              v-if="cliIconMap[item.id]"
              class="skill-usage-pill-icon"
              :name="cliIconMap[item.id]"
              alt=""
            />
            <span class="skill-usage-pill-label">{{ item.name }}</span>
          </button>
        </div>
      </div>
    </section>

    <div class="skill-usage-body-shell">
      <div v-if="pending && !rows.length" class="skill-usage-loading">
        <RefreshCw class="is-spinning" :size="20" />
        <span class="skill-usage-loading-text">正在分析 Skill 调用记录…</span>
      </div>

      <div class="skill-usage-body">
        <section class="skill-usage-metrics">
          <article class="skill-usage-metric">
            <span class="skill-usage-metric-label">已使用 Skill</span>
            <span class="skill-usage-metric-value">
              {{ formatNumber(summary.usedSkillCount) }}
            </span>
            <span class="skill-usage-metric-sub">
              / {{ formatNumber(summary.skillCount) }}
            </span>
          </article>
          <article class="skill-usage-metric">
            <span class="skill-usage-metric-label">调用次数</span>
            <span class="skill-usage-metric-value">
              {{ formatNumber(summary.usageCount) }}
            </span>
            <span class="skill-usage-metric-sub">
              {{ formatNumber(summary.requestCount) }} 次关联请求
            </span>
          </article>
          <article class="skill-usage-metric">
            <span class="skill-usage-metric-label">Token 消耗</span>
            <span class="skill-usage-metric-value">
              <TokenCount :value="summary.actualTokens" />
            </span>
            <span
              v-if="summary.totalCostUsd > 0"
              class="skill-usage-metric-sub"
            >
              {{ formatCost(summary.totalCostUsd) }}
            </span>
          </article>
          <article class="skill-usage-metric">
            <span class="skill-usage-metric-label">最近使用</span>
            <span class="skill-usage-metric-value">
              {{ formatDate(summary.lastUsedAt) }}
            </span>
          </article>
        </section>

        <section class="skill-usage-chart-grid">
          <section class="skill-usage-chart-panel">
            <div class="skill-usage-section-header">
              <span class="skill-usage-section-title">调用趋势</span>
              <div class="skill-usage-granularity" role="group">
                <button
                  v-for="opt in granularityOptions"
                  :key="opt.id"
                  class="skill-usage-granularity-btn"
                  type="button"
                  :class="{ 'is-active': trendMode === opt.id }"
                  @click="setTrendMode(opt.id)"
                >
                  {{ opt.label }}
                </button>
              </div>
            </div>
            <div
              v-show="skillTrendSeries.length"
              ref="trendChartRef"
              class="skill-usage-chart"
              @wheel="handleTrendWheel"
            ></div>
            <div
              v-if="!skillTrendSeries.length"
              class="skill-usage-chart-empty"
            >
              当前时间范围内暂无调用趋势
            </div>
          </section>

          <section class="skill-usage-chart-panel">
            <div class="skill-usage-section-header">
              <span class="skill-usage-section-title">调用占比</span>
              <span class="skill-usage-section-count">
                {{ skillPieStats.length }} 项
              </span>
            </div>
            <div
              v-show="skillPieStats.length"
              ref="skillPieRef"
              class="skill-usage-chart"
            ></div>
            <div v-if="!skillPieStats.length" class="skill-usage-chart-empty">
              当前时间范围内暂无调用占比
            </div>
          </section>
        </section>

        <section class="skill-usage-table-shell">
          <div class="skill-usage-table-bar">
            <span class="skill-usage-table-title">Skill 明细</span>
            <div class="skill-usage-table-controls">
              <button
                class="skill-usage-toggle"
                :class="{ 'is-active': onlyUsed }"
                type="button"
                :aria-pressed="onlyUsed"
                @click="onlyUsed = !onlyUsed"
              >
                仅看已使用
              </button>
              <select
                v-model="sortKey"
                class="skill-usage-sort-select"
                aria-label="排序方式"
              >
                <option value="tokens">按 Token</option>
                <option value="usage">按调用次数</option>
                <option value="recent">按最近使用</option>
                <option value="name">按名称</option>
              </select>
              <span class="skill-usage-table-count">
                {{ filteredSkills.length }} / {{ rows.length }}
              </span>
            </div>
          </div>

          <div v-if="filteredSkills.length" class="skill-usage-table">
            <div class="skill-usage-table-head">
              <button
                type="button"
                class="skill-usage-sort-head"
                :class="{ 'is-active': sortKey === 'name' }"
                @click="toggleSort('name')"
              >
                Skill
              </button>
              <span class="skill-usage-head-label">CLI</span>
              <button
                type="button"
                class="skill-usage-sort-head is-right"
                :class="{ 'is-active': sortKey === 'usage' }"
                @click="toggleSort('usage')"
              >
                调用
              </button>
              <button
                type="button"
                class="skill-usage-sort-head is-right"
                :class="{ 'is-active': sortKey === 'tokens' }"
                @click="toggleSort('tokens')"
              >
                Token
              </button>
              <span class="skill-usage-head-label">模型</span>
              <button
                type="button"
                class="skill-usage-sort-head is-right"
                :class="{ 'is-active': sortKey === 'recent' }"
                @click="toggleSort('recent')"
              >
                最近使用
              </button>
            </div>

            <article
              v-for="item in filteredSkills"
              :key="item.name"
              class="skill-usage-table-row"
              :class="{ 'is-focused': focusedSkill === item.name }"
              @click="toggleFocusSkill(item.name)"
            >
              <div class="skill-usage-name-cell">
                <span class="skill-usage-skill-name" :title="item.name">
                  {{ item.name }}
                </span>
                <span
                  v-if="item.description || item.sourcePaths?.[0]"
                  class="skill-usage-skill-desc"
                  :title="item.sourcePaths?.join('\n') || item.description"
                >
                  {{ item.description || item.sourcePaths[0] }}
                </span>
              </div>

              <div class="skill-usage-cli-cell">
                <span
                  v-for="cli in compactCliTypes(item.cliTypes)"
                  :key="cli.id"
                  class="skill-usage-cli-chip"
                  :title="cli.name"
                >
                  <AiIcon
                    v-if="cliIconMap[cli.id]"
                    class="skill-usage-cli-chip-icon"
                    :name="cliIconMap[cli.id]"
                    alt=""
                  />
                  <span class="skill-usage-cli-chip-name">
                    {{ shortCliName(cli) }}
                  </span>
                </span>
                <span v-if="!item.cliTypes?.length" class="skill-usage-muted">
                  —
                </span>
              </div>

              <span class="skill-usage-num-cell">
                {{ formatNumber(item.usageCount) }}
              </span>

              <div
                class="skill-usage-token-cell"
                :title="formatNumber(item.actualTokens)"
              >
                <span class="skill-usage-token-primary">
                  {{ formatCompactNumber(item.actualTokens) }}
                </span>
                <span
                  v-if="item.actualTokens > 0"
                  class="skill-usage-token-sub"
                >
                  {{ formatNumber(item.actualTokens) }}
                </span>
                <span v-if="item.totalCostUsd > 0" class="skill-usage-cost">
                  {{ formatCost(item.totalCostUsd) }}
                </span>
              </div>

              <div
                class="skill-usage-model-cell"
                :title="formatModelTitle(item.models)"
              >
                <span v-if="item.models?.length" class="skill-usage-model-name">
                  {{ item.models[0].model || "未识别" }}
                </span>
                <span
                  v-if="(item.models?.length || 0) > 1"
                  class="skill-usage-more-badge"
                >
                  +{{ item.models.length - 1 }}
                </span>
                <span v-if="!item.models?.length" class="skill-usage-muted">
                  —
                </span>
              </div>

              <span class="skill-usage-time-cell">
                {{ formatDate(item.lastUsedAt) }}
              </span>
            </article>
          </div>

          <div v-else class="skill-usage-empty">
            <span class="skill-usage-empty-text">
              {{
                onlyUsed ? "当前条件下没有已使用的 Skill" : "暂无匹配的 Skill"
              }}
            </span>
            <button
              v-if="onlyUsed && rows.length"
              class="skill-usage-btn"
              type="button"
              @click="onlyUsed = false"
            >
              <span class="skill-usage-btn-label">显示全部 Skill</span>
            </button>
          </div>
        </section>
      </div>
    </div>
  </section>
</template>

<script setup>
import { LineChart, PieChart as EchartsPieChart } from "echarts/charts"
import {
  GridComponent,
  LegendComponent,
  TooltipComponent
} from "echarts/components"
import * as echarts from "echarts/core"
import { CanvasRenderer } from "echarts/renderers"
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue"
import { ArrowLeft, RefreshCw, Search, X } from "lucide-vue-next"
import { usageApi } from "@/api"
import AiIcon from "@/components/AiIcon.vue"
import TokenCount from "@/components/TokenCount.vue"
import { formatTokenCount } from "@/utils/formatters"
import { createMessage } from "@/utils/message"
import { getFontSize } from "@/utils/typography"

echarts.use([
  LineChart,
  EchartsPieChart,
  GridComponent,
  LegendComponent,
  TooltipComponent,
  CanvasRenderer
])

defineEmits(["back"])

const cliIconMap = {
  claude: "claude.svg",
  "claude-desktop": "claude.svg",
  codex: "codex.svg",
  workbuddy: "codebuddy.svg",
  "workbuddy-ai": "codebuddy.svg",
  antigravity: "antigravity.svg",
  "antigravity-cli": "antigravity.svg"
}

const granularityOptions = [
  { id: "hour", label: "时" },
  { id: "day", label: "天" }
]

const pending = ref(false)
let statsLoadRunning = false
let statsLoadQueued = false
const stats = ref({
  summary: {},
  skills: [],
  trends: [],
  filters: { clis: [] },
  diagnostics: []
})
const searchQuery = ref("")
const cliFilter = ref("all")
const onlyUsed = ref(true)
const sortKey = ref("tokens")
const sortAsc = ref(false)
const focusedSkill = ref("")
const trendModeOverride = ref("")
const trendChartRef = ref(null)
const skillPieRef = ref(null)
let trendChart = null
let skillPie = null
let resizeObserver = null
const trendModeLevels = ["day", "hour", "minute"]
const dateTimeRange = ref(createPresetDateTimeRange("week"))
const defaultDateTimeRange = [
  new Date(2000, 0, 1, 0, 0, 0),
  new Date(2000, 0, 1, 23, 59, 59)
]
const dateTimeShortcuts = [
  { text: "当天", value: () => createPresetDateTimeRange("today") },
  { text: "最近一周", value: () => createPresetDateTimeRange("week") },
  { text: "最近一个月", value: () => createPresetDateTimeRange("month") },
  {
    text: "全部时间",
    value: null,
    onClick: () => (dateTimeRange.value = [])
  }
]

const rows = computed(() => stats.value.skills || [])
const summary = computed(() => stats.value.summary || {})
const trendStats = computed(() => stats.value.trends || [])
const cliOptions = computed(() => stats.value.filters?.clis || [])

const hasActiveFilters = computed(
  () =>
    Boolean(searchQuery.value) ||
    cliFilter.value !== "all" ||
    Boolean(focusedSkill.value)
)

// 过滤与排序 Skill 明细列表
const filteredSkills = computed(() => {
  const keyword = searchQuery.value.toLowerCase()
  const list = rows.value.filter((item) => {
    if (onlyUsed.value && !(item.usageCount > 0)) return false
    if (!keyword) return true
    const source = [
      item.name,
      item.description,
      (item.cliTypes || []).map((c) => c.name || c.id).join(" "),
      formatModelTitle(item.models),
      (item.providers || []).map((p) => p.providerName).join(" ")
    ]
      .join(" ")
      .toLowerCase()
    return source.includes(keyword)
  })

  const dir = sortAsc.value ? 1 : -1
  return [...list].sort((a, b) => {
    if (sortKey.value === "usage") {
      return (
        ((a.usageCount || 0) - (b.usageCount || 0)) * dir ||
        a.name.localeCompare(b.name)
      )
    }
    if (sortKey.value === "recent") {
      return (
        ((a.lastUsedAt || 0) - (b.lastUsedAt || 0)) * dir ||
        a.name.localeCompare(b.name)
      )
    }
    if (sortKey.value === "name") {
      return a.name.localeCompare(b.name) * (sortAsc.value ? -1 : 1)
    }
    return (
      ((a.actualTokens || 0) - (b.actualTokens || 0)) * dir ||
      a.name.localeCompare(b.name)
    )
  })
})

const skillPieStats = computed(() =>
  filteredSkills.value
    .filter((item) => item.usageCount > 0)
    .map((item) => ({ name: item.name, value: item.usageCount }))
)

// 聚焦某个 Skill 时仅绘制该项趋势，默认展示前 8 项
const skillTrendNames = computed(() => {
  const available = Array.from(
    new Set(
      trendStats.value.flatMap((item) =>
        (item.skills || []).map((skill) => skill.skillName)
      )
    )
  ).filter((name) => filteredSkills.value.some((item) => item.name === name))
  if (focusedSkill.value && available.includes(focusedSkill.value)) {
    return [focusedSkill.value]
  }
  return available.slice(0, 8)
})

const skillTrendSeries = computed(() =>
  skillTrendNames.value.map((name) => ({
    name,
    type: "line",
    smooth: true,
    symbolSize: 5,
    data: trendStats.value.map((item) => {
      const skill = (item.skills || []).find((s) => s.skillName === name)
      return skill?.usageCount || 0
    })
  }))
)

const trendMode = computed(() => {
  if (trendModeOverride.value) return trendModeOverride.value
  const [start, end] = dateTimeRange.value || []
  return start && end && start.toDateString() === end.toDateString()
    ? "hour"
    : "day"
})

onMounted(() => {
  loadStats()
  resizeObserver = new ResizeObserver(() => resizeCharts())
  if (trendChartRef.value) resizeObserver.observe(trendChartRef.value)
  if (skillPieRef.value) resizeObserver.observe(skillPieRef.value)
  window.addEventListener("resize", resizeCharts)
})

onBeforeUnmount(() => {
  window.removeEventListener("resize", resizeCharts)
  resizeObserver?.disconnect()
  trendChart?.dispose()
  skillPie?.dispose()
})

watch([dateTimeRange, cliFilter], () => {
  loadStats()
})

watch([searchQuery, onlyUsed, focusedSkill, sortKey, sortAsc], async () => {
  await nextTick()
  renderCharts()
})

// 生成预设时间范围
function createPresetDateTimeRange(type) {
  if (type === "all") return []
  const end = new Date()
  const start = new Date()
  if (type === "today") start.setHours(0, 0, 0, 0)
  else if (type === "week") start.setDate(start.getDate() - 7)
  else start.setMonth(start.getMonth() - 1)
  return [start, end]
}

function createPayload() {
  const [start, end] = dateTimeRange.value || []
  return {
    cli: cliFilter.value,
    trendMode: trendMode.value,
    startAt: start ? start.getTime() : 0,
    endAt: end ? end.getTime() : 0
  }
}

function resetFilters() {
  searchQuery.value = ""
  cliFilter.value = "all"
  focusedSkill.value = ""
  trendModeOverride.value = ""
}

function toggleSort(key) {
  if (sortKey.value === key) {
    sortAsc.value = !sortAsc.value
  } else {
    sortKey.value = key
    sortAsc.value = key === "name"
  }
}

function toggleFocusSkill(name) {
  focusedSkill.value = focusedSkill.value === name ? "" : name
}

function setTrendMode(mode) {
  if (trendMode.value === mode) return
  trendModeOverride.value = mode
  loadStats()
}

// 支持 Ctrl + 滚轮缩放趋势粒度
function handleTrendWheel(event) {
  if (!event.ctrlKey || pending.value) return
  event.preventDefault()
  const currentIndex = trendModeLevels.indexOf(trendMode.value)
  const nextIndex =
    event.deltaY < 0
      ? Math.min(currentIndex + 1, trendModeLevels.length - 1)
      : Math.max(currentIndex - 1, 0)
  const nextMode = trendModeLevels[nextIndex]
  if (nextMode !== trendMode.value) {
    trendModeOverride.value = nextMode
    loadStats()
  }
}

// 筛选连续变化时仅补跑最后一次请求，避免后端排队
async function loadStats() {
  if (statsLoadRunning) {
    statsLoadQueued = true
    return
  }
  statsLoadRunning = true
  pending.value = true
  try {
    do {
      statsLoadQueued = false
      const result = await usageApi.getSkillUsageStats(createPayload())
      stats.value = result.data || stats.value
    } while (statsLoadQueued)
    await nextTick()
    renderCharts()
  } catch (error) {
    createMessage.error(error.message || String(error))
  } finally {
    const shouldReload = statsLoadQueued
    statsLoadQueued = false
    statsLoadRunning = false
    pending.value = false
    if (shouldReload) loadStats()
  }
}

function renderCharts() {
  renderTrendChart()
  renderSkillPie()
}

function renderTrendChart() {
  if (!trendChartRef.value) return
  if (!skillTrendSeries.value.length) {
    trendChart?.clear()
    return
  }
  trendChart = trendChart || echarts.init(trendChartRef.value)
  trendChart.setOption(
    {
      textStyle: { fontSize: getFontSize() },
      color: ["#2563eb", "#0ea5e9", "#10b981", "#f59e0b", "#8b5cf6", "#ef4444"],
      tooltip: {
        trigger: "axis",
        appendToBody: true,
        textStyle: { fontSize: getFontSize() },
        valueFormatter: (value) => `${formatNumber(value)} 次`
      },
      legend: {
        type: "scroll",
        top: 0,
        right: 4,
        itemWidth: 10,
        itemHeight: 10,
        textStyle: { color: "#5f7087", fontSize: getFontSize("xs") }
      },
      grid: { containLabel: true, top: 30, right: 14, bottom: 20, left: 32 },
      xAxis: {
        type: "category",
        data: trendStats.value.map((item) => item.date),
        axisTick: { show: false },
        axisLine: { lineStyle: { color: "#dbe5ed" } },
        axisLabel: { color: "#5f7087", fontSize: getFontSize("xs") }
      },
      yAxis: {
        type: "value",
        minInterval: 1,
        splitLine: { lineStyle: { color: "#edf2f8" } },
        axisLabel: {
          color: "#5f7087",
          fontSize: getFontSize("xs"),
          formatter: (value) => formatCompactNumber(value)
        }
      },
      series: skillTrendSeries.value
    },
    { notMerge: true }
  )
}

function renderSkillPie() {
  if (!skillPieRef.value) return
  if (!skillPieStats.value.length) {
    skillPie?.clear()
    return
  }
  if (!skillPie) {
    skillPie = echarts.init(skillPieRef.value)
    skillPie.on("click", (params) => {
      if (params?.name) toggleFocusSkill(params.name)
    })
  }
  skillPie.setOption(
    {
      textStyle: { fontSize: getFontSize() },
      color: ["#2563eb", "#0ea5e9", "#10b981", "#f59e0b", "#8b5cf6", "#ef4444"],
      tooltip: {
        trigger: "item",
        appendToBody: true,
        textStyle: { fontSize: getFontSize() },
        formatter: (item) =>
          `${item.name}<br/>${formatNumber(item.value)} 次 · ${item.percent}%`
      },
      legend: {
        type: "scroll",
        orient: "vertical",
        right: 0,
        top: 6,
        itemWidth: 10,
        itemHeight: 10,
        formatter: (name) =>
          name.length > 20 ? `${name.slice(0, 20)}…` : name,
        textStyle: {
          color: "#5f7087",
          fontSize: getFontSize("xs"),
          width: 136,
          overflow: "truncate"
        }
      },
      series: [
        {
          type: "pie",
          right: 150,
          radius: ["48%", "74%"],
          center: ["50%", "50%"],
          avoidLabelOverlap: true,
          label: { show: false },
          emphasis: {
            scaleSize: 4,
            label: {
              show: true,
              fontSize: getFontSize("sm"),
              formatter: "{d}%"
            }
          },
          data: skillPieStats.value.map((item) => ({
            ...item,
            selected: focusedSkill.value === item.name
          }))
        }
      ]
    },
    { notMerge: true }
  )
}

function resizeCharts() {
  trendChart?.resize()
  skillPie?.resize()
}

// 合并 Antigravity 与 Antigravity CLI 展示标签
function compactCliTypes(items) {
  const seen = new Set()
  const out = []
  for (const item of items || []) {
    const rawId = item.id || ""
    const normId = rawId === "antigravity-cli" ? "antigravity" : rawId
    if (seen.has(normId)) continue
    seen.add(normId)
    out.push({ id: normId, name: item.name || normId })
  }
  return out
}

function shortCliName(cli) {
  const map = {
    claude: "Claude",
    "claude-desktop": "Desktop",
    codex: "Codex",
    workbuddy: "WorkBuddy",
    "workbuddy-ai": "WB AI",
    antigravity: "AGY"
  }
  return map[cli.id] || cli.name
}

function formatNumber(value) {
  return new Intl.NumberFormat("zh-CN").format(Number(value || 0))
}

function formatCost(value) {
  const cost = Number(value || 0)
  if (!cost) return ""
  return `$${cost >= 1 ? cost.toFixed(2) : cost.toFixed(4)}`
}

function formatCompactNumber(value) {
  const number = Number(value || 0)
  if (number >= 1_000_000) return `${(number / 1_000_000).toFixed(2)}M`
  if (number >= 1_000) return `${(number / 1_000).toFixed(1)}K`
  return String(number)
}

function formatDate(value) {
  const timestamp = Number(value || 0)
  if (!timestamp) return "—"
  return new Intl.DateTimeFormat("zh-CN", {
    month: "2-digit",
    day: "2-digit",
    hour: "2-digit",
    minute: "2-digit"
  }).format(new Date(timestamp))
}

function formatModelTitle(items) {
  return (items || [])
    .map((item) => `${item.model}：${formatTokenCount(item.actualTokens)}`)
    .join("\n")
}
</script>

<style scoped lang="less">
.skill-usage-view {
  display: flex;
  height: 100%;
  min-height: 0;
  flex-direction: column;
  gap: 12px;
  overflow: hidden;

  .skill-usage-toolbar {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: space-between;
    gap: 12px;

    .skill-usage-title-row {
      display: flex;
      min-width: 0;
      align-items: center;
      gap: 10px;

      .skill-usage-title {
        color: var(--color-text);
        font-size: var(--font-size-xl);
        line-height: 1.2;
        white-space: nowrap;
      }

      .skill-usage-count-pill {
        padding: 3px 9px;
        border: 1px solid var(--color-line);
        border-radius: 999px;
        background: var(--color-panel-soft);
        color: var(--color-text-muted);
        font-size: var(--font-size-xs);
        font-variant-numeric: tabular-nums;
        white-space: nowrap;
      }

      .skill-usage-focus-pill {
        display: inline-flex;
        align-items: center;
        gap: 5px;
        padding: 3px 8px;
        border: 1px solid
          color-mix(in srgb, var(--color-primary) 35%, transparent);
        border-radius: 999px;
        background: var(--color-primary-soft);
        color: var(--color-primary);
        font-size: var(--font-size-xs);

        .skill-usage-focus-clear {
          display: inline-grid;
          padding: 0;
          border: 0;
          background: transparent;
          color: inherit;
          cursor: pointer;
        }
      }
    }

    .skill-usage-actions {
      display: flex;
      flex: none;
      gap: 8px;
    }
  }

  .skill-usage-btn {
    display: inline-flex;
    height: 34px;
    align-items: center;
    justify-content: center;
    gap: 6px;
    padding: 0 12px;
    border: 1px solid var(--color-line);
    border-radius: 8px;
    background: var(--color-panel);
    color: var(--color-text);
    font: inherit;
    font-size: var(--font-size-sm);
    white-space: nowrap;
    cursor: pointer;

    &:hover:not(:disabled) {
      border-color: var(--color-line-strong);
      background: var(--color-panel-soft);
    }

    &:disabled {
      cursor: not-allowed;
      opacity: 0.56;
    }

    &.is-primary {
      border-color: var(--color-primary-solid);
      background: var(--color-primary-solid);
      color: #ffffff;

      &:hover:not(:disabled) {
        background: var(--color-primary-solid);
        filter: brightness(0.96);
      }
    }
  }

  .skill-usage-filters {
    display: flex;
    flex: none;
    flex-direction: column;
    gap: 10px;
    padding: 12px;
    border: 1px solid var(--color-line);
    border-radius: 10px;
    background: var(--color-panel);

    .skill-usage-filter-top {
      display: flex;
      align-items: center;
      gap: 10px;

      .skill-usage-search {
        display: flex;
        flex: 1;
        min-width: 0;
        height: 36px;
        align-items: center;
        gap: 8px;
        padding: 0 10px;
        border: 1px solid var(--color-line);
        border-radius: 8px;
        background: var(--color-panel);
        color: var(--color-text-muted);

        &:focus-within {
          border-color: var(--color-primary);
        }

        .skill-usage-search-icon {
          flex: none;
        }

        .skill-usage-search-input {
          flex: 1;
          min-width: 0;
          border: 0;
          background: transparent;
          color: var(--color-text);
          font: inherit;
          font-size: var(--font-size-sm);
          outline: none;
        }

        .skill-usage-search-clear {
          display: inline-grid;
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

      .skill-usage-date-wrap {
        flex: none;
        width: 320px;

        :deep(.el-date-editor.el-input__wrapper) {
          width: 100%;
          height: 36px;
          border-radius: 8px;
          background: var(--color-panel);
          box-shadow: 0 0 0 1px var(--color-line) inset;
        }

        :deep(.el-date-editor.el-input__wrapper.is-focus) {
          box-shadow: 0 0 0 1px var(--color-primary) inset;
        }

        :deep(.el-range-input),
        :deep(.el-range-separator) {
          color: var(--color-text);
          font-size: var(--font-size-xs);
        }
      }
    }

    .skill-usage-filter-bottom {
      display: flex;
      flex-wrap: wrap;
      align-items: center;
      justify-content: space-between;
      gap: 10px;

      .skill-usage-cli-pills {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 6px;

        .skill-usage-pill {
          display: inline-flex;
          height: 28px;
          align-items: center;
          justify-content: center;
          gap: 5px;
          padding: 0 10px;
          border: 1px solid var(--color-line);
          border-radius: 999px;
          background: var(--color-panel);
          color: var(--color-text-muted);
          font: inherit;
          font-size: var(--font-size-xs);
          line-height: 1;
          white-space: nowrap;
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
            border-color: var(--color-primary-solid);
            background: var(--color-primary-solid);
            color: #ffffff;
          }

          .skill-usage-pill-icon {
            display: block;
            flex: none;
            width: 13px;
            height: 13px;
            object-fit: contain;
          }

          .skill-usage-pill-label {
            display: inline-flex;
            height: 13px;
            align-items: center;
            line-height: 13px;
          }
        }
      }
    }
  }

  .skill-usage-body-shell {
    position: relative;
    display: flex;
    flex: 1;
    min-height: 0;
    overflow: hidden;

    .skill-usage-loading {
      position: absolute;
      inset: 0;
      z-index: 3;
      display: flex;
      align-items: center;
      justify-content: center;
      gap: 10px;
      border-radius: 10px;
      background: rgba(248, 251, 255, 0.8);
      color: var(--color-primary);
      font-size: var(--font-size-sm);
    }

    .skill-usage-body {
      display: flex;
      flex: 1;
      min-height: 0;
      flex-direction: column;
      gap: 12px;
      overflow: auto;
      padding-right: 2px;

      .skill-usage-metrics {
        display: grid;
        flex: none;
        grid-template-columns: repeat(4, minmax(0, 1fr));
        gap: 10px;

        .skill-usage-metric {
          display: flex;
          min-width: 0;
          flex-direction: column;
          gap: 4px;
          padding: 12px 14px;
          border: 1px solid var(--color-line);
          border-radius: 10px;
          background: var(--color-panel);

          .skill-usage-metric-label {
            color: var(--color-text-muted);
            font-size: var(--font-size-xs);
          }

          .skill-usage-metric-value {
            overflow: hidden;
            color: var(--color-text);
            font-size: 20px;
            font-variant-numeric: tabular-nums;
            line-height: 1.2;
            text-overflow: ellipsis;
            white-space: nowrap;

            :deep(.token-count) {
              font-size: inherit;
            }
          }

          .skill-usage-metric-sub {
            color: var(--color-text-soft);
            font-size: var(--font-size-xs);
            font-variant-numeric: tabular-nums;
          }
        }
      }

      .skill-usage-chart-grid {
        display: grid;
        flex: none;
        grid-template-columns: minmax(0, 1.3fr) minmax(0, 1fr);
        gap: 10px;

        .skill-usage-chart-panel {
          display: flex;
          min-width: 0;
          flex-direction: column;
          gap: 6px;
          padding: 12px 14px;
          border: 1px solid var(--color-line);
          border-radius: 10px;
          background: var(--color-panel);

          .skill-usage-section-header {
            display: flex;
            align-items: center;
            justify-content: space-between;
            gap: 10px;

            .skill-usage-section-title {
              color: var(--color-text);
              font-size: var(--font-size-base);
            }

            .skill-usage-section-count {
              color: var(--color-text-muted);
              font-size: var(--font-size-xs);
              font-variant-numeric: tabular-nums;
            }

            .skill-usage-granularity {
              display: inline-flex;
              padding: 2px;
              border: 1px solid var(--color-line);
              border-radius: 7px;
              background: var(--color-panel-soft);

              .skill-usage-granularity-btn {
                height: 22px;
                padding: 0 9px;
                border: 0;
                border-radius: 5px;
                background: transparent;
                color: var(--color-text-muted);
                font: inherit;
                font-size: var(--font-size-xs);
                cursor: pointer;

                &.is-active {
                  background: var(--color-panel);
                  color: var(--color-primary);
                  box-shadow: 0 1px 2px rgba(15, 23, 42, 0.06);
                }
              }
            }
          }

          .skill-usage-chart {
            width: 100%;
            min-width: 0;
            height: 210px;
          }

          .skill-usage-chart-empty {
            display: grid;
            height: 210px;
            place-items: center;
            color: var(--color-text-soft);
            font-size: var(--font-size-sm);
          }
        }
      }

      .skill-usage-table-shell {
        display: flex;
        flex: none;
        flex-direction: column;
        border: 1px solid var(--color-line);
        border-radius: 10px;
        background: var(--color-panel);

        .skill-usage-table-bar {
          display: flex;
          flex-wrap: wrap;
          align-items: center;
          justify-content: space-between;
          gap: 10px;
          padding: 9px 14px;
          border-bottom: 1px solid var(--color-line);
          border-radius: 10px 10px 0 0;
          background: var(--color-panel-soft);

          .skill-usage-table-title {
            color: var(--color-text);
            font-size: var(--font-size-sm);
          }

          .skill-usage-table-controls {
            display: flex;
            align-items: center;
            gap: 8px;

            .skill-usage-toggle,
            .skill-usage-sort-select {
              height: 28px;
              padding: 0 10px;
              border: 1px solid var(--color-line);
              border-radius: 7px;
              background: var(--color-panel);
              color: var(--color-text-muted);
              font: inherit;
              font-size: var(--font-size-xs);
              cursor: pointer;
              outline: none;
            }

            .skill-usage-toggle {
              &.is-active {
                border-color: color-mix(
                  in srgb,
                  var(--color-primary) 45%,
                  transparent
                );
                background: var(--color-primary-soft);
                color: var(--color-primary);
              }
            }

            .skill-usage-table-count {
              color: var(--color-text-muted);
              font-size: var(--font-size-xs);
              font-variant-numeric: tabular-nums;
            }
          }
        }

        .skill-usage-table {
          display: flex;
          flex-direction: column;

          .skill-usage-table-head,
          .skill-usage-table-row {
            display: grid;
            grid-template-columns:
              minmax(180px, 1.5fr)
              minmax(140px, 1.1fr)
              58px
              minmax(112px, 0.85fr)
              minmax(124px, 0.95fr)
              92px;
            align-items: center;
            gap: 12px;
            padding: 0 14px;
            border-bottom: 1px solid var(--color-line);
          }

          .skill-usage-table-head {
            position: sticky;
            top: 0;
            z-index: 2;
            height: 36px;
            background: var(--color-panel);
            color: var(--color-text-muted);
            font-size: var(--font-size-xs);

            .skill-usage-sort-head {
              min-width: 0;
              padding: 0;
              border: 0;
              background: transparent;
              color: inherit;
              font: inherit;
              text-align: left;
              white-space: nowrap;
              cursor: pointer;

              &.is-right {
                text-align: right;
              }

              &.is-active {
                color: var(--color-primary);
              }
            }

            .skill-usage-head-label {
              white-space: nowrap;
            }
          }

          .skill-usage-table-row {
            min-height: 54px;
            padding-block: 8px;
            background: var(--color-panel);
            cursor: pointer;
            transition: background-color 0.14s ease;

            &:last-child {
              border-bottom: 0;
            }

            &:hover {
              background: var(--color-panel-soft);
            }

            &.is-focused {
              background: color-mix(
                in srgb,
                var(--color-primary-soft) 72%,
                var(--color-panel)
              );
            }

            .skill-usage-name-cell {
              display: flex;
              min-width: 0;
              flex-direction: column;
              gap: 2px;
              overflow: hidden;

              .skill-usage-skill-name {
                overflow: hidden;
                color: var(--color-text);
                font-size: var(--font-size-sm);
                text-overflow: ellipsis;
                white-space: nowrap;
              }

              .skill-usage-skill-desc {
                overflow: hidden;
                color: var(--color-text-muted);
                font-size: var(--font-size-xs);
                text-overflow: ellipsis;
                white-space: nowrap;
              }
            }

            .skill-usage-cli-cell {
              display: flex;
              min-width: 0;
              flex-wrap: wrap;
              align-items: center;
              gap: 4px;
              overflow: hidden;

              .skill-usage-cli-chip {
                display: inline-flex;
                height: 22px;
                align-items: center;
                justify-content: center;
                gap: 4px;
                padding: 0 7px;
                border: 1px solid var(--color-line);
                border-radius: 5px;
                background: var(--color-panel-soft);
                color: var(--color-text-muted);
                font-size: 11px;
                line-height: 1;
                white-space: nowrap;

                .skill-usage-cli-chip-icon {
                  display: block;
                  flex: none;
                  width: 12px;
                  height: 12px;
                  object-fit: contain;
                }

                .skill-usage-cli-chip-name {
                  display: inline-flex;
                  height: 12px;
                  align-items: center;
                  line-height: 12px;
                }
              }
            }

            .skill-usage-num-cell {
              min-width: 0;
              overflow: hidden;
              color: var(--color-text);
              font-size: var(--font-size-sm);
              font-variant-numeric: tabular-nums;
              text-align: right;
              white-space: nowrap;
            }

            .skill-usage-token-cell {
              display: flex;
              min-width: 0;
              flex-direction: column;
              align-items: flex-end;
              gap: 1px;
              overflow: hidden;
              font-variant-numeric: tabular-nums;
              text-align: right;

              .skill-usage-token-primary {
                color: var(--color-text);
                font-size: var(--font-size-sm);
                line-height: 1.25;
                white-space: nowrap;
              }

              .skill-usage-token-sub {
                color: var(--color-text-soft);
                font-size: 11px;
                line-height: 1.2;
                white-space: nowrap;
              }

              .skill-usage-cost {
                color: var(--color-text-muted);
                font-size: 11px;
                line-height: 1.2;
                white-space: nowrap;
              }
            }

            .skill-usage-model-cell {
              display: flex;
              min-width: 0;
              align-items: center;
              gap: 5px;
              overflow: hidden;

              .skill-usage-model-name {
                overflow: hidden;
                color: var(--color-text-muted);
                font-size: var(--font-size-xs);
                text-overflow: ellipsis;
                white-space: nowrap;
              }

              .skill-usage-more-badge {
                flex: none;
                padding: 1px 5px;
                border-radius: 4px;
                background: var(--color-panel-soft);
                color: var(--color-text-muted);
                font-size: 11px;
              }
            }

            .skill-usage-time-cell {
              min-width: 0;
              overflow: hidden;
              color: var(--color-text-muted);
              font-size: var(--font-size-xs);
              font-variant-numeric: tabular-nums;
              text-align: right;
              white-space: nowrap;
            }

            .skill-usage-muted {
              color: var(--color-text-soft);
              font-size: var(--font-size-xs);
            }
          }
        }

        .skill-usage-empty {
          display: flex;
          min-height: 160px;
          flex-direction: column;
          align-items: center;
          justify-content: center;
          gap: 10px;
          color: var(--color-text-muted);
          font-size: var(--font-size-sm);
        }
      }
    }
  }
}

.is-spinning {
  animation: skill-usage-spin 0.9s linear infinite;
}

@keyframes skill-usage-spin {
  from {
    transform: rotate(0deg);
  }
  to {
    transform: rotate(360deg);
  }
}
</style>
