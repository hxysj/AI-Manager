<template>
  <section class="usage-overview" aria-label="用量概览">
    <div class="overview-row overview-primary">
      <article class="overview-card">
        <header class="card-heading">
          <h2 class="card-title" data-emphasis>用量调度全景</h2>
          <div class="card-controls">
            <label class="period-control">
              <span>周期</span>
              <select
                :value="period"
                @change="$emit('period-change', $event.target.value)"
              >
                <option v-if="period === 'custom'" value="custom" disabled>
                  自定义
                </option>
                <option value="today">今天</option>
                <option value="week">7 天</option>
                <option value="30d">30 天</option>
                <option value="all">全部</option>
              </select>
            </label>
            <button
              v-if="$slots.filters"
              class="overview-filter-button"
              type="button"
              :aria-expanded="filtersOpen"
              aria-controls="usage-overview-filters"
              @click="filtersOpen = !filtersOpen"
            >
              <ListFilter :size="13" aria-hidden="true" />
              筛选
              <span v-if="activeFilterCount">{{ activeFilterCount }}</span>
            </button>
          </div>
        </header>
        <div
          v-if="$slots.filters"
          v-show="filtersOpen"
          id="usage-overview-filters"
        >
          <slot name="filters" />
        </div>
        <div class="summary-layout">
          <div class="summary-totals" :title="summaryCoverage('actualTokens')">
            <span class="metric-label">总消耗量</span>
            <div class="summary-number">
              <span class="metric-value" data-emphasis>{{
                compact(summary.actualTokens)
              }}</span>
              <span class="metric-label">Tokens</span>
            </div>
            <div class="summary-breakdown">
              <span :title="summaryCoverage('inputTokens')"
                >入 {{ compact(summary.inputTokens) }}</span
              >
              <span :title="summaryCoverage('outputTokens')"
                >出 {{ compact(summary.outputTokens) }}</span
              >
              <span :title="summaryCoverage('cacheReadTokens')"
                >缓存 {{ compact(summary.cacheReadTokens) }}</span
              >
            </div>
            <span class="metric-label"
              >{{ formatCount(summary.requestCount) }} 次请求</span
            >
          </div>
          <div class="token-orbit" aria-hidden="true">
            <div class="orbit-core">
              <span class="orbit-value" data-emphasis>{{
                compact(summary.actualTokens)
              }}</span>
              <span class="orbit-label">TOKENS</span>
            </div>
          </div>
          <div class="summary-costs">
            <div class="cost-metric" :title="summaryCoverage('totalCostUsd')">
              <div class="cost-heading">
                <span class="metric-label">预估支出</span>
                <button
                  class="pricing-link"
                  type="button"
                  @click="$emit('open-pricing')"
                >
                  定价矩阵 <ArrowUpRight :size="13" aria-hidden="true" />
                </button>
              </div>
              <span class="cost-value" data-emphasis>{{
                formatCost(summary.totalCostUsd)
              }}</span>
              <span class="metric-label"
                >计价请求均次 {{ formatCost(averageCost) }}</span
              >
            </div>
            <div class="cost-metric" :title="savingsNote">
              <span class="metric-label">缓存节省</span>
              <div class="savings-line">
                <span class="cost-value savings-value" data-emphasis>{{
                  savingsText
                }}</span>
                <span
                  class="cache-badge"
                  :title="summaryCoverage('cacheHitRate')"
                >
                  {{ percent(summary.cacheHitRate) }} 命中
                </span>
              </div>
            </div>
          </div>
        </div>
      </article>

      <article class="overview-card ranking-card" aria-label="用量排行">
        <div class="ranking-tabs" role="group" aria-label="排行维度">
          <button
            v-for="tab in rankingTabs"
            :key="tab.id"
            class="ranking-tab"
            type="button"
            :aria-pressed="rankingMode === tab.id"
            @click="rankingMode = tab.id"
          >
            {{ tab.label }}
          </button>
        </div>
        <div v-if="ranking.length" class="ranking-list">
          <div
            v-for="(entry, index) in ranking"
            :key="entry.key"
            class="ranking-row"
          >
            <div class="ranking-line">
              <span class="rank-index">{{ index + 1 }}</span>
              <span class="ranking-name" :title="entry.name">{{
                entry.name
              }}</span>
              <span class="ranking-value" data-emphasis>{{
                compact(entry.tokens)
              }}</span>
            </div>
            <div class="ranking-track" aria-hidden="true">
              <span
                class="ranking-fill"
                :style="{ width: `${entry.share * 100}%` }"
              />
            </div>
            <div class="ranking-meta">
              <span
                >{{ percent(entry.share) }} ·
                {{ formatCount(entry.requests) }} 次</span
              >
              <span>{{ formatCost(entry.cost) }}</span>
            </div>
          </div>
        </div>
        <p v-else class="ranking-empty">暂无用量记录</p>
        <footer class="card-footline">
          <span>{{ ranking.length }} 条排行</span>
          <span>{{ formatCount(summary.requestCount) }} 次请求</span>
        </footer>
      </article>
    </div>

    <div class="overview-row overview-insights">
      <article class="overview-card heatmap-card">
        <header class="card-heading">
          <div class="heading-label">
            <CalendarDays class="activity-icon" :size="15" aria-hidden="true" />
            <h2 class="card-title" data-emphasis>活跃度</h2>
            <span class="metric-label">近 91 天</span>
          </div>
          <span class="streak-badge"
            ><Flame :size="12" aria-hidden="true" /> 连续 {{ streak }} 天</span
          >
        </header>
        <div class="heatmap-layout">
          <div class="heatmap-chart">
            <div
              class="heatmap-grid"
              role="img"
              :aria-label="`近 91 天活跃 ${activeDays.length} 天`"
            >
              <span
                v-for="(day, index) in heatmap"
                :key="day.date || index"
                :class="['heatmap-cell', `heatmap-level-${day.level}`]"
                @pointerenter="
                  day.date && showActivityTooltip($event, day.date, day)
                "
                @pointerleave="usageTooltip = null"
              />
            </div>
            <div class="heatmap-legend" aria-hidden="true">
              <span>少</span>
              <span
                v-for="level in 5"
                :key="level"
                :class="['legend-cell', `heatmap-level-${level - 1}`]"
              />
              <span>多</span>
            </div>
          </div>
          <div class="heatmap-stats">
            <span class="metric-label">近 13 周累计</span>
            <span class="activity-total" data-emphasis
              >{{ compact(heatmapTotal) }} Tokens</span
            >
            <div class="activity-line">
              <span>活跃天数</span><span>{{ activeDays.length }} 天</span>
            </div>
            <div class="activity-line">
              <span>峰值日 {{ peakDay?.date.slice(5) || "—" }}</span>
              <span class="peak-value">{{
                peakDay ? compact(peakDay.tokens) : "—"
              }}</span>
            </div>
          </div>
        </div>
      </article>

      <article class="overview-card">
        <header class="card-heading">
          <div class="heading-label">
            <Clock3 class="time-icon" :size="15" aria-hidden="true" />
            <h2 class="card-title" data-emphasis>24 小时活跃律动</h2>
          </div>
          <span class="metric-label">峰值 {{ peakHour?.label || "—" }}</span>
        </header>
        <div
          class="hour-chart"
          role="img"
          aria-label="所选周期内按本地小时汇总的请求"
        >
          <div
            v-for="hour in hours"
            :key="hour.label"
            class="hour-column"
            @pointerenter="showActivityTooltip($event, hour.label, hour)"
            @pointerleave="usageTooltip = null"
          >
            <span
              :class="[
                'hour-bar',
                {
                  'hour-bar-active': hour.requests,
                  'hour-bar-peak': peakHour === hour
                }
              ]"
              :style="{
                height: hour.requests
                  ? `${Math.max(8, (hour.requests / peakHour.requests) * 100)}%`
                  : '4px'
              }"
            />
          </div>
        </div>
        <footer class="card-footline">
          <span>均次负载 {{ compact(averageTokens) }} Tokens</span>
          <span>低谷 {{ lowHour?.label || "—" }}</span>
        </footer>
      </article>

      <article class="overview-card">
        <header class="card-heading">
          <div class="heading-label">
            <Flame class="time-icon" :size="15" aria-hidden="true" />
            <h2 class="card-title" data-emphasis>缓存效能</h2>
          </div>
          <span class="metric-label" :title="summaryCoverage('cacheHitRate')"
            >命中率 {{ percent(summary.cacheHitRate) }}</span
          >
        </header>
        <div
          class="cache-gauge"
          :style="{ '--cache-angle': `${cacheRate * 180}deg` }"
          @pointerenter="showCacheTooltip"
          @pointerleave="usageTooltip = null"
        >
          <div class="gauge-ticks" aria-hidden="true" />
          <div class="gauge-readout">
            <span class="gauge-value" data-emphasis>{{
              compact(summary.cacheReadTokens)
            }}</span>
            <span class="metric-label">复用 Tokens</span>
          </div>
        </div>
        <footer class="card-footline">
          <span :title="summaryCoverage('inputTokens')"
            >未缓存输入 {{ compact(summary.inputTokens) }}</span
          >
          <span class="savings-value" :title="savingsNote"
            >{{ savingsText }} 节省</span
          >
        </footer>
      </article>
    </div>
    <ElTooltip
      virtual-triggering
      :virtual-ref="usageTooltip?.anchor"
      :visible="Boolean(usageTooltip)"
      :enterable="false"
      :show-arrow="false"
      :popper-options="{ strategy: 'fixed' }"
      placement="top"
      effect="light"
    >
      <template #content>
        <div v-if="usageTooltip" class="overview-tooltip">
          <div data-emphasis>{{ usageTooltip.label }}</div>
          <div v-for="line in usageTooltip.lines" :key="line">{{ line }}</div>
        </div>
      </template>
    </ElTooltip>
  </section>
</template>

<script setup>
import { computed, ref, shallowRef } from "vue"
import { ElTooltip } from "element-plus"
import "element-plus/es/components/tooltip/style/css"
import {
  ArrowUpRight,
  CalendarDays,
  Clock3,
  Flame,
  ListFilter
} from "lucide-vue-next"
import { formatTokenCount, formatTokenCountParts } from "@/utils/formatters"

const props = defineProps({
  summary: { type: Object, required: true },
  dashboard: { type: Object, default: null },
  providers: { type: Array, required: true },
  models: { type: Array, required: true },
  period: { type: String, required: true },
  activeFilterCount: { type: Number, default: 0 },
  formatAppName: { type: Function, required: true },
  formatCost: { type: Function, required: true },
  summaryCoverage: { type: Function, required: true }
})
defineEmits(["period-change", "open-pricing"])

// 折叠时保留筛选控件实例，让日期和选项继续共用页面状态。
const filtersOpen = ref(false)
const rankingTabs = [
  { id: "provider", label: "Provider" },
  { id: "model", label: "模型" },
  { id: "app", label: "应用" }
]
const rankingMode = ref("provider")
const integerFormat = new Intl.NumberFormat("zh-CN")

const compact = (tokens) => formatTokenCountParts(tokens).compact
const formatCount = (count) => integerFormat.format(count || 0)
const percent = (rate) =>
  rate == null ? "未知" : `${(rate * 100).toFixed(1)}%`

// 用完整的汇总行合并同名模型和应用，同时保留未知用量或费用的状态。
const ranking = computed(() => {
  const mode = rankingMode.value
  const groups = new Map()
  const items = mode === "provider" ? props.providers : props.models
  for (const item of items) {
    let key = item.providerId
    let name = item.providerName
    if (mode === "model") {
      key = item.model
      name = item.model
    } else if (mode === "app") {
      key = item.appType
      name = props.formatAppName(key)
    }
    const group = groups.get(key) || {
      key,
      name: name || "未识别",
      tokens: null,
      requests: 0,
      cost: null
    }
    if (item.actualTokens != null)
      group.tokens = (group.tokens || 0) + item.actualTokens
    if (item.totalCostUsd != null)
      group.cost = (group.cost || 0) + item.totalCostUsd
    group.requests += item.requestCount
    groups.set(key, group)
  }
  const total = props.summary.actualTokens || 0
  return [...groups.values()]
    .sort(
      (left, right) =>
        right.tokens - left.tokens || right.requests - left.requests
    )
    .map((item) => ({
      ...item,
      share: total && item.tokens != null ? item.tokens / total : null
    }))
})

const averageCost = computed(() => {
  const { requestCount, totalCostUsd, unknownFields } = props.summary
  const knownCount = requestCount - (unknownFields?.totalCostUsd || 0)
  return knownCount > 0 && totalCostUsd != null
    ? totalCostUsd / knownCount
    : null
})
const averageTokens = computed(() => {
  const { requestCount, actualTokens, unknownFields } = props.summary
  const knownCount = requestCount - (unknownFields?.actualTokens || 0)
  return knownCount > 0 && actualTokens != null
    ? Math.round(actualTokens / knownCount)
    : null
})
const savingsText = computed(() => {
  const amount = props.dashboard?.cacheSavingsUsd
  return amount == null ? "未知" : `+${props.formatCost(amount)}`
})
const savingsNote = computed(() => {
  const unknown = props.dashboard?.cacheSavingsUnknownCount
  return unknown
    ? `另有 ${formatCount(unknown)} 次请求缺少缓存用量或价格。`
    : ""
})
const cacheRate = computed(() =>
  Math.min(1, Math.max(0, props.summary.cacheHitRate || 0))
)

// 图表共用一个提示层，避免为每个格子和小时柱创建浮层。
const usageTooltip = shallowRef(null)

function showActivityTooltip(event, label, activity) {
  usageTooltip.value = {
    anchor: event.currentTarget,
    label,
    lines: [
      `请求次数 ${formatCount(activity.requests)} 次`,
      `总用量 ${formatTokenCount(activity.tokens)} Tokens`
    ]
  }
}

function showCacheTooltip(event) {
  const { cacheReadTokens, cacheHitRate, inputTokens } = props.summary
  usageTooltip.value = {
    anchor: event.currentTarget,
    label: "缓存效能",
    lines: [
      `缓存复用 ${formatTokenCount(cacheReadTokens)} Tokens`,
      `缓存命中率 ${percent(cacheHitRate)}`,
      `未缓存输入 ${formatTokenCount(inputTokens)} Tokens`,
      `预计节省 ${savingsText.value}`
    ]
  }
}

// 以请求数判断是否活跃，颜色强度以已记录的 Token 为准。
const days = computed(() => props.dashboard?.days || [])
const activeDays = computed(() => days.value.filter((day) => day.requests > 0))
const peakDay = computed(() =>
  activeDays.value.reduce(
    (peak, day) => (!peak || day.tokens > peak.tokens ? day : peak),
    null
  )
)
const heatmapTotal = computed(() =>
  days.value.reduce((sum, day) => sum + day.tokens, 0)
)
const heatmap = computed(() => {
  const max = peakDay.value?.tokens || 1
  return Array.from({ length: 91 }, (_, index) => {
    const day = days.value[index]
    return {
      ...day,
      level: day?.requests ? Math.max(1, Math.ceil((day.tokens / max) * 4)) : 0
    }
  })
})
const streak = computed(() => {
  let count = 0
  for (
    let index = days.value.length - 1;
    index >= 0 && days.value[index].requests > 0;
    index--
  ) {
    count++
  }
  return count
})

// 每根柱代表所选周期里同一个本地小时的总请求量。
const hours = computed(() =>
  Array.from({ length: 24 }, (_, index) => ({
    requests: 0,
    tokens: 0,
    ...props.dashboard?.hours?.[index],
    label: `${String(index).padStart(2, "0")}:00`
  }))
)
const peakHour = computed(() =>
  hours.value.reduce(
    (peak, hour) => (hour.requests > (peak?.requests || 0) ? hour : peak),
    null
  )
)
const lowHour = computed(() =>
  peakHour.value
    ? hours.value.reduce((low, hour) =>
        hour.requests < low.requests ? hour : low
      )
    : null
)
</script>

<style scoped lang="less">
.usage-overview {
  display: flex;
  flex: none;
  flex-direction: column;
  gap: 16px;
  font-size: 14px;
  line-height: 1.4;
  font-variant-numeric: tabular-nums;

  .overview-row {
    display: grid;
    gap: 14px;
  }

  .overview-primary {
    grid-template-columns: minmax(0, 3fr) minmax(0, 2fr);
  }

  .overview-insights {
    grid-template-columns: minmax(0, 1.24fr) repeat(2, minmax(0, 1fr));
  }

  .overview-card {
    display: flex;
    min-width: 0;
    min-height: 238px;
    flex-direction: column;
    padding: 15px 16px 13px;
    border: 1px solid var(--color-line);
    border-radius: 12px;
    background: var(--color-panel);

    .card-heading {
      display: flex;
      min-height: 28px;
      align-items: center;
      justify-content: space-between;
      gap: 8px;
      padding-bottom: 10px;
      border-bottom: 1px solid var(--color-line);

      .card-title {
        margin: 0;
        font-size: 15px;
        line-height: 20px;
      }

      .card-controls,
      .heading-label,
      .streak-badge {
        display: inline-flex;
        align-items: center;
        gap: 6px;
      }

      .card-controls {
        flex: none;
        color: var(--color-text-muted);
        font-size: 12px;

        .period-control,
        .overview-filter-button {
          display: inline-flex;
          align-items: center;
          gap: 5px;
        }

        .period-control select,
        .overview-filter-button {
          min-height: 26px;
          padding: 0 5px;
          border: 1px solid var(--color-line);
          border-radius: 6px;
          background: var(--color-panel-soft);
          color: var(--color-text);
          font: inherit;
        }

        .overview-filter-button {
          padding: 0 8px;
          cursor: pointer;

          &[aria-expanded="true"],
          &:hover {
            border-color: var(--color-primary);
            color: var(--color-primary);
          }
        }
      }

      .activity-icon {
        flex: none;
        color: var(--color-primary);
      }

      .time-icon {
        flex: none;
        color: var(--color-warning);
      }

      .streak-badge {
        flex: none;
        padding: 2px 6px;
        border: 1px solid var(--color-warning-line);
        border-radius: 999px;
        background: var(--color-warning-soft);
        color: var(--color-warning);
        font-size: 11px;
      }
    }

    .metric-label,
    .card-footline {
      color: var(--color-text-muted);
      font-size: 12px;
    }

    .card-footline {
      display: flex;
      align-items: center;
      justify-content: space-between;
      gap: 8px;
      margin-top: auto;
      padding-top: 9px;
      border-top: 1px dashed var(--color-line);
    }

    .summary-layout {
      display: grid;
      flex: 1;
      grid-template-columns: minmax(0, 1.1fr) minmax(0, 1fr) minmax(0, 1fr);
      align-items: center;
      gap: 12px;
      padding-top: 12px;

      .summary-totals {
        display: flex;
        min-width: 0;
        flex-direction: column;
        gap: 6px;

        .summary-number,
        .summary-breakdown {
          display: flex;
          align-items: baseline;
          gap: 5px;
        }

        .summary-breakdown {
          flex-wrap: wrap;
          color: var(--color-primary);
          font-size: 11px;
        }

        .metric-value {
          font-size: 30px;
          line-height: 1.05;
        }
      }

      .token-orbit {
        position: relative;
        display: grid;
        width: min(100%, 154px);
        aspect-ratio: 1;
        place-items: center;
        justify-self: center;

        &::before {
          position: absolute;
          inset: 0;
          border-radius: 50%;
          background: conic-gradient(
            #14b8a6,
            #10bde0,
            #4592f3,
            #09bad8,
            #14b8a6
          );
          mask:
            repeating-conic-gradient(
              #000 0deg 1.25deg,
              transparent 1.7deg 6deg
            ),
            radial-gradient(circle, transparent 50%, #000 52%);
          mask-composite: intersect;
          content: "";
        }

        .orbit-core {
          z-index: 1;
          display: flex;
          width: 61%;
          aspect-ratio: 1;
          flex-direction: column;
          align-items: center;
          justify-content: center;
          gap: 3px;
          border: 1px solid var(--color-line);
          border-radius: 50%;
          background: var(--color-panel);
          box-shadow: 0 3px 10px #18334e11;

          .orbit-value {
            font-size: 18px;
          }

          .orbit-label {
            color: var(--color-text-muted);
            font-size: 9px;
            letter-spacing: 0.12em;
          }
        }
      }

      .summary-costs {
        display: flex;
        min-width: 0;
        flex-direction: column;
        gap: 13px;
        padding-left: 12px;
        border-left: 1px solid var(--color-line);

        .cost-metric {
          display: flex;
          min-width: 0;
          flex-direction: column;
          align-items: flex-start;
          gap: 3px;

          .cost-heading,
          .savings-line {
            display: flex;
            width: 100%;
            flex-wrap: wrap;
            align-items: center;
            gap: 4px 6px;
          }

          .cost-heading {
            justify-content: space-between;
          }

          .pricing-link {
            display: inline-flex;
            align-items: center;
            gap: 2px;
            padding: 0;
            border: 0;
            background: transparent;
            color: var(--color-primary);
            font-size: 11px;
            cursor: pointer;
          }

          .cost-value {
            font-size: 20px;
            line-height: 1.05;
          }

          .cache-badge {
            padding: 2px 5px;
            border-radius: 999px;
            background: var(--color-success-soft);
            color: var(--color-success);
            font-size: 10px;
          }
        }
      }
    }

    .savings-value {
      color: var(--color-success);
    }

    .ranking-tabs {
      display: flex;
      padding: 3px;
      border: 1px solid var(--color-line);
      border-radius: 7px;
      background: var(--color-panel-soft);

      .ranking-tab {
        min-height: 26px;
        flex: 1;
        border: 1px solid transparent;
        border-radius: 5px;
        background: transparent;
        color: var(--color-text-muted);
        font-size: 12px;
        cursor: pointer;

        &[aria-pressed="true"] {
          border-color: var(--color-line);
          background: var(--color-panel);
          color: var(--color-text);
        }
      }
    }

    .ranking-list {
      display: flex;
      max-height: 172px;
      flex-direction: column;
      gap: 9px;
      overflow: auto;
      padding: 10px 4px 10px 0;

      .ranking-row {
        display: flex;
        flex: none;
        flex-direction: column;
        gap: 4px;

        .ranking-line,
        .ranking-meta {
          display: flex;
          align-items: center;
          gap: 7px;
        }

        .rank-index {
          min-width: 19px;
          border-radius: 4px;
          background: var(--color-primary-soft);
          color: var(--color-primary);
          text-align: center;
        }

        .ranking-name {
          min-width: 0;
          flex: 1;
          overflow: hidden;
          text-overflow: ellipsis;
          white-space: nowrap;
        }

        .ranking-value {
          color: var(--color-primary);
        }

        .ranking-track {
          height: 4px;
          overflow: hidden;
          border-radius: 4px;
          background: var(--color-panel-soft);

          .ranking-fill {
            display: block;
            height: 100%;
            border-radius: inherit;
            background: var(--color-primary-solid);
          }
        }

        .ranking-meta {
          justify-content: space-between;
          color: var(--color-text-muted);
          font-size: 11px;
        }
      }
    }

    .ranking-empty {
      display: flex;
      flex: 1;
      align-items: center;
      margin: 0;
      color: var(--color-text-muted);
      font-size: 12px;
    }

    .heatmap-layout {
      display: grid;
      flex: 1;
      grid-template-columns: minmax(0, 1.6fr) minmax(0, 1fr);
      align-items: center;
      gap: 12px;
      padding-top: 10px;

      .heatmap-chart {
        min-width: 0;

        .heatmap-grid {
          display: grid;
          max-width: 204px;
          grid-template-columns: repeat(13, minmax(0, 1fr));
          grid-template-rows: repeat(7, auto);
          grid-auto-flow: column;
          gap: 3px;
        }

        .heatmap-legend {
          display: flex;
          align-items: center;
          gap: 3px;
          margin-top: 7px;
          color: var(--color-text-muted);
          font-size: 10px;
        }

        .heatmap-cell,
        .legend-cell {
          display: block;
          aspect-ratio: 1;
          border-radius: 2px;
          background: var(--color-panel-soft);

          &.heatmap-level-1 {
            background: #bfdbfe;
          }
          &.heatmap-level-2 {
            background: #60a5fa;
          }
          &.heatmap-level-3 {
            background: #2563eb;
          }
          &.heatmap-level-4 {
            background: #1e40af;
          }
        }

        .legend-cell {
          width: 8px;
          flex: none;
        }
      }

      .heatmap-stats {
        display: flex;
        flex-direction: column;
        gap: 6px;
        padding-left: 10px;
        border-left: 1px solid var(--color-line);

        .activity-total {
          color: var(--color-primary);
          font-size: 15px;
        }

        .activity-line {
          display: flex;
          flex-wrap: wrap;
          justify-content: space-between;
          gap: 2px 4px;
          font-size: 11px;
        }

        .peak-value {
          color: var(--color-warning);
        }
      }
    }

    .hour-chart {
      display: flex;
      height: 105px;
      align-items: stretch;
      gap: 3px;
      margin: 16px 0 10px;

      .hour-column {
        display: flex;
        min-width: 0;
        flex: 1;
        align-items: flex-end;
        justify-content: center;

        .hour-bar {
          width: 55%;
          max-width: 11px;
          border-radius: 6px;
          background: var(--color-line);

          &.hour-bar-active {
            background: #60a5fa;
          }
          &.hour-bar-peak {
            background: #2563eb;
          }
        }
      }
    }

    .cache-gauge {
      position: relative;
      width: min(84%, 194px);
      aspect-ratio: 2 / 1.09;
      align-self: center;
      overflow: hidden;
      margin: 14px 0 9px;

      .gauge-ticks {
        position: absolute;
        top: 0;
        width: 100%;
        aspect-ratio: 1;
        border-radius: 50%;
        background: conic-gradient(
          from 270deg,
          #22bca8 0deg,
          #0c9adb var(--cache-angle),
          var(--color-line) var(--cache-angle) 180deg,
          transparent 180deg
        );
        mask:
          repeating-conic-gradient(#000 0deg 1.3deg, transparent 1.75deg 5deg),
          radial-gradient(circle, transparent 56%, #000 57%);
        mask-composite: intersect;
      }

      .gauge-readout {
        position: absolute;
        inset: 29% 0 0;
        display: flex;
        flex-direction: column;
        align-items: center;
        justify-content: center;
        gap: 3px;

        .gauge-value {
          font-size: 24px;
          line-height: 1.1;
        }
      }
    }
  }

  .overview-primary .overview-card {
    min-height: 266px;
    padding-inline: 19px;
  }
}

.overview-tooltip {
  display: flex;
  flex-direction: column;
  gap: 4px;
  line-height: 1.4;
  font-variant-numeric: tabular-nums;
}
</style>
