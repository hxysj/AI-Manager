<template>
  <section class="usage-workspace" aria-label="模型用量统计">
    <div v-if="pageLoading" class="usage-view-loading">
      <div class="usage-view-loading-content" role="status">
        <ThemeSlot name="loading.usage">
          <RefreshCw
            class="usage-view-loading-icon"
            :size="20"
            aria-hidden="true"
          />
        </ThemeSlot>
        <span>{{ syncing ? "正在同步用量数据…" : "正在加载用量数据…" }}</span>
      </div>
    </div>

    <div
      ref="usageReportRef"
      class="usage-view"
      :class="{ 'usage-view-loading-active': pageLoading }"
      :aria-busy="pageLoading"
      :inert="pageLoading"
    >
      <header class="usage-view__toolbar">
        <div class="usage-view__title-group">
          <h1>模型用量统计</h1>
        </div>
        <ThemeSlot
          name="page.accent"
          :context="{ viewId: 'usage', align: 'end' }"
        />
        <div class="usage-view__actions">
          <div
            class="usage-view__currency-switch"
            role="group"
            aria-label="费用单位"
          >
            <button
              type="button"
              class="usage-currency-option"
              :aria-pressed="displayCurrency === 'USD'"
              @click="displayCurrency = 'USD'"
            >
              <span class="usage-currency-label">$ 美元</span>
            </button>
            <button
              type="button"
              class="usage-currency-option"
              :aria-pressed="displayCurrency === 'CNY'"
              @click="displayCurrency = 'CNY'"
            >
              <span class="usage-currency-label">￥ 人民币</span>
            </button>
          </div>
          <button type="button" @click="openPricingDialog">
            <Settings :size="15" />
            <span class="usage-action-label">模型费用</span>
          </button>
          <button
            class="usage-view__report-button"
            type="button"
            :disabled="pending || reportExporting"
            @click="exportUsageReport"
          >
            <Download :size="15" />
            <span class="usage-action-label">{{
              reportExporting ? "导出中..." : "导出长图"
            }}</span>
          </button>
          <button
            class="usage-view__primary-button"
            type="button"
            :disabled="pending"
            @click="syncUsage"
          >
            <RefreshCw :size="15" />
            <span class="usage-action-label">刷新用量</span>
          </button>
        </div>
      </header>

      <UsageOverview
        v-if="!isReportExportWindow"
        :summary="summary"
        :dashboard="stats.dashboard"
        :providers="providerStats"
        :models="modelStats"
        :period="overviewPeriod"
        :active-filter-count="activeOverviewFilterCount"
        :active-filters="activeOverviewFilters"
        :selected-provider-id="providerId"
        :selected-model="model"
        :selected-app-type="appType"
        :format-app-name="formatAppName"
        :format-cost="formatCost"
        :summary-coverage="summaryCoverage"
        @period-change="handleOverviewPeriodChange"
        @open-pricing="openPricingDialog"
        @clear-filter="clearOverviewFilter"
        @reset-filters="resetAllFilters"
        @select-ranking="handleRankingSelect"
        @select-day="handleSelectHeatmapDay"
      >
        <template #filters>
          <section class="usage-view__filters" aria-label="用量筛选">
            <label class="usage-view__field usage-filter-range">
              <span>时间范围</span>
              <el-date-picker
                ref="dateTimeRangePickerRef"
                v-model="dateTimeRange"
                type="datetimerange"
                :shortcuts="dateTimeShortcuts"
                :default-time="defaultDateTimeRange"
                :show-confirm="false"
                clearable
                end-placeholder="结束时间"
                range-separator="至"
                start-placeholder="开始时间"
                @calendar-change="handleDateTimeRangeCalendarChange"
              />
            </label>
            <label class="usage-view__field">
              <span>应用</span>
              <select v-model="appType" @change="resetScopedFilters">
                <option value="all">全部</option>
                <option v-for="item in appOptions" :key="item" :value="item">
                  {{ formatAppName(item) }}
                </option>
              </select>
            </label>
            <label class="usage-view__field">
              <span>Provider</span>
              <select v-model="providerId">
                <option value="all">全部</option>
                <option
                  v-for="item in providerOptions"
                  :key="item.providerId"
                  :value="item.providerId"
                >
                  {{ item.providerName }}
                </option>
              </select>
            </label>
            <label class="usage-view__field">
              <span>请求来源</span>
              <select v-model="requestSource">
                <option value="all">全部</option>
                <option
                  v-for="item in requestSourceOptions"
                  :key="item"
                  :value="item"
                >
                  {{ formatRequestSourceOption(item) }}
                </option>
              </select>
            </label>
            <label class="usage-view__field">
              <span>模型</span>
              <select v-model="model">
                <option value="all">全部</option>
                <option v-for="item in modelOptions" :key="item" :value="item">
                  {{ item }}
                </option>
              </select>
            </label>
          </section>
        </template>
      </UsageOverview>

      <section class="usage-view__chart-grid">
        <section class="usage-chart-card" aria-labelledby="usage-trend-title">
          <header class="usage-chart-heading">
            <div class="usage-chart-summary">
              <div class="usage-chart-title">
                <ChartNoAxesCombined :size="15" aria-hidden="true" />
                <h2 id="usage-trend-title" class="usage-chart-label">
                  Token 趋势
                </h2>
              </div>
              <span class="usage-chart-detail">{{ tokenTrendLabel }}</span>
            </div>
            <div class="usage-chart-controls">
              <div
                class="usage-chart-switch"
                role="group"
                aria-label="时间粒度"
              >
                <button
                  v-for="item in trendGranularityTabs"
                  :key="item.id"
                  class="usage-chart-option"
                  type="button"
                  :aria-pressed="trendGranularitySelection === item.id"
                  :disabled="pending"
                  @click="setTrendGranularity(item.id)"
                >
                  {{ item.label }}
                </button>
              </div>
              <div
                class="usage-chart-switch"
                role="group"
                aria-label="趋势维度"
              >
                <button
                  v-for="item in tokenTrendTabs"
                  :key="item.id"
                  class="usage-chart-option"
                  type="button"
                  :aria-pressed="tokenTrendMode === item.id"
                  @click="tokenTrendMode = item.id"
                >
                  {{ item.label }}
                </button>
              </div>
            </div>
          </header>
          <div class="usage-chart-body">
            <div
              v-show="tokenTrendSeries.length"
              ref="trendChartRef"
              class="usage-chart-canvas"
              @wheel="handleTrendWheel"
            ></div>
            <div v-if="!tokenTrendSeries.length" class="usage-chart-empty">
              {{ tokenTrendEmptyText }}
            </div>
          </div>
        </section>

        <section class="usage-chart-card" aria-labelledby="usage-share-title">
          <header class="usage-chart-heading">
            <div class="usage-chart-summary">
              <div class="usage-chart-title">
                <ChartPie :size="15" aria-hidden="true" />
                <h2 id="usage-share-title" class="usage-chart-label">
                  {{ usagePieTitle }}
                </h2>
              </div>
              <span class="usage-chart-detail">{{ usagePieCountLabel }}</span>
            </div>
            <div class="usage-chart-switch" role="group" aria-label="占比维度">
              <button
                v-for="item in usagePieTabs"
                :key="item.id"
                class="usage-chart-option"
                type="button"
                :aria-pressed="usagePieMode === item.id"
                @click="usagePieMode = item.id"
              >
                {{ item.label }}
              </button>
            </div>
          </header>
          <div class="usage-chart-body">
            <div
              v-show="usagePieStats.length"
              ref="providerPieRef"
              class="usage-chart-canvas"
            ></div>
            <div v-if="!usagePieStats.length" class="usage-chart-empty">
              {{ usagePieEmptyText }}
            </div>
          </div>
        </section>
      </section>

      <section class="usage-view__panel usage-view__logs">
        <div class="usage-view__section-header">
          <div>
            <h2>请求日志</h2>
            <span>
              {{
                logSearch
                  ? `当前页匹配 ${filteredPaginatedLogs.length} / ${logs.length} 条（共 ${logTotalCount} 条）`
                  : `${logTotalCount} 条记录`
              }}
            </span>
          </div>
          <div class="usage-view__section-actions">
            <label class="usage-log-search">
              <Search :size="14" aria-hidden="true" />
              <input
                v-model.trim="logSearch"
                class="usage-log-search-input"
                type="text"
                placeholder="搜索模型 / Provider / 接口…"
                aria-label="搜索当前页请求日志"
              />
              <button
                v-if="logSearch"
                class="usage-log-search-clear"
                type="button"
                aria-label="清除搜索"
                @click="logSearch = ''"
              >
                <X :size="13" />
              </button>
            </label>
            <button
              type="button"
              :disabled="pending || !logTotalCount"
              @click="exportUsageLogsCsv"
            >
              <Download :size="15" />
              <span class="usage-section-action-label">导出 CSV</span>
            </button>
          </div>
        </div>
        <div v-if="logs.length" class="usage-view__log-area">
          <div class="usage-view__table">
            <div class="usage-view__table-head">
              <span>时间</span>
              <span>应用</span>
              <span>请求接口</span>
              <span>Provider</span>
              <span>请求来源</span>
              <span>来源</span>
              <span>Session</span>
              <span>模型</span>
              <span class="usage-cell-num">输入</span>
              <span class="usage-cell-num">输出</span>
              <span class="usage-cell-num">缓存</span>
              <span class="usage-cell-num">总量</span>
              <span class="usage-cell-num">费用</span>
            </div>
            <div
              v-for="item in filteredPaginatedLogs"
              :key="item.requestId"
              class="usage-view__table-row"
            >
              <span class="usage-cell-mono">{{
                formatDateTime(item.createdAt)
              }}</span>
              <button
                type="button"
                class="usage-cell-link"
                :class="{ 'usage-cell-link-active': appType === item.appType }"
                :title="`按应用 ${formatAppName(item.appType)} 筛选`"
                @click="toggleLogFilter('appType', item.appType)"
              >
                {{ formatAppName(item.appType) }}
              </button>
              <span :title="item.requestPath">{{
                item.requestPath || "—"
              }}</span>
              <button
                type="button"
                class="usage-cell-link"
                :class="{
                  'usage-cell-link-active': providerId === item.providerId
                }"
                :title="`按 ${item.providerName} 筛选`"
                @click="toggleLogFilter('providerId', item.providerId)"
              >
                {{ item.providerName }}
              </button>
              <span :title="formatRequestSource(item)">
                {{ formatRequestSource(item) }}
              </span>
              <span>{{ formatDataSource(item.dataSource) }}</span>
              <span :title="item.sessionId || item.sessionTitle">
                {{ formatSessionLabel(item) }}
              </span>
              <button
                type="button"
                class="usage-cell-link"
                :class="{ 'usage-cell-link-active': model === item.model }"
                :title="
                  item.requestModel && item.requestModel !== item.model
                    ? `请求模型：${item.requestModel} → 上游模型：${item.model}（点击筛选）`
                    : `${item.model || '未识别模型'}（点击筛选）`
                "
                @click="item.model && toggleLogFilter('model', item.model)"
              >
                {{ item.model || "未识别模型" }}
              </button>
              <span
                class="usage-cell-num"
                :title="
                  normalizeInput(item) === null
                    ? usageMissingReason(item)
                    : undefined
                "
              >
                <TokenCount :value="normalizeInput(item)" />
              </span>
              <span
                class="usage-cell-num"
                :title="
                  item.outputTokens === null
                    ? usageMissingReason(item)
                    : undefined
                "
              >
                <TokenCount :value="item.outputTokens" />
              </span>
              <span
                class="usage-cell-num"
                :title="
                  item.cacheReadTokens === null
                    ? usageMissingReason(item)
                    : undefined
                "
              >
                <TokenCount :value="item.cacheReadTokens" />
              </span>
              <span
                class="usage-cell-num"
                :title="
                  actualTokens(item) === null
                    ? usageMissingReason(item)
                    : undefined
                "
              >
                <TokenCount :value="actualTokens(item)" />
              </span>
              <span
                class="usage-cell-num"
                :title="costCellTitle(item) || undefined"
              >
                {{ formatLogCost(item) }}
              </span>
            </div>
            <div
              v-if="logSearch && !filteredPaginatedLogs.length"
              class="usage-view__empty"
            >
              当前页没有匹配 “{{ logSearch }}” 的日志。
            </div>
          </div>
          <div class="usage-view__pager">
            <div>
              <span>
                {{ logStartIndex + 1 }}-{{ logEndIndex }} / {{ logTotalCount }}
              </span>
              <select v-model.number="logPageSize">
                <option :value="20">20 条/页</option>
                <option :value="50">50 条/页</option>
                <option :value="100">100 条/页</option>
              </select>
            </div>
            <div>
              <button
                type="button"
                :disabled="logPage <= 1"
                @click="prevLogPage"
              >
                <ChevronLeft :size="16" />
              </button>
              <span data-emphasis
                >第 {{ logPage }} / {{ totalLogPages }} 页</span
              >
              <button
                type="button"
                :disabled="logPage >= totalLogPages"
                @click="nextLogPage"
              >
                <ChevronRight :size="16" />
              </button>
            </div>
          </div>
        </div>
        <div v-else class="usage-view__empty">暂无用量日志。</div>
      </section>

      <div v-if="pricingDialogOpen" class="usage-view__modal">
        <section class="usage-view__dialog">
          <header class="usage-view__dialog-header">
            <div>
              <h2>模型费用设置</h2>
            </div>
            <button type="button" @click="closePricingDialog">
              <X :size="18" />
            </button>
          </header>

          <section class="usage-view__pricing-toolbar">
            <label class="usage-view__field">
              <span class="usage-pricing-label">人民币汇率</span>
              <input
                v-model.number="pricingDraft.exchangeRate"
                min="0"
                step="0.0001"
                type="number"
              />
            </label>
            <label class="usage-view__field">
              <span class="usage-pricing-label">搜索模型</span>
              <input
                v-model.trim="pricingSearch"
                type="text"
                placeholder="输入模型名或类别…"
              />
            </label>
            <label class="usage-view__field">
              <span class="usage-pricing-label">类型筛选</span>
              <select v-model="pricingCategoryFilter">
                <option value="all">全部类型</option>
                <option
                  v-for="option in pricingCategoryOptions"
                  :key="option.value"
                  :value="option.value"
                >
                  {{ option.label }}
                </option>
              </select>
            </label>
            <div class="usage-view__pricing-toolbar-actions">
              <label class="usage-view__pricing-export">
                <span class="usage-pricing-label">导出格式</span>
                <select v-model="pricingExportFormat">
                  <option value="json">JSON</option>
                  <option value="csv">CSV</option>
                </select>
              </label>
              <button type="button" @click="exportPricingFile">
                <Download :size="16" />
                导出模型费用
              </button>
              <button type="button" @click="openPricingImportDialog">
                <Upload :size="16" />
                导入模型费用
              </button>
              <button type="button" @click="addPricingItem">
                <Plus :size="16" />
                新增模型费用
              </button>
            </div>
          </section>
          <datalist id="usage-pricing-category-options">
            <option
              v-for="option in pricingCategoryOptions"
              :key="option.value"
              :value="option.value"
            ></option>
          </datalist>

          <section class="usage-view__pricing-list">
            <div class="usage-view__pricing-head">
              <span>模型</span>
              <span>类别</span>
              <span>单位</span>
              <span>输入/百万</span>
              <span>输出/百万</span>
              <span>缓存读/百万</span>
              <span>缓存写/百万</span>
              <span></span>
            </div>
            <div
              v-for="item in pagedPricingItems"
              :key="item.id"
              class="usage-view__pricing-row"
            >
              <template v-if="pricingEditingId === item.id">
                <input
                  v-model.trim="item.modelId"
                  placeholder="如 claude-sonnet-4"
                />
                <input
                  v-model.trim="item.modelCategory"
                  list="usage-pricing-category-options"
                  placeholder="输入或选择类别"
                />
                <select v-model="item.currency">
                  <option value="USD">$</option>
                  <option value="CNY">￥</option>
                </select>
                <input
                  v-model.number="item.inputCostPerMillion"
                  min="0"
                  step="0.000001"
                  type="number"
                />
                <input
                  v-model.number="item.outputCostPerMillion"
                  min="0"
                  step="0.000001"
                  type="number"
                />
                <input
                  v-model.number="item.cacheReadCostPerMillion"
                  min="0"
                  step="0.000001"
                  type="number"
                />
                <input
                  v-model.number="item.cacheCreationCostPerMillion"
                  min="0"
                  step="0.000001"
                  type="number"
                />
              </template>
              <template v-else>
                <span class="usage-view__pricing-value" :title="item.modelId">
                  {{ item.modelId || "未填写" }}
                </span>
                <span
                  class="usage-view__pricing-category"
                  :title="formatModelCategory(item.modelCategory)"
                >
                  {{ formatModelCategory(item.modelCategory) }}
                </span>
                <span class="usage-view__pricing-value">
                  {{ item.currency === "CNY" ? "￥" : "$" }}
                </span>
                <span class="usage-view__pricing-value">
                  {{ formatPricingAmount(item.inputCostPerMillion) }}
                </span>
                <span class="usage-view__pricing-value">
                  {{ formatPricingAmount(item.outputCostPerMillion) }}
                </span>
                <span class="usage-view__pricing-value">
                  {{ formatPricingAmount(item.cacheReadCostPerMillion) }}
                </span>
                <span class="usage-view__pricing-value">
                  {{ formatPricingAmount(item.cacheCreationCostPerMillion) }}
                </span>
              </template>
              <div class="usage-view__pricing-actions">
                <template v-if="pricingEditingId === item.id">
                  <button
                    class="usage-view__pricing-save"
                    type="button"
                    :disabled="pricingSaving"
                    @click="savePricingItem(item)"
                  >
                    <Save :size="15" />
                    保存
                  </button>
                  <button
                    type="button"
                    title="取消"
                    :disabled="pricingSaving"
                    @click="cancelPricingItem(item.id)"
                  >
                    <X :size="15" />
                  </button>
                </template>
                <template v-else>
                  <button
                    type="button"
                    title="编辑"
                    @click="editPricingItem(item.id)"
                  >
                    <Pencil :size="15" />
                  </button>
                  <button
                    type="button"
                    title="删除"
                    @click="removePricingItem(item.id)"
                  >
                    <Trash2 :size="15" />
                  </button>
                </template>
              </div>
            </div>
            <div v-if="!pricingDraft.items.length" class="usage-view__empty">
              暂无模型费用，点击新增后填写模型名和每百万 Token 单价。
            </div>
            <div
              v-else-if="!filteredPricingItems.length"
              class="usage-view__empty"
            >
              当前类型暂无模型费用。
            </div>
          </section>

          <div
            v-if="pricingDraft.items.length && filteredPricingItems.length"
            class="usage-view__pricing-pagination"
          >
            <span>
              第 {{ pricingPage }} / {{ pricingPageCount }} 页 ·
              {{ pricingPageStart }}-{{ pricingPageEnd }} /
              {{ filteredPricingItems.length }}
            </span>
            <label>
              <span>每页</span>
              <select v-model.number="pricingPageSize">
                <option
                  v-for="item in pricingPageSizeOptions"
                  :key="item"
                  :value="item"
                >
                  {{ item }}
                </option>
              </select>
            </label>
            <button
              type="button"
              :disabled="pricingPage <= 1"
              @click="prevPricingPage"
            >
              <ChevronLeft :size="15" />
            </button>
            <button
              type="button"
              :disabled="pricingPage >= pricingPageCount"
              @click="nextPricingPage"
            >
              <ChevronRight :size="15" />
            </button>
          </div>

          <p v-if="pricingError" class="usage-view__error">
            {{ pricingError }}
          </p>

          <footer class="usage-view__dialog-actions">
            <button type="button" @click="closePricingDialog">取消</button>
            <button
              type="button"
              :disabled="pricingSaving"
              @click="savePricing"
            >
              {{ pricingSaving ? "保存中..." : "保存费用配置" }}
            </button>
          </footer>
        </section>
      </div>

      <div
        v-if="pricingImportOpen"
        class="usage-view__modal usage-view__modal--stack"
      >
        <section class="usage-view__import-dialog">
          <header class="usage-view__dialog-header">
            <div>
              <p class="usage-view__eyebrow">Pricing Import</p>
              <h2>批量导入模型费用</h2>
            </div>
            <button type="button" @click="closePricingImportDialog">
              <X :size="18" />
            </button>
          </header>

          <p class="usage-view__import-tip">
            支持导入 JSON / CSV 文件，也可以直接粘贴
            JSON；同名模型会自动覆盖去重。
          </p>
          <input
            ref="pricingImportFileRef"
            class="usage-view__file-input"
            type="file"
            accept=".json,.csv,application/json,text/csv"
            @change="importPricingFile"
          />
          <div class="usage-view__import-file">
            <button type="button" @click="selectPricingImportFile">
              <Upload :size="15" />
              选择 JSON/CSV 文件
            </button>
            <span>CSV 使用导出的表头即可再次导入。</span>
          </div>
          <textarea
            v-model="pricingImportText"
            class="usage-view__import-textarea"
            :placeholder="pricingImportPlaceholder"
            spellcheck="false"
          ></textarea>
          <p v-if="pricingImportMessage" class="usage-view__import-success">
            {{ pricingImportMessage }}
          </p>
          <p v-if="pricingError" class="usage-view__error">
            {{ pricingError }}
          </p>

          <footer class="usage-view__dialog-actions">
            <button type="button" @click="clearPricingImport">清空</button>
            <button type="button" @click="closePricingImportDialog">
              取消
            </button>
            <button type="button" @click="importPricingJson">
              <Upload :size="15" />
              导入粘贴 JSON
            </button>
          </footer>
        </section>
      </div>
    </div>
  </section>
</template>

<script setup>
import ThemeSlot from "@/components/ThemeSlot.vue"
import { activeThemeId, getThemeChartPalette } from "@/themes"
import {
  BarChart,
  LineChart,
  PieChart as EchartsPieChart
} from "echarts/charts"
import {
  GridComponent,
  LegendComponent,
  TitleComponent,
  TooltipComponent
} from "echarts/components"
import * as echarts from "echarts/core"
import { CanvasRenderer } from "echarts/renderers"
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue"
import {
  BarChart3,
  ChartNoAxesCombined,
  ChartPie,
  ChevronLeft,
  ChevronRight,
  Download,
  Pencil,
  Plus,
  RefreshCw,
  Save,
  Search,
  Settings,
  Trash2,
  Upload,
  X
} from "lucide-vue-next"
import { systemApi, usageApi } from "@/api"
import TokenCount from "@/components/TokenCount.vue"
import { formatTokenCount, formatTokenCountParts } from "@/utils/formatters"
import { createMessage } from "@/utils/message"
import { getFontSize } from "@/utils/typography"
import UsageOverview from "./UsageOverview.vue"

echarts.use([
  BarChart,
  LineChart,
  EchartsPieChart,
  GridComponent,
  LegendComponent,
  TitleComponent,
  TooltipComponent,
  CanvasRenderer
])

const props = defineProps({
  usage: {
    type: Object,
    default: () => ({})
  }
})

const usageSearchParams = new URLSearchParams(window.location.search)
const isReportExportWindow = usageSearchParams.get("export") === "usage-report"
const pending = ref(false)
const syncing = ref(false)
const reportExporting = ref(false)
const pricingSaving = ref(false)
const pageLoading = computed(() => pending.value && !isReportExportWindow)
const stats = ref(props.usage || {})
const rangeType = ref(usageSearchParams.get("rangeType") || "today")
const dateTimeRangePickerRef = ref(null)
const dateTimeRange = ref(createInitialDateTimeRange())
const appType = ref(usageSearchParams.get("appType") || "all")
const providerId = ref(usageSearchParams.get("providerId") || "all")
const requestSource = ref(usageSearchParams.get("requestSource") || "all")
const model = ref(usageSearchParams.get("model") || "all")
const displayCurrency = ref(usageSearchParams.get("displayCurrency") || "USD")
const logPage = ref(1)
const logPageSize = ref(20)
const logSearch = ref("")
const pricingDialogOpen = ref(false)
const pricingError = ref("")
const pricingDraft = ref(createEmptyPricingConfig())
const pricingEditingId = ref("")
const pricingCategoryFilter = ref("all")
const pricingSearch = ref("")
const pricingImportOpen = ref(false)
const pricingImportText = ref("")
const pricingImportMessage = ref("")
const pricingExportFormat = ref("json")
const pricingImportFileRef = ref(null)
const pricingPage = ref(1)
const pricingPageSize = ref(8)
const tokenTrendMode = ref("model")
const usagePieMode = ref("provider")
const trendModeOverride = ref("")
const usageReportRef = ref(null)
const trendChartRef = ref(null)
const providerPieRef = ref(null)
let trendChart = null
let providerPie = null
let usageSyncTimer = null
const trendModeLevels = ["day", "hour", "minute"]
const pricingPageSizeOptions = [8, 12, 20, 50]
const pricingImportPlaceholder = `[
  {
    "modelId": "gpt-5.5",
    "modelCategory": "OpenAI",
    "currency": "USD",
    "inputCostPerMillion": 5,
    "outputCostPerMillion": 30,
    "cacheReadCostPerMillion": 0.5,
    "cacheCreationCostPerMillion": 0
  }
]`
const pricingCsvHeaders = [
  "modelId",
  "modelCategory",
  "currency",
  "inputCostPerMillion",
  "outputCostPerMillion",
  "cacheReadCostPerMillion",
  "cacheCreationCostPerMillion"
]
const usageLogCsvColumns = [
  ["时间", (item) => formatExportDateTime(item.createdAt)],
  ["应用", (item) => formatAppName(item.appType)],
  ["请求接口", (item) => item.requestPath],
  ["Provider", (item) => item.providerName],
  ["请求来源", (item) => formatRequestSource(item)],
  ["来源", (item) => formatDataSource(item.dataSource)],
  ["Session", (item) => formatSessionLabel(item)],
  ["模型", (item) => item.model || "未识别模型"],
  ["输入", (item) => normalizeInput(item)],
  ["输出", (item) => item.outputTokens],
  ["缓存", (item) => item.cacheReadTokens],
  ["总量", (item) => actualTokens(item)],
  // 数值列保留空值和原始金额，币种单列，方便表格筛选和求和。
  ["费用", (item) => costInDisplayCurrency(item.totalCostUsd)],
  ["费用币种", () => displayCurrency.value],
  ["积分", (item) => item.credits ?? ""],
  ["费用缺失原因", (item) => costMissingLabel(item)]
]
const defaultDateTimeRange = [
  new Date(2000, 0, 1, 0, 0, 0),
  new Date(2000, 0, 1, 23, 59, 59)
]
const dateTimeShortcuts = [
  {
    text: "当天",
    value: () => createPresetDateTimeRange("today")
  },
  {
    text: "最近一周",
    value: () => createPresetDateTimeRange("week")
  },
  {
    text: "最近一个月",
    value: () => createPresetDateTimeRange("month")
  },
  {
    text: "全部时间",
    value: null,
    onClick: () => {
      dateTimeRange.value = []
      closeDateTimeRangePicker()
    }
  }
]

const summary = computed(() => stats.value.summary || createEmptySummary())
const pricingConfig = computed(
  () => stats.value.pricingConfig || createEmptyPricingConfig()
)
const exchangeRate = computed(() =>
  Number(pricingConfig.value.exchangeRate || 7.2)
)
const displayCurrencyLabel = computed(() =>
  displayCurrency.value === "CNY" ? "人民币显示" : "美元显示"
)
const providerStats = computed(() => stats.value.providerStats || [])
const modelStats = computed(() => stats.value.modelStats || [])
const trendStats = computed(() => stats.value.trends || [])
// 周期已显示在标题旁，筛选按钮只统计其他已选维度。
const activeOverviewFilterCount = computed(
  () =>
    [appType.value, providerId.value, requestSource.value, model.value].filter(
      (value) => value !== "all"
    ).length
)
const activeOverviewFilters = computed(() => {
  const chips = []
  if (appType.value !== "all") {
    chips.push({
      key: "appType",
      label: "应用",
      valueLabel: formatAppName(appType.value)
    })
  }
  if (providerId.value !== "all") {
    chips.push({
      key: "providerId",
      label: "Provider",
      valueLabel: selectedProviderLabel.value
    })
  }
  if (requestSource.value !== "all") {
    chips.push({
      key: "requestSource",
      label: "请求来源",
      valueLabel: formatRequestSourceOption(requestSource.value)
    })
  }
  if (model.value !== "all") {
    chips.push({
      key: "model",
      label: "模型",
      valueLabel: model.value
    })
  }
  return chips
})
const trendGranularityTabs = [
  { id: "auto", label: "自动" },
  { id: "day", label: "按天" },
  { id: "hour", label: "按时" },
  { id: "minute", label: "按分" }
]
const trendGranularitySelection = computed(
  () => trendModeOverride.value || "auto"
)
// 周期下拉和日期筛选共用一个范围，自定义日期在下拉中单独显示。
const overviewPeriod = computed(() => {
  const [start, end] = dateTimeRange.value || []
  if (!start || !end) return "all"
  return (
    ["today", "week", "30d"].find((period) => {
      const [first, last] = createPresetDateTimeRange(period)
      return +start === +first && Math.abs(end - last) < 1000
    }) || "custom"
  )
})
const tokenTrendTabs = [
  { id: "model", label: "模型" },
  { id: "provider", label: "Provider" }
]
const usagePieTabs = [
  { id: "provider", label: "Provider" },
  { id: "model", label: "模型" }
]
const modelPieStats = computed(() => {
  const groups = new Map()

  for (const item of modelStats.value) {
    const name = item.model || "未识别模型"

    if (!groups.has(name)) {
      groups.set(name, {
        name,
        value: null
      })
    }

    if (item.actualTokens != null) {
      const group = groups.get(name)
      group.value = (group.value ?? 0) + item.actualTokens
    }
  }

  return Array.from(groups.values()).sort(
    (left, right) => right.value - left.value
  )
})
const usagePieStats = computed(() =>
  usagePieMode.value === "provider"
    ? providerStats.value.map((item) => ({
        name: item.providerName,
        value: item.actualTokens
      }))
    : modelPieStats.value
)
const usagePieTitle = computed(() =>
  usagePieMode.value === "provider" ? "Provider 占比" : "模型占比统计"
)
const usagePieCountLabel = computed(() =>
  usagePieMode.value === "provider"
    ? `${providerStats.value.length} 个来源`
    : `${modelPieStats.value.length} 个模型`
)
const usagePieEmptyText = computed(() =>
  usagePieMode.value === "provider" ? "暂无 Provider 占比。" : "暂无模型占比。"
)
const isSingleDayTrendRange = computed(() => {
  const [start, end] = dateTimeRange.value || []

  return start && end && start.toDateString() === end.toDateString()
})
const trendMode = computed(() => {
  if (trendModeOverride.value) {
    return trendModeOverride.value
  }

  return isSingleDayTrendRange.value ? "hour" : "day"
})
const trendLabel = computed(() => {
  if (trendMode.value === "minute") {
    return `${trendStats.value.length} 个分钟`
  }

  return trendMode.value === "hour"
    ? `${trendStats.value.length} 个小时`
    : `${trendStats.value.length} 个本地日`
})
const logs = computed(() => stats.value.logs || [])
const logTotalCount = computed(() => Number(stats.value.logTotalCount || 0))
const modelTrendSeries = computed(() => stats.value.trendSeries?.models || [])
const providerTrendSeries = computed(
  () => stats.value.trendSeries?.providers || []
)
const tokenTrendSeries = computed(() =>
  tokenTrendMode.value === "provider"
    ? providerTrendSeries.value
    : modelTrendSeries.value
)
const tokenTrendLabel = computed(
  () =>
    `${tokenTrendSeries.value.length} 个${
      tokenTrendMode.value === "provider" ? "来源" : "模型"
    } · ${trendLabel.value}`
)
const tokenTrendEmptyText = computed(() =>
  tokenTrendMode.value === "provider"
    ? "暂无 Provider 用量趋势。"
    : "暂无模型用量趋势。"
)
const totalLogPages = computed(() =>
  Math.max(1, Math.ceil(logTotalCount.value / logPageSize.value))
)
const logStartIndex = computed(() => (logPage.value - 1) * logPageSize.value)
const logEndIndex = computed(() =>
  Math.min(logStartIndex.value + logs.value.length, logTotalCount.value)
)
const paginatedLogs = computed(() => logs.value)
const filteredPaginatedLogs = computed(() => {
  const keyword = logSearch.value.trim().toLowerCase()
  if (!keyword) return paginatedLogs.value
  return paginatedLogs.value.filter((item) => {
    const haystack = [
      item.model || "",
      item.requestModel || "",
      item.providerName || "",
      item.requestPath || "",
      formatAppName(item.appType),
      formatRequestSource(item),
      item.sessionId || "",
      item.sessionTitle || ""
    ]
      .join(" ")
      .toLowerCase()
    return haystack.includes(keyword)
  })
})
const appOptions = computed(() => stats.value.filters?.appTypes || [])
const providerOptions = computed(() => stats.value.filters?.providers || [])
const requestSourceOptions = computed(
  () => stats.value.filters?.requestSources || []
)
const modelOptions = computed(() => stats.value.filters?.models || [])
const rangeTypeLabel = computed(() => {
  const [start, end] = dateTimeRange.value || []

  return start && end
    ? `${formatFilterDateTime(start)} 至 ${formatFilterDateTime(end)}`
    : "全部时间"
})
const selectedAppLabel = computed(() =>
  appType.value === "all" ? "全部应用" : formatAppName(appType.value)
)
const selectedProviderLabel = computed(() => {
  if (providerId.value === "all") {
    return "全部Provider"
  }

  return (
    providerOptions.value.find((item) => item.providerId === providerId.value)
      ?.providerName || providerId.value
  )
})
const selectedRequestSourceLabel = computed(() =>
  requestSource.value === "all"
    ? "全部请求来源"
    : formatRequestSourceOption(requestSource.value)
)
const selectedModelLabel = computed(() =>
  model.value === "all" ? "全部模型" : model.value
)
const pricingCategoryOptions = computed(() => {
  const categories = new Map()

  for (const item of pricingDraft.value.items) {
    const category = normalizeModelCategory(item.modelCategory)
    const key = category.toLowerCase()

    if (category && !categories.has(key)) {
      categories.set(key, category)
    }
  }

  return Array.from(categories.values()).map((category) => ({
    value: category,
    label: category
  }))
})
const filteredPricingItems = computed(() => {
  const keyword = pricingSearch.value.trim().toLowerCase()
  return pricingDraft.value.items.filter((item) => {
    if (item.id === pricingEditingId.value) return true
    const category = normalizeModelCategory(item.modelCategory)
    const matchCategory =
      pricingCategoryFilter.value === "all" ||
      category === pricingCategoryFilter.value
    if (!matchCategory) return false
    if (!keyword) return true
    return (
      (item.modelId || "").toLowerCase().includes(keyword) ||
      category.toLowerCase().includes(keyword)
    )
  })
})
const pricingPageCount = computed(() =>
  Math.max(
    1,
    Math.ceil(filteredPricingItems.value.length / pricingPageSize.value)
  )
)
const pricingPageStart = computed(() => {
  if (!filteredPricingItems.value.length) {
    return 0
  }

  return (pricingPage.value - 1) * pricingPageSize.value + 1
})
const pricingPageEnd = computed(() =>
  Math.min(
    pricingPage.value * pricingPageSize.value,
    filteredPricingItems.value.length
  )
)
const pagedPricingItems = computed(() => {
  if (!filteredPricingItems.value.length) {
    return []
  }

  return filteredPricingItems.value.slice(
    pricingPageStart.value - 1,
    pricingPageEnd.value
  )
})

watch(dateTimeRange, () => {
  trendModeOverride.value = ""
})

watch([dateTimeRange, appType, providerId, requestSource, model], () => {
  logPage.value = 1
  loadStats()
})

watch(
  () => props.usage,
  () => {
    if (!pending.value) {
      loadStats()
    }
  }
)

watch(logPageSize, () => {
  if (logPage.value === 1) {
    loadStats()
    return
  }

  logPage.value = 1
  loadStats()
})

watch(pricingPageSize, () => {
  pricingPage.value = 1
})

watch([pricingCategoryFilter, pricingSearch], () => {
  pricingPage.value = 1
})

watch(usagePieMode, async () => {
  await nextTick()
  renderProviderPie()
})

watch(tokenTrendMode, async () => {
  await nextTick()
  renderTrendChart()
})

watch(activeThemeId, async () => {
  await nextTick()
  renderTrendChart()
  renderProviderPie()
})

watch(
  () => filteredPricingItems.value.length,
  () => {
    if (pricingPage.value > pricingPageCount.value) {
      pricingPage.value = pricingPageCount.value
    }
  }
)

onMounted(() => {
  if (isReportExportWindow) {
    window.__usageReportReady = false
    document.body.classList.add("usage-report-exporting")
  }

  if (isReportExportWindow) {
    loadStats()
  } else {
    // 先秒开展示本地已有统计，再后台静默同步最新会话日志。
    loadStats().finally(() => {
      if (!reportExporting.value) syncUsageSilent()
    })
    usageSyncTimer = window.setInterval(() => {
      if (!pending.value && !syncing.value && !reportExporting.value) {
        loadStats()
      }
    }, 60000)
  }
  window.addEventListener("resize", resizeCharts)
})

onBeforeUnmount(() => {
  if (usageSyncTimer) {
    window.clearInterval(usageSyncTimer)
  }
  window.removeEventListener("resize", resizeCharts)
  if (isReportExportWindow) {
    document.body.classList.remove("usage-report-exporting")
  }
  trendChart?.dispose()
  providerPie?.dispose()
})

function createEmptySummary() {
  return {
    requestCount: 0,
    inputTokens: 0,
    outputTokens: 0,
    cacheReadTokens: 0,
    cacheCreationTokens: 0,
    actualTokens: 0,
    cacheHitRate: 0,
    totalCostUsd: 0
  }
}

function createEmptyPricingConfig() {
  return {
    exchangeRate: 7.2,
    items: []
  }
}

function createPricingItem(input = {}) {
  return {
    id: input.id || crypto.randomUUID(),
    modelId: input.modelId || "",
    modelCategory: normalizeModelCategory(
      input.modelCategory ?? input.category
    ),
    currency: normalizePricingCurrency(input.currency),
    inputCostPerMillion: Number(input.inputCostPerMillion || 0),
    outputCostPerMillion: Number(input.outputCostPerMillion || 0),
    cacheReadCostPerMillion: Number(input.cacheReadCostPerMillion || 0),
    cacheCreationCostPerMillion: Number(input.cacheCreationCostPerMillion || 0)
  }
}

function clonePricingConfig(input) {
  return {
    exchangeRate: Number(input?.exchangeRate || 7.2),
    items: (input?.items || []).map((item) => createPricingItem(item))
  }
}

function createPresetDateTimeRange(type) {
  if (type === "all") {
    return []
  }

  const end = new Date()
  const start = new Date()

  // 预设范围持续包含当天后续同步的日志。
  end.setHours(23, 59, 59, 999)

  if (type === "week" || type === "7d") start.setDate(start.getDate() - 6)
  else if (type === "30d") start.setDate(start.getDate() - 29)
  else if (type !== "today") start.setMonth(start.getMonth() - 1)
  start.setHours(0, 0, 0, 0)

  return [start, end]
}

function createInitialDateTimeRange() {
  const startAt = Number(usageSearchParams.get("startAt") || 0)
  const endAt = Number(usageSearchParams.get("endAt") || 0)

  if (startAt && endAt) {
    return [new Date(startAt), new Date(endAt)]
  }

  return createPresetDateTimeRange(rangeType.value)
}

function handleDateTimeRangeCalendarChange([, end]) {
  if (end) {
    closeDateTimeRangePicker()
  }
}

function closeDateTimeRangePicker() {
  // 等待组件完成内部选值，避免关闭状态被后续更新重新覆盖。
  nextTick(() => dateTimeRangePickerRef.value?.handleClose())
}

function createFilterPayload(options = {}) {
  const [start, end] = dateTimeRange.value || []

  return {
    appType: appType.value,
    providerId: providerId.value,
    requestSource: requestSource.value,
    model: model.value,
    trendMode: trendMode.value,
    logPage: options.logPage || logPage.value,
    logPageSize: options.logPageSize || logPageSize.value,
    includeAllLogs: options.includeAllLogs === true,
    includeDashboard: !isReportExportWindow && !options.includeAllLogs,
    startAt: start ? start.getTime() : 0,
    endAt: end ? end.getTime() : 0
  }
}

function handleTrendWheel(event) {
  if (!event.ctrlKey || pending.value) {
    return
  }

  event.preventDefault()

  const currentIndex = trendModeLevels.indexOf(trendMode.value)
  const nextIndex =
    event.deltaY < 0
      ? Math.min(currentIndex + 1, trendModeLevels.length - 1)
      : Math.max(currentIndex - 1, 0)
  const nextMode = trendModeLevels[nextIndex]

  if (nextMode === trendMode.value) {
    return
  }

  trendModeOverride.value = nextMode
  loadStats()
}

function resetScopedFilters() {
  providerId.value = "all"
  model.value = "all"
}

function handleOverviewPeriodChange(period) {
  trendModeOverride.value = ""
  dateTimeRange.value = createPresetDateTimeRange(period)
}

function handleSelectHeatmapDay(dateStr) {
  const parts = String(dateStr || "")
    .split("-")
    .map(Number)
  if (parts.length !== 3 || parts.some((n) => Number.isNaN(n))) return
  const [year, month, day] = parts
  const start = new Date(year, month - 1, day, 0, 0, 0, 0)
  const end = new Date(year, month - 1, day, 23, 59, 59, 999)
  trendModeOverride.value = ""
  dateTimeRange.value = [start, end]
}

function clearOverviewFilter(key) {
  if (key === "appType") {
    appType.value = "all"
    resetScopedFilters()
  } else if (key === "providerId") {
    providerId.value = "all"
  } else if (key === "requestSource") {
    requestSource.value = "all"
  } else if (key === "model") {
    model.value = "all"
  }
}

function resetAllFilters() {
  appType.value = "all"
  providerId.value = "all"
  requestSource.value = "all"
  model.value = "all"
}

function handleRankingSelect({ mode, key }) {
  if (!key) return
  if (mode === "provider") {
    providerId.value = providerId.value === key ? "all" : key
  } else if (mode === "model") {
    model.value = model.value === key ? "all" : key
  } else if (mode === "app") {
    if (appType.value === key) {
      appType.value = "all"
      resetScopedFilters()
    } else {
      appType.value = key
      resetScopedFilters()
    }
  }
}

function toggleLogFilter(field, value) {
  if (!value) return
  if (field === "appType") {
    appType.value = appType.value === value ? "all" : value
    resetScopedFilters()
  } else if (field === "providerId") {
    providerId.value = providerId.value === value ? "all" : value
  } else if (field === "model") {
    model.value = model.value === value ? "all" : value
  }
}

function setTrendGranularity(mode) {
  const next = mode === "auto" ? "" : mode
  if (trendModeOverride.value === next) return
  trendModeOverride.value = next
  loadStats()
}

function normalizeModelCategory(value) {
  return String(value || "").trim()
}

function normalizePricingCurrency(value) {
  const currency = String(value || "")
    .trim()
    .toUpperCase()

  return currency === "CNY" || currency === "RMB" || currency === "￥"
    ? "CNY"
    : "USD"
}

function prevLogPage() {
  logPage.value = Math.max(1, logPage.value - 1)
  loadStats()
}

function nextLogPage() {
  logPage.value = Math.min(totalLogPages.value, logPage.value + 1)
  loadStats()
}

function clampLogPage() {
  const nextPage = Math.min(logPage.value, totalLogPages.value)

  if (nextPage === logPage.value) {
    return false
  }

  logPage.value = nextPage
  return true
}

function prevPricingPage() {
  pricingPage.value = Math.max(1, pricingPage.value - 1)
}

function nextPricingPage() {
  pricingPage.value = Math.min(pricingPageCount.value, pricingPage.value + 1)
}

function openPricingDialog() {
  pricingDraft.value = clonePricingConfig(pricingConfig.value)
  pricingEditingId.value = ""
  pricingCategoryFilter.value = "all"
  pricingSearch.value = ""
  pricingImportOpen.value = false
  pricingImportText.value = ""
  pricingImportMessage.value = ""
  pricingPage.value = 1
  pricingError.value = ""
  pricingDialogOpen.value = true
}

function closePricingDialog() {
  pricingDialogOpen.value = false
  pricingEditingId.value = ""
  pricingError.value = ""
  pricingImportOpen.value = false
  pricingImportText.value = ""
  pricingImportMessage.value = ""
}

function selectPricingImportFile() {
  pricingImportFileRef.value?.click()
}

function openPricingImportDialog() {
  pricingImportOpen.value = true
  pricingImportText.value = ""
  pricingImportMessage.value = ""
  pricingError.value = ""
}

function closePricingImportDialog() {
  pricingImportOpen.value = false
  pricingImportText.value = ""
  pricingImportMessage.value = ""
  pricingError.value = ""
}

function clearPricingImport() {
  pricingImportText.value = ""
  pricingImportMessage.value = ""
  pricingError.value = ""
}

function addPricingItem() {
  const item = createPricingItem({
    modelCategory:
      pricingCategoryFilter.value === "all" ? "" : pricingCategoryFilter.value
  })

  pricingDraft.value.items.push(item)
  pricingEditingId.value = item.id
  pricingPage.value = pricingPageCount.value
}

function editPricingItem(id) {
  pricingEditingId.value = id
  pricingError.value = ""
}

function cancelPricingItem(id) {
  const savedItem = pricingConfig.value.items.find((item) => item.id === id)

  if (savedItem) {
    const index = pricingDraft.value.items.findIndex((item) => item.id === id)
    pricingDraft.value.items.splice(index, 1, createPricingItem(savedItem))
  } else {
    pricingDraft.value.items = pricingDraft.value.items.filter(
      (item) => item.id !== id
    )
  }

  pricingEditingId.value = ""
  pricingError.value = ""
}

async function removePricingItem(id) {
  pricingDraft.value.items = pricingDraft.value.items.filter(
    (item) => item.id !== id
  )

  if (pricingEditingId.value === id) {
    pricingEditingId.value = ""
  }

  await savePricing({ closeDialog: false })
}

function normalizePricingHeader(value) {
  return String(value || "")
    .replace(/^\uFEFF/, "")
    .trim()
    .replace(/\s+/g, "")
    .toLowerCase()
}

function pickPricingImportValue(input, keys) {
  for (const key of keys) {
    if (input?.[key] !== undefined) {
      return input[key]
    }
  }

  return 0
}

function createPricingImportItem(input = {}) {
  return createPricingItem({
    modelId:
      input.modelId || input.model_id || input.model || input.modelName || "",
    modelCategory:
      input.modelCategory ?? input.model_category ?? input.category,
    currency: input.currency || input.unit,
    inputCostPerMillion: pickPricingImportValue(input, [
      "inputCostPerMillion",
      "input_cost_per_million",
      "input"
    ]),
    outputCostPerMillion: pickPricingImportValue(input, [
      "outputCostPerMillion",
      "output_cost_per_million",
      "output"
    ]),
    cacheReadCostPerMillion: pickPricingImportValue(input, [
      "cacheReadCostPerMillion",
      "cache_read_cost_per_million",
      "cacheRead"
    ]),
    cacheCreationCostPerMillion: pickPricingImportValue(input, [
      "cacheCreationCostPerMillion",
      "cache_creation_cost_per_million",
      "cacheCreation"
    ])
  })
}

function parsePricingJsonText(text) {
  const payload = JSON.parse(text)
  const rawItems = Array.isArray(payload)
    ? payload
    : Array.isArray(payload?.items)
      ? payload.items
      : []

  return {
    exchangeRate: Number(payload?.exchangeRate || 0),
    items: rawItems
  }
}

function parseCsvRows(text) {
  const rows = []
  let row = []
  let cell = ""
  let quoted = false

  for (let index = 0; index < text.length; index += 1) {
    const char = text[index]
    const nextChar = text[index + 1]

    if (char === '"' && quoted && nextChar === '"') {
      cell += '"'
      index += 1
      continue
    }

    if (char === '"') {
      quoted = !quoted
      continue
    }

    if (char === "," && !quoted) {
      row.push(cell)
      cell = ""
      continue
    }

    if ((char === "\n" || char === "\r") && !quoted) {
      if (char === "\r" && nextChar === "\n") {
        index += 1
      }

      row.push(cell)
      rows.push(row)
      row = []
      cell = ""
      continue
    }

    cell += char
  }

  row.push(cell)
  rows.push(row)

  return rows.filter((item) => item.some((value) => String(value || "").trim()))
}

function readPricingCsvValue(row, headers, aliases) {
  for (const alias of aliases) {
    const index = headers.indexOf(normalizePricingHeader(alias))

    if (index >= 0 && row[index] !== undefined) {
      return row[index]
    }
  }

  return ""
}

function parsePricingCsvText(text) {
  const rows = parseCsvRows(text)

  if (rows.length < 2) {
    throw new Error("CSV 至少需要表头和一条模型费用")
  }

  const headers = rows[0].map((item) => normalizePricingHeader(item))

  return rows.slice(1).map((row) => ({
    modelId: readPricingCsvValue(row, headers, [
      "modelId",
      "model_id",
      "modelName",
      "model",
      "模型"
    ]),
    modelCategory: readPricingCsvValue(row, headers, [
      "modelCategory",
      "model_category",
      "category",
      "类别"
    ]),
    currency: readPricingCsvValue(row, headers, ["currency", "unit", "单位"]),
    inputCostPerMillion: readPricingCsvValue(row, headers, [
      "inputCostPerMillion",
      "input_cost_per_million",
      "input",
      "输入/百万",
      "输入"
    ]),
    outputCostPerMillion: readPricingCsvValue(row, headers, [
      "outputCostPerMillion",
      "output_cost_per_million",
      "output",
      "输出/百万",
      "输出"
    ]),
    cacheReadCostPerMillion: readPricingCsvValue(row, headers, [
      "cacheReadCostPerMillion",
      "cache_read_cost_per_million",
      "cacheRead",
      "缓存读/百万",
      "缓存读"
    ]),
    cacheCreationCostPerMillion: readPricingCsvValue(row, headers, [
      "cacheCreationCostPerMillion",
      "cache_creation_cost_per_million",
      "cacheCreation",
      "缓存写/百万",
      "缓存写"
    ])
  }))
}

function mergePricingItems(rawItems, sourceLabel, exchangeRateValue = 0) {
  if (!rawItems.length) {
    pricingError.value = "没有可导入的模型费用"
    return
  }

  pricingError.value = ""
  pricingImportMessage.value = ""

  if (exchangeRateValue > 0) {
    pricingDraft.value.exchangeRate = exchangeRateValue
  }

  const currentItems = new Map()
  const importItems = new Map()
  let duplicateCount = 0

  for (const item of pricingDraft.value.items) {
    const key = item.modelId.trim().toLowerCase()

    if (key) {
      currentItems.set(key, createPricingItem(item))
    }
  }

  for (const rawItem of rawItems) {
    const item = createPricingImportItem(rawItem)
    const key = item.modelId.trim().toLowerCase()

    if (!key) {
      pricingError.value = "导入数据中存在未填写模型名称的项目"
      return
    }

    if (importItems.has(key)) {
      duplicateCount += 1
    }

    importItems.set(key, item)
  }

  let replaceCount = 0

  for (const [key, item] of importItems) {
    if (currentItems.has(key)) {
      replaceCount += 1
    }

    currentItems.set(key, item)
  }

  pricingDraft.value.items = Array.from(currentItems.values())
  pricingCategoryFilter.value = "all"
  pricingEditingId.value = ""
  pricingPage.value = Math.max(
    1,
    Math.ceil(pricingDraft.value.items.length / pricingPageSize.value)
  )
  pricingImportText.value = ""
  pricingImportMessage.value = `${sourceLabel}已导入 ${importItems.size} 个模型，覆盖 ${replaceCount} 个，去重 ${duplicateCount} 个。`
}

function importPricingJson() {
  const text = pricingImportText.value.trim()

  pricingError.value = ""
  pricingImportMessage.value = ""

  if (!text) {
    pricingError.value = "请先粘贴模型费用 JSON"
    return
  }

  try {
    const payload = parsePricingJsonText(text)

    if (!payload.items.length) {
      pricingError.value = "JSON 必须是模型数组，或包含 items 数组"
      return
    }

    mergePricingItems(payload.items, "粘贴 JSON ", payload.exchangeRate)
  } catch (error) {
    pricingError.value =
      error instanceof SyntaxError
        ? "JSON 格式不正确"
        : error.message || "JSON 导入失败"
  }
}

async function importPricingFile(event) {
  const file = event.target.files?.[0]

  pricingError.value = ""
  pricingImportMessage.value = ""

  if (!file) {
    return
  }

  try {
    const text = await file.text()
    const fileName = file.name.toLowerCase()

    if (fileName.endsWith(".csv")) {
      mergePricingItems(parsePricingCsvText(text), "CSV 文件 ")
    } else {
      const payload = parsePricingJsonText(text)

      if (!payload.items.length) {
        pricingError.value = "JSON 文件必须是模型数组，或包含 items 数组"
        return
      }

      mergePricingItems(payload.items, "JSON 文件 ", payload.exchangeRate)
    }
  } catch (error) {
    pricingError.value =
      error instanceof SyntaxError
        ? "JSON 文件格式不正确"
        : error.message || "文件导入失败"
  } finally {
    event.target.value = ""
  }
}

function createPricingExportItem(item) {
  return {
    modelId: item.modelId.trim(),
    modelCategory: normalizeModelCategory(item.modelCategory),
    currency: item.currency,
    inputCostPerMillion: Number(item.inputCostPerMillion || 0),
    outputCostPerMillion: Number(item.outputCostPerMillion || 0),
    cacheReadCostPerMillion: Number(item.cacheReadCostPerMillion || 0),
    cacheCreationCostPerMillion: Number(item.cacheCreationCostPerMillion || 0)
  }
}

function createCsvCell(value) {
  const text = String(value ?? "")

  return /[",\r\n]/.test(text) ? `"${text.replace(/"/g, '""')}"` : text
}

function createPricingCsvText(items) {
  return [
    pricingCsvHeaders.join(","),
    ...items.map((item) =>
      pricingCsvHeaders.map((key) => createCsvCell(item[key])).join(",")
    )
  ].join("\n")
}

function createUsageLogCsvText(items) {
  return [
    usageLogCsvColumns.map(([label]) => createCsvCell(label)).join(","),
    ...items.map((item) =>
      usageLogCsvColumns
        .map(([, getter]) => createCsvCell(getter(item)))
        .join(",")
    )
  ].join("\n")
}

function createExportTimestamp() {
  const now = new Date()

  return (
    [
      now.getFullYear(),
      String(now.getMonth() + 1).padStart(2, "0"),
      String(now.getDate()).padStart(2, "0")
    ].join("") +
    `-${[
      String(now.getHours()).padStart(2, "0"),
      String(now.getMinutes()).padStart(2, "0"),
      String(now.getSeconds()).padStart(2, "0")
    ].join("")}`
  )
}

function downloadUsageFile(fileName, content, type) {
  const blob = new Blob([content], { type })
  const url = URL.createObjectURL(blob)
  const link = document.createElement("a")

  link.href = url
  link.download = fileName
  document.body.appendChild(link)
  link.click()
  link.remove()
  URL.revokeObjectURL(url)
}

function exportPricingFile() {
  const items = pricingDraft.value.items
    .filter((item) => item.modelId.trim())
    .map((item) => createPricingExportItem(item))

  if (!items.length) {
    pricingError.value = "没有可导出的模型费用"
    return
  }

  pricingError.value = ""

  if (pricingExportFormat.value === "csv") {
    downloadUsageFile(
      "model-pricing.csv",
      `\uFEFF${createPricingCsvText(items)}`,
      "text/csv;charset=utf-8"
    )
    return
  }

  downloadUsageFile(
    "model-pricing.json",
    `${JSON.stringify(
      {
        exchangeRate: Number(pricingDraft.value.exchangeRate || 7.2),
        items
      },
      null,
      2
    )}\n`,
    "application/json;charset=utf-8"
  )
}

async function exportUsageLogsCsv() {
  if (!logTotalCount.value) {
    createMessage.warning("没有可导出的请求日志。")
    return
  }

  pending.value = true

  try {
    const result = await usageApi.getUsageStats(
      createFilterPayload({ includeAllLogs: true })
    )
    const exportLogs = result?.data?.logs || []

    downloadUsageFile(
      `usage-request-logs-${createExportTimestamp()}.csv`,
      `\uFEFF${createUsageLogCsvText(exportLogs)}`,
      "text/csv;charset=utf-8"
    )
    createMessage.success(`已导出 ${exportLogs.length} 条请求日志。`)
  } finally {
    pending.value = false
  }
}

async function savePricingItem(item) {
  pricingEditingId.value = item.id

  if (await savePricing({ closeDialog: false })) {
    pricingEditingId.value = ""
  }
}

async function savePricing(options = {}) {
  const closeDialog = options.closeDialog !== false
  const exchangeRateValue = Number(pricingDraft.value.exchangeRate || 0)
  const modelNames = new Set()

  pricingError.value = ""

  if (exchangeRateValue <= 0) {
    pricingError.value = "汇率必须大于 0"
    return false
  }

  for (const item of pricingDraft.value.items) {
    const modelId = item.modelId.trim()

    if (!modelId) {
      pricingError.value = "模型名称不能为空"
      return false
    }

    if (modelNames.has(modelId.toLowerCase())) {
      pricingError.value = `模型 ${modelId} 已重复配置`
      return false
    }

    modelNames.add(modelId.toLowerCase())
  }

  pricingSaving.value = true

  try {
    await usageApi.saveUsagePricing({
      exchangeRate: exchangeRateValue,
      items: pricingDraft.value.items.map((item) => ({
        id: item.id,
        modelId: item.modelId.trim(),
        modelCategory: normalizeModelCategory(item.modelCategory),
        currency: item.currency,
        inputCostPerMillion: Number(item.inputCostPerMillion || 0),
        outputCostPerMillion: Number(item.outputCostPerMillion || 0),
        cacheReadCostPerMillion: Number(item.cacheReadCostPerMillion || 0),
        cacheCreationCostPerMillion: Number(
          item.cacheCreationCostPerMillion || 0
        )
      }))
    })
    if (closeDialog) {
      pricingDialogOpen.value = false
    }
    await loadStats()
  } catch (error) {
    pricingError.value = error.message
    return false
  } finally {
    pricingSaving.value = false
  }

  if (!closeDialog) {
    pricingDraft.value = clonePricingConfig(pricingConfig.value)
  }

  return true
}

async function loadStats() {
  pending.value = true
  if (isReportExportWindow) {
    window.__usageReportReady = false
  }

  try {
    const result = await usageApi.getUsageStats(createFilterPayload())
    stats.value = result?.data || createEmptySummary()
    if (clampLogPage()) {
      await loadStats()
      return
    }
    await nextTick()
    renderCharts()
  } finally {
    pending.value = false
    if (isReportExportWindow) {
      await nextTick()
      resizeCharts()
      await waitReportFrame()
      window.__usageReportReady = true
    }
  }
}

async function syncUsage() {
  pending.value = true
  syncing.value = true

  try {
    const result = await usageApi.syncUsage(createFilterPayload())
    stats.value = result?.data || createEmptySummary()
    if (clampLogPage()) {
      await loadStats()
      return
    }
    await nextTick()
    renderCharts()
  } finally {
    pending.value = false
    syncing.value = false
  }
}

async function syncUsageSilent() {
  if (syncing.value) return
  const payload = createFilterPayload()
  const requestKey = JSON.stringify(payload)
  syncing.value = true
  try {
    const result = await usageApi.syncUsage(payload)
    // 后台同步期间用户若已切换筛选条件，则不覆盖当前视图数据。
    if (JSON.stringify(createFilterPayload()) !== requestKey) return
    stats.value = result?.data || createEmptySummary()
    if (clampLogPage()) {
      await loadStats()
      return
    }
    await nextTick()
    renderCharts()
  } catch {
    // 后台静默同步失败时保留当前已渲染统计，避免打扰首屏查看。
  } finally {
    syncing.value = false
  }
}

function waitReportFrame() {
  return new Promise((resolve) => {
    requestAnimationFrame(() => requestAnimationFrame(resolve))
  })
}

async function createUsageReportImageData() {
  if (!usageReportRef.value) {
    throw new Error("未找到用量报告内容。")
  }

  const shouldRestoreExportClass = !document.body.classList.contains(
    "usage-report-exporting"
  )

  if (shouldRestoreExportClass) {
    document.body.classList.add("usage-report-exporting")
  }

  try {
    await nextTick()
    renderCharts()
    resizeCharts()
    await waitReportFrame()
    return await renderUsageReportCanvas()
  } finally {
    if (shouldRestoreExportClass) {
      document.body.classList.remove("usage-report-exporting")
      await nextTick()
      resizeCharts()
    }
  }
}

async function renderUsageReportCanvas() {
  const width = 1240
  const padding = 36
  const gap = 16
  const contentWidth = width - padding * 2
  const primaryLeftWidth = Math.round((contentWidth - gap) * 0.6)
  const primaryRightWidth = contentWidth - gap - primaryLeftWidth
  const primaryHeight = 282
  const insightUnit = (contentWidth - gap * 2) / 3.24
  const insightCol1 = Math.round(insightUnit * 1.24)
  const insightCol2 = Math.floor((contentWidth - gap * 2 - insightCol1) / 2)
  const insightCol3 = contentWidth - gap * 2 - insightCol1 - insightCol2
  const insightHeight = 248
  const chartWidth = (contentWidth - gap) / 2
  const chartHeight = 326
  const headerHeight = 72
  const filterHeight = 32
  const footerHeight = 26

  const overviewData = createReportOverviewData()
  const providerItems = createReportProviderItems()
  const modelItems = createReportModelItems()
  const providerListHeight = createReportListHeight(providerItems)
  const modelListHeight = createReportListHeight(modelItems)
  const listHeight = Math.max(providerListHeight, modelListHeight)
  const height =
    padding +
    headerHeight +
    12 +
    filterHeight +
    gap +
    primaryHeight +
    gap +
    insightHeight +
    gap +
    chartHeight +
    gap +
    listHeight +
    18 +
    footerHeight +
    padding
  const ratio = createExportPixelRatio(width, height)
  const canvas = document.createElement("canvas")
  const context = canvas.getContext("2d")

  if (!context) {
    throw new Error("用量报告图片画布创建失败。")
  }

  const [trendImage, pieImage] = await Promise.all([
    loadReportCanvasImage(trendChartRef.value),
    loadReportCanvasImage(providerPieRef.value)
  ])

  canvas.width = Math.ceil(width * ratio)
  canvas.height = Math.ceil(height * ratio)
  context.scale(ratio, ratio)
  context.fillStyle = REPORT_COLORS.bg
  context.fillRect(0, 0, width, height)

  let y = padding

  drawReportHeader(context, padding, y, contentWidth)
  y += headerHeight + 12

  drawReportFilters(context, padding, y, contentWidth)
  y += filterHeight + gap

  drawReportOverviewSummaryCard(
    context,
    padding,
    y,
    primaryLeftWidth,
    primaryHeight,
    overviewData
  )
  drawReportRankingCard(
    context,
    padding + primaryLeftWidth + gap,
    y,
    primaryRightWidth,
    primaryHeight,
    overviewData.topProviders
  )
  y += primaryHeight + gap

  drawReportHeatmapCard(
    context,
    padding,
    y,
    insightCol1,
    insightHeight,
    overviewData
  )
  drawReportHourCard(
    context,
    padding + insightCol1 + gap,
    y,
    insightCol2,
    insightHeight,
    overviewData
  )
  drawReportCacheGaugeCard(
    context,
    padding + insightCol1 + gap + insightCol2 + gap,
    y,
    insightCol3,
    insightHeight,
    overviewData
  )
  y += insightHeight + gap

  drawReportChart(
    context,
    padding,
    y,
    chartWidth,
    chartHeight,
    "Token 趋势",
    tokenTrendLabel.value,
    trendImage,
    tokenTrendEmptyText.value
  )
  drawReportChart(
    context,
    padding + chartWidth + gap,
    y,
    chartWidth,
    chartHeight,
    usagePieTitle.value,
    usagePieCountLabel.value,
    pieImage,
    usagePieEmptyText.value
  )
  y += chartHeight + gap

  drawReportList(
    context,
    padding,
    y,
    chartWidth,
    listHeight,
    "Provider 统计",
    `${providerStats.value.length} 个来源`,
    providerItems,
    "暂无 Provider 统计。"
  )
  drawReportList(
    context,
    padding + chartWidth + gap,
    y,
    chartWidth,
    listHeight,
    "模型统计",
    `${modelStats.value.length} 个模型`,
    modelItems,
    "暂无模型统计。"
  )
  y += listHeight + 18

  drawReportFooter(context, padding, y, contentWidth)

  return canvas.toDataURL("image/png")
}

// 导出的长图固定使用浅色语义色盘，与 src/styles/app.less 默认主题变量保持一致。
const REPORT_COLORS = {
  bg: "#f4f7fb",
  panel: "#ffffff",
  panelSoft: "#f6f8fb",
  track: "#edf2f7",
  line: "#dbe5ed",
  lineStrong: "#c8d6e0",
  text: "#14213a",
  muted: "#5f7087",
  soft: "#93a2b3",
  primary: "#2563eb",
  primarySoft: "#eff6ff",
  primaryLine: "#bfdbfe",
  success: "#17803d",
  successSoft: "#eaf8ef",
  successLine: "#a9e5bd",
  warning: "#9a6500",
  warningSoft: "#fff6df",
  warningLine: "#ffe0a3",
  orbit: ["#14b8a6", "#10bde0", "#4592f3", "#09bad8"],
  heatmap: ["#f1f5f9", "#bfdbfe", "#60a5fa", "#2563eb", "#1e40af"],
  hourBar: "#60a5fa",
  hourBarPeak: "#2563eb",
  gaugeStart: "#22bca8",
  gaugeEnd: "#0c9adb"
}
const REPORT_FONT_FAMILY =
  '"Bahnschrift", "Segoe UI Variable", "Microsoft YaHei UI", sans-serif'

function reportFont(size, weight = 400) {
  return `${weight} ${size}px ${REPORT_FONT_FAMILY}`
}

function getReportPeriodLabel() {
  return (
    {
      today: "今天",
      week: "7 天",
      "30d": "30 天",
      all: "全部",
      custom: "自定义"
    }[overviewPeriod.value] || "自定义"
  )
}

function formatReportCostAndCredits(cost, credits) {
  const hasCost = cost !== null && cost !== undefined
  const hasCredits = credits !== null && credits !== undefined
  if (hasCost && hasCredits) {
    return `${formatCost(cost)} · ${formatCredits(credits)}`
  }
  if (hasCredits) {
    return formatCredits(credits)
  }
  return formatCost(cost)
}

// 汇总与 UsageOverview.vue 保持一致的概览指标、排行、热力图和小时分布。
function createReportOverviewData() {
  const currentSummary = summary.value || {}
  const dashboard = stats.value.dashboard || {}
  const totalTokens = currentSummary.actualTokens || 0
  const requestCount = currentSummary.requestCount || 0
  const knownCostCount =
    requestCount - (currentSummary.unknownFields?.totalCostUsd || 0)
  const averageCost =
    knownCostCount > 0 && currentSummary.totalCostUsd != null
      ? currentSummary.totalCostUsd / knownCostCount
      : null
  const knownTokenCount =
    requestCount - (currentSummary.unknownFields?.actualTokens || 0)
  const averageTokens =
    knownTokenCount > 0 && currentSummary.actualTokens != null
      ? Math.round(currentSummary.actualTokens / knownTokenCount)
      : null
  const cacheSavingsUsd = dashboard.cacheSavingsUsd
  const savingsText =
    cacheSavingsUsd == null ? "未知" : `+${formatCost(cacheSavingsUsd)}`

  const topProviders = [...providerStats.value]
    .sort(
      (left, right) =>
        (right.actualTokens || 0) - (left.actualTokens || 0) ||
        (right.requestCount || 0) - (left.requestCount || 0)
    )
    .slice(0, 4)
    .map((item) => ({
      name: item.providerName || "未识别来源",
      tokens: item.actualTokens,
      requests: item.requestCount || 0,
      cost: item.totalCostUsd,
      credits: item.totalCredits,
      share:
        totalTokens && item.actualTokens != null
          ? item.actualTokens / totalTokens
          : null
    }))

  const days = Array.isArray(dashboard.days) ? dashboard.days : []
  const activeDays = days.filter((day) => day && day.requests > 0)
  const peakDay = activeDays.reduce(
    (peak, day) => (!peak || day.tokens > peak.tokens ? day : peak),
    null
  )
  const heatmapTotal = days.reduce((sum, day) => sum + (day?.tokens || 0), 0)
  const heatmapMax = peakDay?.tokens || 1
  const heatmap = Array.from({ length: 91 }, (_, index) => {
    const day = days[index]
    return {
      date: day?.date || "",
      requests: day?.requests || 0,
      tokens: day?.tokens || 0,
      level: day?.requests
        ? Math.max(1, Math.min(4, Math.ceil((day.tokens / heatmapMax) * 4)))
        : 0
    }
  })

  let streak = 0
  for (
    let index = days.length - 1;
    index >= 0 && days[index]?.requests > 0;
    index--
  ) {
    streak++
  }

  const hours = Array.from({ length: 24 }, (_, index) => ({
    requests: 0,
    tokens: 0,
    ...dashboard.hours?.[index],
    label: `${String(index).padStart(2, "0")}:00`
  }))
  const peakHour = hours.reduce(
    (peak, hour) => (hour.requests > (peak?.requests || 0) ? hour : peak),
    null
  )
  const lowHour = peakHour
    ? hours.reduce((low, hour) => (hour.requests < low.requests ? hour : low))
    : null

  return {
    summary: currentSummary,
    averageCost,
    averageTokens,
    savingsText,
    cacheRate: Math.min(1, Math.max(0, currentSummary.cacheHitRate || 0)),
    topProviders,
    activeDayCount: activeDays.length,
    peakDay,
    heatmapTotal,
    heatmap,
    streak,
    hours,
    peakHour,
    lowHour
  }
}

function drawReportHeader(context, x, y, width) {
  drawReportText(context, "MONKEY THIEF · TOKEN USAGE", x, y + 14, {
    color: REPORT_COLORS.primary,
    font: reportFont(getFontSize("xs"), 600)
  })
  const titleFont = reportFont(28, 700)
  drawReportText(context, "模型用量统计", x, y + 50, {
    color: REPORT_COLORS.text,
    font: titleFont
  })
  context.font = titleFont
  const titleWidth = context.measureText("模型用量统计").width
  const periodLabel = getReportPeriodLabel()
  const pillFont = reportFont(getFontSize("xs"), 600)
  context.font = pillFont
  const pillWidth = Math.max(52, context.measureText(periodLabel).width + 20)
  drawReportRoundRect(
    context,
    x + titleWidth + 12,
    y + 29,
    pillWidth,
    24,
    12,
    REPORT_COLORS.primarySoft,
    REPORT_COLORS.primaryLine
  )
  drawReportText(
    context,
    periodLabel,
    x + titleWidth + 12 + pillWidth / 2,
    y + 45,
    {
      align: "center",
      color: REPORT_COLORS.primary,
      font: pillFont
    }
  )

  drawReportText(
    context,
    `生成时间 ${formatDateTime(Date.now())}`,
    x + width,
    y + 28,
    {
      align: "right",
      color: REPORT_COLORS.text,
      font: reportFont(getFontSize("sm"), 500)
    }
  )
  drawReportText(
    context,
    `${displayCurrencyLabel.value} · ${formatExchangeRate(exchangeRate.value)}`,
    x + width,
    y + 50,
    {
      align: "right",
      color: REPORT_COLORS.muted,
      font: reportFont(getFontSize("xs"), 400)
    }
  )
}

function drawReportFilters(context, x, y, width) {
  const filters = [
    { text: rangeTypeLabel.value, active: overviewPeriod.value !== "all" },
    { text: selectedAppLabel.value, active: appType.value !== "all" },
    { text: selectedProviderLabel.value, active: providerId.value !== "all" },
    {
      text: selectedRequestSourceLabel.value,
      active: requestSource.value !== "all"
    },
    { text: selectedModelLabel.value, active: model.value !== "all" }
  ]
  let currentX = x
  const chipFont = reportFont(getFontSize("xs"), 500)

  for (const filter of filters) {
    const text = fitReportText(context, filter.text, 230, chipFont)
    context.font = chipFont
    const itemWidth = Math.min(254, context.measureText(text).width + 24)

    if (currentX + itemWidth > x + width) {
      break
    }

    drawReportRoundRect(
      context,
      currentX,
      y,
      itemWidth,
      28,
      14,
      filter.active ? REPORT_COLORS.primarySoft : REPORT_COLORS.panel,
      filter.active ? REPORT_COLORS.primaryLine : REPORT_COLORS.line
    )
    drawReportText(context, text, currentX + 12, y + 18, {
      color: filter.active ? REPORT_COLORS.primary : REPORT_COLORS.muted,
      font: chipFont
    })
    currentX += itemWidth + 8
  }
}

function drawReportCardHeader(context, x, y, width, title, options = {}) {
  const titleX = options.accentColor ? x + 12 : x
  if (options.accentColor) {
    drawReportRoundRect(
      context,
      x,
      y - 11,
      5,
      14,
      2.5,
      options.accentColor,
      null
    )
  }
  const titleFont = reportFont(16, 600)
  drawReportText(context, title, titleX, y, {
    color: REPORT_COLORS.text,
    font: titleFont
  })
  if (options.tag) {
    context.font = titleFont
    const tagX = titleX + context.measureText(title).width + 8
    drawReportText(context, options.tag, tagX, y, {
      color: REPORT_COLORS.muted,
      font: reportFont(getFontSize("xs"), 400)
    })
  }
  if (options.rightBadge) {
    const badge = options.rightBadge
    const badgeFont = reportFont(11, 600)
    context.font = badgeFont
    const badgeWidth = context.measureText(badge.text).width + 18
    drawReportRoundRect(
      context,
      x + width - badgeWidth,
      y - 16,
      badgeWidth,
      22,
      11,
      badge.bg,
      badge.border
    )
    drawReportText(context, badge.text, x + width - badgeWidth / 2, y - 1, {
      align: "center",
      color: badge.color,
      font: badgeFont
    })
  } else if (options.rightText) {
    drawReportText(
      context,
      fitReportText(
        context,
        options.rightText,
        width * 0.45,
        reportFont(getFontSize("xs"), 400)
      ),
      x + width,
      y,
      {
        align: "right",
        color: options.rightColor || REPORT_COLORS.muted,
        font: reportFont(getFontSize("xs"), 400)
      }
    )
  }
  drawReportLine(
    context,
    x,
    y + 15,
    x + width,
    y + 15,
    REPORT_COLORS.line,
    false
  )
}

function drawReportOverviewSummaryCard(
  context,
  x,
  y,
  width,
  height,
  overviewData
) {
  drawReportRoundRect(
    context,
    x,
    y,
    width,
    height,
    14,
    REPORT_COLORS.panel,
    REPORT_COLORS.line
  )
  drawReportCardHeader(context, x + 20, y + 30, width - 40, "用量调度全景", {
    rightText: getReportPeriodLabel()
  })

  const bodyY = y + 60
  const bodyH = height - 76
  const totalCompact = formatTokenCountParts(
    overviewData.summary.actualTokens
  ).compact

  // 左侧：总消耗量与构成
  const leftX = x + 22
  const leftW = 216
  drawReportText(context, "总消耗量", leftX, bodyY + 34, {
    color: REPORT_COLORS.muted,
    font: reportFont(getFontSize("xs"), 500)
  })
  const bigFont = reportFont(34, 700)
  const fittedTotal = fitReportText(context, totalCompact, leftW - 56, bigFont)
  drawReportText(context, fittedTotal, leftX, bodyY + 76, {
    color: REPORT_COLORS.text,
    font: bigFont
  })
  context.font = bigFont
  const bigW = context.measureText(fittedTotal).width
  drawReportText(context, "Tokens", leftX + bigW + 6, bodyY + 75, {
    color: REPORT_COLORS.muted,
    font: reportFont(getFontSize("xs"), 500)
  })
  drawReportText(
    context,
    fitReportText(
      context,
      `入 ${formatTokenCountParts(overviewData.summary.inputTokens).compact}  出 ${formatTokenCountParts(overviewData.summary.outputTokens).compact}`,
      leftW,
      reportFont(getFontSize("xs"), 500)
    ),
    leftX,
    bodyY + 104,
    {
      color: REPORT_COLORS.primary,
      font: reportFont(getFontSize("xs"), 500)
    }
  )
  drawReportText(
    context,
    `缓存 ${formatTokenCountParts(overviewData.summary.cacheReadTokens).compact}`,
    leftX,
    bodyY + 124,
    {
      color: REPORT_COLORS.primary,
      font: reportFont(getFontSize("xs"), 500)
    }
  )
  drawReportText(
    context,
    `${formatNumber(overviewData.summary.requestCount)} 次请求`,
    leftX,
    bodyY + 156,
    {
      color: REPORT_COLORS.muted,
      font: reportFont(getFontSize("xs"), 400)
    }
  )

  // 中间：刻度环视觉核心
  const orbitCx = x + Math.round(width * 0.5)
  const orbitCy = bodyY + bodyH / 2
  drawReportTokenOrbit(context, orbitCx, orbitCy, 76, totalCompact)

  // 右侧：预估支出与缓存节省
  const rightDividerX = x + width - 222
  drawReportLine(
    context,
    rightDividerX,
    bodyY + 16,
    rightDividerX,
    bodyY + bodyH - 16,
    REPORT_COLORS.line,
    false
  )
  const rightX = rightDividerX + 18
  const rightW = width - (rightX - x) - 18

  drawReportText(context, "预估支出", rightX, bodyY + 34, {
    color: REPORT_COLORS.muted,
    font: reportFont(getFontSize("xs"), 500)
  })
  drawReportText(
    context,
    fitReportText(
      context,
      formatCost(overviewData.summary.totalCostUsd),
      rightW,
      reportFont(22, 700)
    ),
    rightX,
    bodyY + 64,
    {
      color: REPORT_COLORS.text,
      font: reportFont(22, 700)
    }
  )
  drawReportText(
    context,
    fitReportText(
      context,
      `计价请求均次 ${formatCost(overviewData.averageCost)}`,
      rightW,
      reportFont(getFontSize("xs"), 400)
    ),
    rightX,
    bodyY + 86,
    {
      color: REPORT_COLORS.muted,
      font: reportFont(getFontSize("xs"), 400)
    }
  )
  if (overviewData.summary.totalCredits != null) {
    drawReportText(
      context,
      fitReportText(
        context,
        `消耗积分 ${formatCredits(overviewData.summary.totalCredits)}`,
        rightW,
        reportFont(getFontSize("xs"), 400)
      ),
      rightX,
      bodyY + 104,
      {
        color: REPORT_COLORS.muted,
        font: reportFont(getFontSize("xs"), 400)
      }
    )
  }

  const savingsY =
    overviewData.summary.totalCredits != null ? bodyY + 132 : bodyY + 120
  drawReportText(context, "缓存节省", rightX, savingsY, {
    color: REPORT_COLORS.muted,
    font: reportFont(getFontSize("xs"), 500)
  })
  drawReportText(
    context,
    fitReportText(
      context,
      overviewData.savingsText,
      rightW,
      reportFont(20, 700)
    ),
    rightX,
    savingsY + 29,
    {
      color: REPORT_COLORS.success,
      font: reportFont(20, 700)
    }
  )
  const hitText =
    overviewData.summary.cacheHitRate == null
      ? "命中率未知"
      : `${formatPercent(overviewData.summary.cacheHitRate)} 命中`
  const hitFont = reportFont(11, 600)
  context.font = hitFont
  const hitW = context.measureText(hitText).width + 14
  drawReportRoundRect(
    context,
    rightX,
    savingsY + 38,
    hitW,
    20,
    10,
    REPORT_COLORS.successSoft,
    REPORT_COLORS.successLine
  )
  drawReportText(context, hitText, rightX + hitW / 2, savingsY + 52, {
    align: "center",
    color: REPORT_COLORS.success,
    font: hitFont
  })
}

function drawReportTokenOrbit(context, cx, cy, outerRadius, centerValue) {
  const tickCount = 60
  const innerRadius = outerRadius - 22

  for (let index = 0; index < tickCount; index++) {
    const angle = (index / tickCount) * Math.PI * 2 - Math.PI / 2
    const color = sampleReportPalette(REPORT_COLORS.orbit, index / tickCount)
    const x1 = cx + Math.cos(angle) * innerRadius
    const y1 = cy + Math.sin(angle) * innerRadius
    const x2 = cx + Math.cos(angle) * outerRadius
    const y2 = cy + Math.sin(angle) * outerRadius

    context.beginPath()
    context.moveTo(x1, y1)
    context.lineTo(x2, y2)
    context.strokeStyle = color
    context.lineWidth = 2.4
    context.lineCap = "round"
    context.stroke()
  }

  context.beginPath()
  context.arc(cx, cy, innerRadius - 7, 0, Math.PI * 2)
  context.fillStyle = REPORT_COLORS.panel
  context.fill()
  context.strokeStyle = REPORT_COLORS.line
  context.lineWidth = 1
  context.stroke()

  drawReportText(
    context,
    fitReportText(
      context,
      centerValue,
      (innerRadius - 14) * 1.9,
      reportFont(19, 700)
    ),
    cx,
    cy + 3,
    {
      align: "center",
      color: REPORT_COLORS.text,
      font: reportFont(19, 700)
    }
  )
  drawReportText(context, "TOKENS", cx, cy + 20, {
    align: "center",
    color: REPORT_COLORS.muted,
    font: reportFont(10, 500)
  })
}

function drawReportRankingCard(context, x, y, width, height, topProviders) {
  drawReportRoundRect(
    context,
    x,
    y,
    width,
    height,
    14,
    REPORT_COLORS.panel,
    REPORT_COLORS.line
  )
  drawReportCardHeader(context, x + 20, y + 30, width - 40, "用量排行", {
    rightText: "Provider Top 4"
  })

  if (!topProviders.length) {
    drawReportText(context, "暂无用量记录", x + width / 2, y + height / 2 + 6, {
      align: "center",
      color: REPORT_COLORS.muted,
      font: reportFont(getFontSize("sm"), 400)
    })
  } else {
    let rowY = y + 55
    topProviders.forEach((entry, index) => {
      const rx = x + 20
      const rw = width - 40
      drawReportRoundRect(
        context,
        rx,
        rowY,
        20,
        20,
        5,
        REPORT_COLORS.primarySoft,
        null
      )
      drawReportText(context, String(index + 1), rx + 10, rowY + 14, {
        align: "center",
        color: REPORT_COLORS.primary,
        font: reportFont(12, 600)
      })
      drawReportText(
        context,
        fitReportText(context, entry.name, rw - 110, reportFont(13, 500)),
        rx + 28,
        rowY + 14,
        {
          color: REPORT_COLORS.text,
          font: reportFont(13, 500)
        }
      )
      drawReportText(
        context,
        formatTokenCountParts(entry.tokens).compact,
        rx + rw,
        rowY + 14,
        {
          align: "right",
          color: REPORT_COLORS.primary,
          font: reportFont(13, 600)
        }
      )

      drawReportRoundRect(
        context,
        rx,
        rowY + 23,
        rw,
        4.5,
        2.25,
        REPORT_COLORS.track,
        null
      )
      const fillRatio = entry.share
        ? Math.max(0.02, Math.min(1, entry.share))
        : 0
      if (fillRatio > 0) {
        drawReportRoundRect(
          context,
          rx,
          rowY + 23,
          rw * fillRatio,
          4.5,
          2.25,
          REPORT_COLORS.primary,
          null
        )
      }

      drawReportText(
        context,
        `${formatPercent(entry.share)} · ${formatNumber(entry.requests)} 次`,
        rx,
        rowY + 39,
        {
          color: REPORT_COLORS.muted,
          font: reportFont(11, 400)
        }
      )
      drawReportText(
        context,
        fitReportText(
          context,
          formatReportCostAndCredits(entry.cost, entry.credits),
          rw * 0.5,
          reportFont(11, 400)
        ),
        rx + rw,
        rowY + 39,
        {
          align: "right",
          color: REPORT_COLORS.muted,
          font: reportFont(11, 400)
        }
      )
      rowY += 45
    })
  }

  drawReportCardFooter(
    context,
    x + 20,
    y + height - 16,
    width - 40,
    `共 ${providerStats.value.length} 个来源`,
    `${formatNumber(summary.value.requestCount)} 次请求`
  )
}

function drawReportHeatmapCard(context, x, y, width, height, overviewData) {
  drawReportRoundRect(
    context,
    x,
    y,
    width,
    height,
    14,
    REPORT_COLORS.panel,
    REPORT_COLORS.line
  )
  drawReportCardHeader(context, x + 18, y + 29, width - 36, "活跃度", {
    accentColor: REPORT_COLORS.primary,
    tag: "近 91 天",
    rightBadge: {
      text: `连续 ${overviewData.streak} 天`,
      bg: REPORT_COLORS.warningSoft,
      border: REPORT_COLORS.warningLine,
      color: REPORT_COLORS.warning
    }
  })

  const cellSize = 15
  const cellGap = 3
  const gridX = x + 18
  const gridY = y + 66
  overviewData.heatmap.forEach((day, index) => {
    const col = Math.floor(index / 7)
    const row = index % 7
    drawReportRoundRect(
      context,
      gridX + col * (cellSize + cellGap),
      gridY + row * (cellSize + cellGap),
      cellSize,
      cellSize,
      3,
      REPORT_COLORS.heatmap[day.level] || REPORT_COLORS.heatmap[0],
      null
    )
  })

  const legendY = gridY + 7 * (cellSize + cellGap) + 12
  drawReportText(context, "少", gridX, legendY + 9, {
    color: REPORT_COLORS.muted,
    font: reportFont(11, 400)
  })
  REPORT_COLORS.heatmap.forEach((color, level) => {
    drawReportRoundRect(
      context,
      gridX + 20 + level * 14,
      legendY,
      10,
      10,
      2,
      color,
      null
    )
  })
  drawReportText(context, "多", gridX + 94, legendY + 9, {
    color: REPORT_COLORS.muted,
    font: reportFont(11, 400)
  })

  const statsDividerX = gridX + 13 * (cellSize + cellGap) + 12
  drawReportLine(
    context,
    statsDividerX,
    gridY + 4,
    statsDividerX,
    gridY + 126,
    REPORT_COLORS.line,
    false
  )
  const sx = statsDividerX + 14
  const sw = x + width - 18 - sx
  drawReportText(context, "近 13 周累计", sx, gridY + 18, {
    color: REPORT_COLORS.muted,
    font: reportFont(12, 400)
  })
  drawReportText(
    context,
    fitReportText(
      context,
      `${formatTokenCountParts(overviewData.heatmapTotal).compact} Tokens`,
      sw,
      reportFont(16, 700)
    ),
    sx,
    gridY + 44,
    {
      color: REPORT_COLORS.primary,
      font: reportFont(16, 700)
    }
  )
  drawReportText(context, "活跃天数", sx, gridY + 78, {
    color: REPORT_COLORS.muted,
    font: reportFont(12, 400)
  })
  drawReportText(
    context,
    `${overviewData.activeDayCount} 天`,
    sx + sw,
    gridY + 78,
    {
      align: "right",
      color: REPORT_COLORS.text,
      font: reportFont(12, 500)
    }
  )
  const peakLabel = overviewData.peakDay?.date
    ? `峰值 ${overviewData.peakDay.date.slice(5)}`
    : "峰值日"
  drawReportText(context, peakLabel, sx, gridY + 104, {
    color: REPORT_COLORS.muted,
    font: reportFont(12, 400)
  })
  drawReportText(
    context,
    overviewData.peakDay
      ? formatTokenCountParts(overviewData.peakDay.tokens).compact
      : "—",
    sx + sw,
    gridY + 104,
    {
      align: "right",
      color: REPORT_COLORS.warning,
      font: reportFont(12, 600)
    }
  )
}

function drawReportHourCard(context, x, y, width, height, overviewData) {
  drawReportRoundRect(
    context,
    x,
    y,
    width,
    height,
    14,
    REPORT_COLORS.panel,
    REPORT_COLORS.line
  )
  drawReportCardHeader(context, x + 18, y + 29, width - 36, "24 小时活跃律动", {
    accentColor: REPORT_COLORS.warning,
    rightText: `峰值 ${overviewData.peakHour?.label || "—"}`
  })

  const chartX = x + 18
  const chartW = width - 36
  const chartTop = y + 66
  const chartH = 108
  const slotW = chartW / 24
  const barW = Math.min(9, slotW * 0.56)
  const peakRequests = overviewData.peakHour?.requests || 0

  drawReportLine(
    context,
    chartX,
    chartTop + chartH,
    chartX + chartW,
    chartTop + chartH,
    REPORT_COLORS.line,
    false
  )

  overviewData.hours.forEach((hour, index) => {
    const isPeak = overviewData.peakHour === hour && hour.requests > 0
    const barH = hour.requests
      ? Math.max(8, (hour.requests / peakRequests) * (chartH - 4))
      : 4
    const bx = chartX + index * slotW + (slotW - barW) / 2
    const by = chartTop + chartH - barH
    drawReportRoundRect(
      context,
      bx,
      by,
      barW,
      barH,
      barW / 2,
      isPeak
        ? REPORT_COLORS.hourBarPeak
        : hour.requests
          ? REPORT_COLORS.hourBar
          : REPORT_COLORS.line,
      null
    )
  })

  const tickHours = [0, 6, 12, 18, 23]
  tickHours.forEach((hourIndex) => {
    const tx = chartX + hourIndex * slotW + slotW / 2
    drawReportText(
      context,
      String(hourIndex).padStart(2, "0"),
      tx,
      chartTop + chartH + 16,
      {
        align: "center",
        color: REPORT_COLORS.soft,
        font: reportFont(10, 400)
      }
    )
  })

  drawReportCardFooter(
    context,
    x + 18,
    y + height - 18,
    width - 36,
    `均次负载 ${formatTokenCountParts(overviewData.averageTokens).compact} Tokens`,
    `低谷 ${overviewData.lowHour?.label || "—"}`
  )
}

function drawReportCacheGaugeCard(context, x, y, width, height, overviewData) {
  drawReportRoundRect(
    context,
    x,
    y,
    width,
    height,
    14,
    REPORT_COLORS.panel,
    REPORT_COLORS.line
  )
  drawReportCardHeader(context, x + 18, y + 29, width - 36, "缓存效能", {
    accentColor: REPORT_COLORS.gaugeStart,
    rightText: `命中率 ${formatPercent(overviewData.summary.cacheHitRate)}`
  })

  const cx = x + width / 2
  const cy = y + 166
  const outerR = 88
  const innerR = 64
  const tickCount = 37
  const activeCount = Math.round(overviewData.cacheRate * (tickCount - 1))

  for (let index = 0; index < tickCount; index++) {
    const ratio = index / (tickCount - 1)
    const angle = Math.PI + ratio * Math.PI
    const isActive = overviewData.cacheRate > 0 && index <= activeCount
    const color = isActive
      ? sampleReportPalette(
          [REPORT_COLORS.gaugeStart, REPORT_COLORS.gaugeEnd],
          ratio
        )
      : REPORT_COLORS.line

    context.beginPath()
    context.moveTo(cx + Math.cos(angle) * innerR, cy + Math.sin(angle) * innerR)
    context.lineTo(cx + Math.cos(angle) * outerR, cy + Math.sin(angle) * outerR)
    context.strokeStyle = color
    context.lineWidth = 3
    context.lineCap = "round"
    context.stroke()
  }

  drawReportText(
    context,
    fitReportText(
      context,
      formatTokenCountParts(overviewData.summary.cacheReadTokens).compact,
      118,
      reportFont(26, 700)
    ),
    cx,
    cy - 14,
    {
      align: "center",
      color: REPORT_COLORS.text,
      font: reportFont(26, 700)
    }
  )
  drawReportText(context, "复用 Tokens", cx, cy + 8, {
    align: "center",
    color: REPORT_COLORS.muted,
    font: reportFont(12, 400)
  })

  drawReportCardFooter(
    context,
    x + 18,
    y + height - 18,
    width - 36,
    `未缓存输入 ${formatTokenCountParts(overviewData.summary.inputTokens).compact}`,
    `${overviewData.savingsText} 节省`,
    REPORT_COLORS.success
  )
}

function drawReportCardFooter(
  context,
  x,
  y,
  width,
  leftText,
  rightText,
  rightColor = REPORT_COLORS.muted
) {
  drawReportLine(
    context,
    x,
    y - 20,
    x + width,
    y - 20,
    REPORT_COLORS.line,
    true
  )
  drawReportText(
    context,
    fitReportText(context, leftText, width * 0.62, reportFont(12, 400)),
    x,
    y,
    {
      color: REPORT_COLORS.muted,
      font: reportFont(12, 400)
    }
  )
  drawReportText(
    context,
    fitReportText(context, rightText, width * 0.36, reportFont(12, 500)),
    x + width,
    y,
    {
      align: "right",
      color: rightColor,
      font: reportFont(12, 500)
    }
  )
}

function drawReportChart(
  context,
  x,
  y,
  width,
  height,
  title,
  subtitle,
  image,
  emptyText
) {
  drawReportRoundRect(
    context,
    x,
    y,
    width,
    height,
    14,
    REPORT_COLORS.panel,
    REPORT_COLORS.line
  )
  drawReportCardHeader(context, x + 20, y + 29, width - 40, title, {
    rightText: subtitle
  })

  if (image) {
    drawReportImage(context, image, x + 18, y + 58, width - 36, height - 74)
  } else {
    drawReportText(context, emptyText, x + width / 2, y + height / 2 + 12, {
      align: "center",
      color: REPORT_COLORS.muted,
      font: reportFont(getFontSize("sm"), 400)
    })
  }
}

function drawReportList(
  context,
  x,
  y,
  width,
  height,
  title,
  subtitle,
  items,
  emptyText
) {
  drawReportRoundRect(
    context,
    x,
    y,
    width,
    height,
    14,
    REPORT_COLORS.panel,
    REPORT_COLORS.line
  )
  drawReportCardHeader(context, x + 20, y + 29, width - 40, title, {
    rightText: subtitle
  })

  if (!items.length) {
    drawReportText(context, emptyText, x + width / 2, y + 96, {
      align: "center",
      color: REPORT_COLORS.muted,
      font: reportFont(getFontSize("sm"), 400)
    })
    return
  }

  let currentY = y + 58

  items.forEach((item, index) => {
    const rowX = x + 16
    const rowW = width - 32
    drawReportRoundRect(
      context,
      rowX,
      currentY,
      rowW,
      62,
      10,
      REPORT_COLORS.panelSoft,
      REPORT_COLORS.line
    )
    if (!item.isOverflow) {
      drawReportRoundRect(
        context,
        rowX + 12,
        currentY + 13,
        20,
        20,
        5,
        REPORT_COLORS.primarySoft,
        null
      )
      drawReportText(context, String(index + 1), rowX + 22, currentY + 27, {
        align: "center",
        color: REPORT_COLORS.primary,
        font: reportFont(11, 600)
      })
    }

    const titleX = item.isOverflow ? rowX + 14 : rowX + 40
    const titleMaxW = item.isOverflow ? rowW - 28 : rowW - 180
    drawReportText(
      context,
      fitReportText(context, item.title, titleMaxW, reportFont(13, 600)),
      titleX,
      currentY + 26,
      {
        color: REPORT_COLORS.text,
        font: reportFont(13, 600)
      }
    )
    drawReportText(
      context,
      fitReportText(context, item.description, titleMaxW, reportFont(11, 400)),
      titleX,
      currentY + 46,
      {
        color: REPORT_COLORS.muted,
        font: reportFont(11, 400)
      }
    )
    if (item.value) {
      drawReportText(context, item.value, rowX + rowW - 14, currentY + 26, {
        align: "right",
        color: REPORT_COLORS.primary,
        font: reportFont(14, 600)
      })
    }
    if (item.note) {
      drawReportText(context, item.note, rowX + rowW - 14, currentY + 46, {
        align: "right",
        color: REPORT_COLORS.muted,
        font: reportFont(11, 400)
      })
    }
    if (!item.isOverflow && item.share > 0) {
      const barW = Math.max(8, (rowW - 24) * Math.min(1, item.share))
      drawReportRoundRect(
        context,
        rowX + 12,
        currentY + 55,
        rowW - 24,
        3,
        1.5,
        REPORT_COLORS.track,
        null
      )
      drawReportRoundRect(
        context,
        rowX + 12,
        currentY + 55,
        barW,
        3,
        1.5,
        REPORT_COLORS.primary,
        null
      )
    }
    currentY += 70
  })
}

function drawReportFooter(context, x, y, width) {
  drawReportText(
    context,
    "Monkey Thief · 数据基于本地用量记录与当前模型定价配置生成",
    x,
    y + 12,
    {
      color: REPORT_COLORS.soft,
      font: reportFont(12, 400)
    }
  )
  drawReportText(context, rangeTypeLabel.value, x + width, y + 12, {
    align: "right",
    color: REPORT_COLORS.soft,
    font: reportFont(12, 400)
  })
}

function drawReportLine(context, x1, y1, x2, y2, color, dashed = false) {
  context.save()
  context.beginPath()
  if (dashed) {
    context.setLineDash([4, 4])
  }
  context.moveTo(x1, y1)
  context.lineTo(x2, y2)
  context.strokeStyle = color
  context.lineWidth = 1
  context.stroke()
  context.restore()
}

function sampleReportPalette(palette, ratio) {
  const clamped = Math.min(1, Math.max(0, ratio))
  const scaled = clamped * (palette.length - 1)
  const index = Math.floor(scaled)
  const nextIndex = Math.min(palette.length - 1, index + 1)
  const mix = scaled - index
  const from = parseReportHexColor(palette[index])
  const to = parseReportHexColor(palette[nextIndex])
  const red = Math.round(from[0] + (to[0] - from[0]) * mix)
  const green = Math.round(from[1] + (to[1] - from[1]) * mix)
  const blue = Math.round(from[2] + (to[2] - from[2]) * mix)
  return `rgb(${red}, ${green}, ${blue})`
}

function parseReportHexColor(hex) {
  const normalized = String(hex || "").replace("#", "")
  return [
    Number.parseInt(normalized.slice(0, 2), 16) || 0,
    Number.parseInt(normalized.slice(2, 4), 16) || 0,
    Number.parseInt(normalized.slice(4, 6), 16) || 0
  ]
}

function drawReportImage(context, image, x, y, width, height) {
  const scale = Math.min(width / image.width, height / image.height)
  const imageWidth = image.width * scale
  const imageHeight = image.height * scale

  context.drawImage(
    image,
    x + (width - imageWidth) / 2,
    y + (height - imageHeight) / 2,
    imageWidth,
    imageHeight
  )
}

function drawReportText(context, text, x, y, options = {}) {
  context.fillStyle = options.color || REPORT_COLORS.text
  context.font = options.font || reportFont(getFontSize("sm"), 400)
  context.textAlign = options.align || "left"
  context.textBaseline = "alphabetic"
  context.fillText(String(text ?? ""), x, y)
}

function drawReportRoundRect(
  context,
  x,
  y,
  width,
  height,
  radius,
  fill,
  stroke
) {
  const r = Math.min(radius, width / 2, height / 2)
  context.beginPath()
  context.moveTo(x + r, y)
  context.lineTo(x + width - r, y)
  context.quadraticCurveTo(x + width, y, x + width, y + r)
  context.lineTo(x + width, y + height - r)
  context.quadraticCurveTo(x + width, y + height, x + width - r, y + height)
  context.lineTo(x + r, y + height)
  context.quadraticCurveTo(x, y + height, x, y + height - r)
  context.lineTo(x, y + r)
  context.quadraticCurveTo(x, y, x + r, y)
  context.closePath()
  if (fill) {
    context.fillStyle = fill
    context.fill()
  }
  if (stroke) {
    context.strokeStyle = stroke
    context.lineWidth = 1
    context.stroke()
  }
}

function fitReportText(context, text, maxWidth, font) {
  const value = String(text ?? "")

  context.font = font

  if (context.measureText(value).width <= maxWidth) {
    return value
  }

  let nextValue = value

  while (
    nextValue.length > 1 &&
    context.measureText(`${nextValue}...`).width > maxWidth
  ) {
    nextValue = nextValue.slice(0, -1)
  }

  return `${nextValue}...`
}

function createReportProviderItems() {
  const totalTokens = summary.value.actualTokens || 0
  const maxItems = 20
  const sorted = [...providerStats.value].sort(
    (left, right) =>
      (right.actualTokens || 0) - (left.actualTokens || 0) ||
      (right.requestCount || 0) - (left.requestCount || 0)
  )
  const items = sorted.slice(0, maxItems).map((item) => ({
    title: item.providerName || "未识别来源",
    description: `${item.providerType || "未识别类型"} · ${formatNumber(item.requestCount)} 次请求`,
    value: formatTokenCountParts(item.actualTokens).compact,
    note: formatReportCostAndCredits(item.totalCostUsd, item.totalCredits),
    share:
      totalTokens && item.actualTokens != null
        ? item.actualTokens / totalTokens
        : 0
  }))

  if (sorted.length > maxItems) {
    items.push({
      isOverflow: true,
      title: `还有 ${sorted.length - maxItems} 个 Provider 未显示`,
      description: "可在页面筛选后导出更细的报告",
      value: "",
      note: "",
      share: 0
    })
  }

  return items
}

function createReportModelItems() {
  const totalTokens = summary.value.actualTokens || 0
  const maxItems = 20
  const sorted = [...modelStats.value].sort(
    (left, right) =>
      (right.actualTokens || 0) - (left.actualTokens || 0) ||
      (right.requestCount || 0) - (left.requestCount || 0)
  )
  const items = sorted.slice(0, maxItems).map((item) => ({
    title: item.model || "未识别模型",
    description: `${formatAppName(item.appType)} · ${item.providerName || "未识别来源"}`,
    value: formatTokenCountParts(item.actualTokens).compact,
    note: `缓存 ${formatTokenCountParts(item.cacheReadTokens).compact} · ${formatReportCostAndCredits(item.totalCostUsd, item.totalCredits)}`,
    share:
      totalTokens && item.actualTokens != null
        ? item.actualTokens / totalTokens
        : 0
  }))

  if (sorted.length > maxItems) {
    items.push({
      isOverflow: true,
      title: `还有 ${sorted.length - maxItems} 个模型未显示`,
      description: "可在页面筛选后导出更细的报告",
      value: "",
      note: "",
      share: 0
    })
  }

  return items
}

function createReportListHeight(items) {
  return items.length ? 58 + items.length * 70 + 12 : 140
}

function loadReportCanvasImage(element) {
  const canvas = element?.querySelector("canvas")

  if (!canvas) {
    return Promise.resolve(null)
  }

  return loadReportImage(canvas.toDataURL("image/png"))
}

function loadReportImage(dataUrl) {
  return new Promise((resolve, reject) => {
    const image = new Image()

    image.onload = () => resolve(image)
    image.onerror = () => reject(new Error("用量报告图表读取失败。"))
    image.src = dataUrl
  })
}

function createExportPixelRatio(width, height) {
  const pixelRatio = Math.min(window.devicePixelRatio || 1, 2)
  const maxPixels = 32000000
  const scaledPixels = width * height * pixelRatio * pixelRatio

  if (scaledPixels <= maxPixels) {
    return pixelRatio
  }

  return Math.max(1, Math.sqrt(maxPixels / (width * height)))
}

async function exportUsageReport() {
  reportExporting.value = true

  try {
    const filterPayload = createFilterPayload()
    const targetPath = await systemApi.saveFile({
      title: "保存用量报告长图",
      defaultPath: `usage-report-${createExportTimestamp()}.png`,
      filters: [{ name: "PNG 图片", extensions: ["png"] }]
    })

    if (!targetPath) {
      return
    }

    const imageData = await createUsageReportImageData()
    const result = await usageApi.exportUsageReportImage({
      targetPath,
      imageData,
      rangeType: filterPayload.startAt ? rangeType.value : "all",
      startAt: filterPayload.startAt,
      endAt: filterPayload.endAt,
      appType: appType.value,
      providerId: providerId.value,
      requestSource: requestSource.value,
      model: model.value,
      displayCurrency: displayCurrency.value,
      filters: [
        rangeTypeLabel.value,
        selectedAppLabel.value,
        selectedProviderLabel.value,
        selectedRequestSourceLabel.value,
        selectedModelLabel.value
      ]
    })

    if (!result?.data?.canceled) {
      createMessage.success("用量报告长图已导出。")
    }
  } catch (error) {
    createMessage.error(error.message || String(error))
  } finally {
    reportExporting.value = false
  }
}

function renderCharts() {
  renderTrendChart()
  renderProviderPie()
}

// 导出的长图使用浅色画布，页面内的坐标轴和图例跟随当前主题。
function getUsageChartColors() {
  if (document.body.classList.contains("usage-report-exporting")) {
    return { text: "#14213a", muted: "#5f7087", line: "#dbe5ed" }
  }

  const styles = getComputedStyle(usageReportRef.value)
  return {
    text: styles.getPropertyValue("--color-text").trim(),
    muted: styles.getPropertyValue("--color-text-muted").trim(),
    line: styles.getPropertyValue("--color-line").trim()
  }
}

function renderTrendChart() {
  if (!trendChartRef.value || !tokenTrendSeries.value.length) {
    return
  }

  trendChart = trendChart || echarts.init(trendChartRef.value)
  const colors = getUsageChartColors()
  trendChart.setOption(
    {
      textStyle: { fontSize: getFontSize() },
      color: getThemeChartPalette(),
      tooltip: {
        trigger: "axis",
        confine: true,
        textStyle: { fontSize: getFontSize() },
        formatter: (params) => {
          const items = params.filter((item) => Number(item.value) > 0)
          if (!items.length) return ""

          const rows = items.map((item) => {
            return `<div style="display:flex;align-items:center;justify-content:space-between;gap:20px"><span>${item.marker}${echarts.format.encodeHTML(item.seriesName)}</span><span>${formatTokenCount(item.value)}</span></div>`
          })
          return `${echarts.format.encodeHTML(items[0].axisValueLabel)}${rows.join("")}`
        }
      },
      grid: {
        containLabel: true,
        top: 36,
        right: 16,
        bottom: 12,
        left: 6
      },
      legend: {
        type: "scroll",
        pageTextStyle: { color: colors.muted, fontSize: getFontSize("xs") },
        top: 4,
        left: 0,
        right: 0,
        itemWidth: 10,
        itemHeight: 10,
        textStyle: {
          color: colors.muted,
          fontSize: getFontSize("xs")
        }
      },
      xAxis: {
        type: "category",
        data: trendStats.value.map((item) => item.date),
        axisTick: { show: false },
        axisLine: { lineStyle: { color: colors.line } },
        axisLabel: {
          color: colors.muted,
          fontSize: getFontSize("xs"),
          hideOverlap: true
        }
      },
      yAxis: {
        type: "value",
        splitLine: { lineStyle: { color: colors.line, type: "dashed" } },
        axisLabel: {
          color: colors.muted,
          fontSize: getFontSize("xs"),
          formatter: (value) => formatTokenCountParts(value).compact
        }
      },
      series: tokenTrendSeries.value.map((item) => ({
        name: item.name,
        type: "line",
        smooth: true,
        symbolSize: 5,
        data: item.data
      }))
    },
    { notMerge: true }
  )
}

function renderProviderPie() {
  if (!providerPieRef.value || !usagePieStats.value.length) {
    return
  }

  providerPie = providerPie || echarts.init(providerPieRef.value)
  const colors = getUsageChartColors()
  // 保留未知用量，环图只汇总已记录的 Token。
  const total = usagePieStats.value.reduce(
    (sum, item) => (item.value == null ? sum : (sum ?? 0) + item.value),
    null
  )
  providerPie.setOption(
    {
      textStyle: { fontSize: getFontSize() },
      color: getThemeChartPalette().slice(0, 5),
      title: {
        text: formatTokenCountParts(total).compact,
        subtext: summary.value.unknownFields?.actualTokens
          ? "已记录 Tokens"
          : "总 Tokens",
        left: "center",
        top: "34%",
        itemGap: 4,
        textStyle: { color: colors.text, fontSize: getFontSize("lg") },
        subtextStyle: { color: colors.muted, fontSize: getFontSize("xs") }
      },
      tooltip: {
        trigger: "item",
        confine: true,
        textStyle: { fontSize: getFontSize() },
        formatter: (item) => {
          return `${echarts.format.encodeHTML(item.name)}<br />${formatTokenCount(item.value)} Tokens · ${item.percent}%`
        }
      },
      legend: {
        type: "scroll",
        pageTextStyle: { color: colors.muted, fontSize: getFontSize("xs") },
        left: 0,
        right: 0,
        bottom: 4,
        icon: "circle",
        itemWidth: 8,
        itemHeight: 10,
        formatter: (name) => {
          return name.length > 24 ? `${name.slice(0, 24)}...` : name
        },
        textStyle: {
          color: colors.muted,
          fontSize: getFontSize("xs")
        }
      },
      series: [
        {
          type: "pie",
          bottom: 36,
          radius: ["56%", "88%"],
          label: { show: false },
          labelLine: { show: false },
          showEmptyCircle: true,
          stillShowZeroSum: false,
          emptyCircleStyle: { color: colors.line },
          data: usagePieStats.value
        }
      ]
    },
    { notMerge: true }
  )
}

function resizeCharts() {
  trendChart?.resize()
  providerPie?.resize()
}

// 统计提示区分完整总量与仅包含已知请求的小计。
function summaryCoverage(field) {
  const count = summary.value.unknownFields?.[field] || 0
  if (field === "cacheHitRate" && count) {
    return `仅按同时记录了输入和缓存的请求计算，有 ${count} 次请求缺少数据。`
  }
  return count ? `汇总已记录的数值；另有 ${count} 次请求的该项数据未知。` : ""
}

function usageMissingReason(item) {
  // 请求状态用于解释缺失用量，避免把失败或取消视为零消耗。
  if (item.state === "failed") return "请求失败，未获取完整用量"
  if (item.state === "cancelled") return "请求已取消，未获取完整用量"
  return "网关未获取完整用量"
}

function formatCredits(value) {
  const num = Number(value)
  if (!Number.isFinite(num) || num < 0) return ""
  const formatted = num.toFixed(num >= 100 ? 2 : 4).replace(/\.?0+$/, "")
  return `${formatted || "0"} 积分`
}

function formatLogCost(item) {
  const hasCost = item.totalCostUsd !== null && item.totalCostUsd !== undefined
  const hasCredits = item.credits !== null && item.credits !== undefined
  if (hasCost && hasCredits) {
    return `${formatCost(item.totalCostUsd)} · ${formatCredits(item.credits)}`
  }
  if (hasCredits) {
    return formatCredits(item.credits)
  }
  if (!hasCost) {
    return costMissingLabel(item) || "未知"
  }
  return formatCost(item.totalCostUsd)
}

function costCellTitle(item) {
  const parts = []
  const missing = costMissingLabel(item)
  if (missing && item.credits == null) parts.push(missing)
  if (item.credits != null)
    parts.push(`WorkBuddy 实际消耗 ${formatCredits(item.credits)}`)
  return parts.join(" · ")
}

function costMissingLabel(item) {
  if (item.totalCostUsd !== null) return ""
  return (
    {
      "missing-usage": "缺少用量",
      "missing-price-fields": "单价不全",
      "missing-model-price": "未配置价格"
    }[item.costMissingReason] || ""
  )
}

function normalizeInput(item) {
  if (
    item.dataSource === "service-gateway" &&
    (item.inputTokens == null || item.cacheReadTokens == null)
  )
    return null
  if (item.appType === "codex" || item.appType === "gemini") {
    return Math.max(0, item.inputTokens - item.cacheReadTokens)
  }

  return item.inputTokens
}

function actualTokens(item) {
  if (item.dataSource === "service-gateway") return item.actualTokens
  return (
    normalizeInput(item) +
    item.outputTokens +
    item.cacheReadTokens +
    item.cacheCreationTokens
  )
}

function formatNumber(value) {
  return new Intl.NumberFormat("zh-CN").format(Number(value || 0))
}

function formatPercent(value) {
  if (value === null) return "未知"
  return `${(Number(value || 0) * 100).toFixed(1)}%`
}

function costInDisplayCurrency(value) {
  if (value == null) return null
  return displayCurrency.value === "CNY"
    ? Number(value) * exchangeRate.value
    : Number(value)
}

function formatCost(value) {
  if (value === null) return "未知"
  const cost = costInDisplayCurrency(value)
  const symbol = displayCurrency.value === "CNY" ? "￥" : "$"

  if (!cost) {
    return `${symbol}0`
  }

  return `${symbol}${cost >= 1 ? cost.toFixed(2) : cost.toFixed(6)}`
}

function formatPricingAmount(value) {
  return Number(value || 0).toLocaleString("zh-CN", {
    maximumFractionDigits: 6
  })
}

function formatModelCategory(value) {
  return String(value || "").trim() || "未分类"
}

function formatExchangeRate(value) {
  return `1 $ = ￥${Number(value || 0).toFixed(4)}`
}

function formatDateTime(value) {
  if (!value) {
    return "未记录"
  }

  return new Intl.DateTimeFormat("zh-CN", {
    month: "2-digit",
    day: "2-digit",
    hour: "2-digit",
    minute: "2-digit"
  }).format(new Date(value))
}

function formatFilterDateTime(value) {
  return new Intl.DateTimeFormat("zh-CN", {
    month: "2-digit",
    day: "2-digit",
    hour: "2-digit",
    minute: "2-digit"
  }).format(new Date(value))
}

function formatExportDateTime(value) {
  return value ? new Date(value).toLocaleString("zh-CN") : "未记录"
}

function formatAppName(value) {
  const names = {
    claude: "Claude",
    "claude-desktop": "Claude Desktop",
    codex: "Codex",
    gemini: "Gemini"
  }

  return names[value] || value || "未知"
}

function formatDataSource(value) {
  const names = {
    proxy: "代理",
    "service-gateway": "共享网关",
    session_log: "Claude 日志",
    desktop_audit: "Desktop 回合结算",
    desktop_code: "Desktop Code 日志",
    codex_session: "Codex 日志",
    gemini_session: "Gemini 日志"
  }

  return names[value] || "旧数据"
}

function formatRequestSourceOption(value) {
  const names = {
    "proxy-managed": "代理接管",
    "provider-instance": "独立实例",
    "desktop-session": "Desktop 会话",
    "service-gateway": "共享网关",
    session: "会话日志"
  }

  return names[value] || value || "会话日志"
}

function formatRequestSource(item) {
  if (item.requestSource === "service-gateway") return "共享网关"
  if (item.requestSource === "desktop-session") return "Desktop 会话"
  if (item.requestSource === "provider-instance" || item.instanceProviderId) {
    return `独立实例：${
      item.instanceProviderName ||
      item.providerName ||
      item.instanceProviderId ||
      "未知 Provider"
    }`
  }

  if (item.requestSource === "proxy-managed") {
    return "代理接管"
  }

  return "会话日志"
}

function formatSessionLabel(item) {
  return item.sessionTitle || item.sessionId || "-"
}
</script>

<style scoped lang="less">
:global(body.usage-report-exporting .app-shell) {
  display: block;
  width: auto;
  height: auto;
  min-height: 0;
  transform: none;
}

:global(body.usage-report-exporting .app-sidebar) {
  display: none;
}

:global(body.usage-report-exporting .app-shell__main),
:global(body.usage-report-exporting .app-shell__content) {
  height: auto;
  min-height: 0;
  overflow: visible;
}

:global(body.usage-report-exporting .app-shell__content) {
  padding-right: 0;
}

:global(body.usage-report-exporting .usage-view) {
  height: auto;
  min-height: 0;
  overflow: visible;
  padding-right: 0;
}

:global(body.usage-report-exporting .usage-view__toolbar) {
  position: static;
  margin-right: 0;
}

:global(body.usage-report-exporting .usage-view__report-button) {
  display: none;
}

:global(body.usage-report-exporting .usage-view__logs) {
  display: none;
}

.usage-workspace {
  position: relative;
  height: 100%;
  min-height: 0;

  .usage-view-loading {
    position: absolute;
    inset: 0;
    z-index: 34;
    display: flex;
    align-items: center;
    justify-content: center;
    border-radius: 12px;
    background: color-mix(in srgb, var(--color-page) 70%, transparent);
    backdrop-filter: blur(2px);

    .usage-view-loading-content {
      display: inline-flex;
      min-height: 52px;
      align-items: center;
      gap: 10px;
      padding: 0 18px;
      border: 1px solid var(--color-line);
      border-radius: 12px;
      background: color-mix(in srgb, var(--color-panel) 96%, transparent);
      box-shadow: var(--shadow-panel);
      color: var(--color-text);
      font-size: var(--font-size-base);
      line-height: 1.4;

      .usage-view-loading-icon {
        flex: none;
        color: var(--color-primary);
        animation: usage-loading-spin 0.8s linear infinite;

        @media (prefers-reduced-motion: reduce) {
          animation: none;
        }
      }
    }
  }
}

.usage-view {
  position: relative;
  display: flex;
  height: 100%;
  min-height: 0;
  flex-direction: column;
  gap: 12px;
  overflow-x: hidden;
  overflow-y: auto;
  scrollbar-gutter: stable;
  padding-right: 4px;
  color: var(--color-text);

  &.usage-view-loading-active {
    overflow-y: hidden;
  }

  .usage-desktop-note {
    max-width: 45rem;
    margin: 8px 0 0;
    color: var(--color-text-muted);
    font-size: var(--font-size-xs);
    line-height: 1.5;
  }

  :deep(.token-count) {
    font-size: inherit;
  }

  :deep(.token-count-exact) {
    font-size: var(--font-size-xs);
  }

  &__toolbar {
    position: sticky;
    top: 0;
    z-index: 5;
    display: flex;
    flex: none;
    align-items: center;
    justify-content: space-between;
    gap: 18px;
    margin-right: -4px;
    padding: 0 0 10px;
    border-bottom: 1px solid var(--color-line);
    background: var(--color-page);
  }

  &__eyebrow {
    margin: 0 0 5px;
    color: var(--color-text-soft);
    font-size: var(--font-size-xs);
    letter-spacing: 0.14em;
    text-transform: uppercase;
  }

  &__title-group {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 12px;
    min-width: 0;
  }

  &__sync-badge {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    height: 24px;
    padding: 0 9px;
    border: 1px solid var(--color-line);
    border-radius: 999px;
    background: var(--color-panel-soft);
    color: var(--color-text-muted);
    font-size: var(--font-size-xs);
  }

  .usage-icon-spinning {
    animation: usage-loading-spin 0.85s linear infinite;
  }

  &__toolbar h1 {
    margin: 0;
    font-size: var(--font-size-xl);
    line-height: 1.2;
  }

  &__actions {
    display: flex;
    flex: none;
    align-items: center;
    gap: 8px;
  }

  &__currency-switch {
    display: inline-flex;
    align-items: center;
    padding: 2px;
    border: 1px solid var(--color-line);
    border-radius: 8px;
    background: var(--color-panel-soft);

    .usage-currency-option {
      height: 30px;
      padding: 0 10px;
      border: 1px solid transparent;
      border-radius: 6px;
      background: transparent;
      color: var(--color-text-muted);
      font-size: var(--font-size-sm);
      cursor: pointer;
      transition:
        color 0.15s ease,
        background-color 0.15s ease,
        border-color 0.15s ease;

      &:hover {
        color: var(--color-primary);
      }

      &[aria-pressed="true"] {
        border-color: var(--color-line);
        background: var(--color-panel);
        color: var(--color-text);
        font-weight: 500;
        box-shadow: 0 1px 2px rgba(15, 23, 42, 0.05);
      }
    }
  }

  &__actions > button,
  &__currency select,
  &__field input,
  &__field select,
  &__pricing-export select,
  &__pricing-row input,
  &__pricing-row select,
  &__pricing-pagination select {
    height: 36px;
    border: 1px solid var(--color-line);
    border-radius: 8px;
    background: var(--color-panel-soft);
    color: var(--color-text);
    cursor: pointer;
    font-size: var(--font-size-sm);
  }

  &__actions > button {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 0 12px;
    transition:
      border-color 0.15s ease,
      background-color 0.15s ease,
      color 0.15s ease;

    &:hover:not(:disabled) {
      border-color: var(--color-info-line, var(--color-primary));
      color: var(--color-primary);
    }

    &.usage-view__primary-button {
      border-color: var(--color-primary-solid);
      background: var(--color-primary-solid);
      color: #fff;

      &:hover:not(:disabled) {
        opacity: 0.92;
        color: #fff;
      }
    }
  }

  &__currency {
    display: flex;
    align-items: center;
    gap: 6px;
    color: var(--color-text-muted);
    font-size: var(--font-size-sm);
  }

  &__currency select {
    width: 104px;
    padding: 0 9px;
    color: var(--color-text);
  }

  &__actions button:disabled {
    cursor: not-allowed;
    opacity: 0.56;
  }

  .usage-action-label,
  .usage-currency-label,
  .usage-section-action-label {
    position: relative;
    line-height: 1;
  }

  .usage-action-label {
    top: 1.25px;
  }

  .usage-currency-label {
    top: 2.5px;
  }

  .usage-section-action-label {
    top: 1.5px;
  }

  &__filters {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    align-items: flex-end;
    gap: 8px;
    padding: 10px 0 12px;
    border-bottom: 1px solid var(--color-line);

    .usage-filter-range {
      grid-column: 1 / -1;
    }

    .usage-view__field select {
      height: 30px;
      padding: 0 5px;
      font-size: var(--font-size-xs);
    }
  }

  &__field {
    display: flex;
    min-width: 0;
    flex-direction: column;
    gap: 6px;
  }

  &__field span:not([data-emphasis]) {
    color: var(--color-text-muted);
    font-size: var(--font-size-xs);
  }

  &__field select {
    width: 100%;
    min-width: 0;
    padding: 0 10px;
    color: var(--color-text);
  }

  &__field input {
    min-width: 0;
    padding: 0 10px;
    color: var(--color-text);
  }

  &__field :deep(.el-date-editor.el-input__wrapper) {
    width: 100%;
    height: 36px;
    min-width: 0;
    border-radius: 8px;
    background: var(--color-panel);
    box-shadow: 0 0 0 1px var(--color-line) inset;
  }

  &__field :deep(.el-date-editor.el-input__wrapper.is-focus) {
    box-shadow: 0 0 0 1px var(--color-primary) inset;
  }

  &__field :deep(.el-range-input) {
    color: var(--color-text);
    font-size: var(--font-size-sm);
  }

  &__field :deep(.el-range-separator) {
    flex: none;
    color: var(--color-text-muted);
    font-size: var(--font-size-sm);
  }

  &__panel {
    border: 1px solid var(--color-line);
    border-radius: 8px;
    background: var(--color-panel);
  }

  .usage-view__chart-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    flex: none;
    gap: 14px;

    .usage-chart-card {
      min-width: 0;
      padding: 15px 16px 13px;
      border: 1px solid var(--color-line);
      border-radius: 12px;
      background: var(--color-panel);

      .usage-chart-heading {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        justify-content: space-between;
        gap: 8px;
        padding-bottom: 10px;
        border-bottom: 1px solid var(--color-line);

        .usage-chart-summary {
          display: flex;
          min-width: 0;
          flex-direction: column;
          gap: 3px;

          .usage-chart-title {
            display: flex;
            align-items: center;
            gap: 6px;
            color: var(--color-primary);

            .usage-chart-label {
              margin: 0;
              color: var(--color-text);
              font-size: 15px;
              line-height: 20px;
            }
          }

          .usage-chart-detail {
            color: var(--color-text-muted);
            font-size: var(--font-size-xs);
            font-variant-numeric: tabular-nums;
          }
        }

        .usage-chart-controls {
          display: inline-flex;
          flex-wrap: wrap;
          align-items: center;
          gap: 6px;
        }

        .usage-chart-switch {
          display: inline-flex;
          padding: 3px;
          border: 1px solid var(--color-line);
          border-radius: 7px;
          background: var(--color-panel-soft);

          .usage-chart-option {
            min-height: 26px;
            padding: 0 8px;
            border: 1px solid transparent;
            border-radius: 5px;
            background: transparent;
            color: var(--color-text-muted);
            font: inherit;
            font-size: var(--font-size-xs);
            cursor: pointer;

            &[aria-pressed="true"] {
              border-color: var(--color-line);
              background: var(--color-panel);
              color: var(--color-text);
            }

            &:hover {
              color: var(--color-primary);
            }
          }
        }
      }

      .usage-chart-body {
        min-width: 0;
        padding-top: 8px;

        .usage-chart-canvas,
        .usage-chart-empty {
          width: 100%;
          height: 240px;
        }

        .usage-chart-empty {
          display: grid;
          place-items: center;
          color: var(--color-text-muted);
          font-size: var(--font-size-xs);
        }
      }
    }
  }

  &__section-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }

  &__section-header h2 {
    margin: 0 0 4px;
    font-size: var(--font-size-lg);
    line-height: 1.25;
  }

  &__section-header span:not([data-emphasis]) {
    color: var(--color-text-muted);
    font-size: var(--font-size-sm);
  }

  &__section-actions {
    display: flex;
    align-items: center;
    gap: 8px;

    .usage-log-search {
      display: inline-flex;
      align-items: center;
      gap: 6px;
      height: 32px;
      width: 230px;
      padding: 0 8px 0 10px;
      border: 1px solid var(--color-line);
      border-radius: 8px;
      background: var(--color-panel-soft);
      color: var(--color-text-muted);

      &:focus-within {
        border-color: var(--color-primary);
        background: var(--color-panel);
      }

      .usage-log-search-input {
        position: relative;
        top: 2.5px;
        flex: 1;
        min-width: 0;
        border: 0;
        background: transparent;
        color: var(--color-text);
        font: inherit;
        font-size: var(--font-size-xs);
        outline: none;
      }

      .usage-log-search-clear {
        display: inline-flex;
        width: 18px;
        height: 18px;
        padding: 0;
        border: 0;
        border-radius: 50%;
        background: transparent;
        color: var(--color-text-muted);

        &:hover {
          background: var(--color-line);
          color: var(--color-text);
        }
      }
    }
  }

  &__section-actions button {
    display: inline-flex;
    height: 32px;
    align-items: center;
    justify-content: center;
    gap: 6px;
    padding: 0 10px;
    border: 1px solid var(--color-line);
    border-radius: 8px;
    background: var(--color-panel-soft);
    color: var(--color-primary);
    cursor: pointer;
    font-size: var(--font-size-sm);
  }

  &__section-actions button:disabled {
    cursor: not-allowed;
    opacity: 0.5;
  }

  &__panel {
    display: flex;
    min-height: 0;
    flex-direction: column;
    gap: 12px;
    overflow: hidden;
    padding: 14px;
  }

  &__logs {
    flex: none;
    min-height: 360px;
  }

  &__log-area {
    display: flex;
    min-height: 0;
    flex-direction: column;
    gap: 10px;
  }

  &__table {
    display: flex;
    min-height: 0;
    flex-direction: column;
    overflow: auto;
    border: 1px solid var(--color-line);
    border-radius: 8px;
  }

  &__table-head,
  &__table-row {
    display: grid;
    grid-template-columns:
      100px 72px 160px 150px 150px 92px 130px minmax(160px, 1fr)
      86px 86px 86px 92px 92px;
    min-width: 1600px;
    gap: 10px;
    align-items: center;
    min-height: 34px;
    padding: 0 10px;
    border-bottom: 1px solid var(--color-line);
    font-size: var(--font-size-sm);
  }

  &__table-head {
    position: sticky;
    top: 0;
    z-index: 1;
    background: var(--color-panel-soft);
    color: var(--color-text-muted);
  }

  &__table-row {
    background: var(--color-panel);
    transition: background-color 0.12s ease;

    &:hover {
      background: var(--color-panel-soft);
    }
  }

  &__table-row:last-child {
    border-bottom: 0;
  }

  &__table-head .usage-cell-num,
  &__table-row .usage-cell-num {
    justify-self: end;
    text-align: right;
    font-variant-numeric: tabular-nums;
  }

  &__table-row .usage-cell-mono {
    font-variant-numeric: tabular-nums;
    color: var(--color-text-muted);
  }

  &__table-row .usage-cell-link {
    overflow: hidden;
    min-width: 0;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--color-text);
    font: inherit;
    text-align: left;
    text-overflow: ellipsis;
    white-space: nowrap;
    cursor: pointer;

    &:hover,
    &.usage-cell-link-active {
      color: var(--color-primary);
      text-decoration: underline;
      text-underline-offset: 2px;
    }
  }

  &__table-row span:not([data-emphasis]) {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  &__pager {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    color: var(--color-text-muted);
    font-size: var(--font-size-sm);
  }

  &__pager div {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  &__pager select {
    height: 32px;
    border: 1px solid var(--color-line);
    border-radius: 8px;
    background: var(--color-panel-soft);
    color: var(--color-text);
    cursor: pointer;
    font-size: var(--font-size-sm);
    padding: 0 8px;
  }

  &__pager button {
    display: inline-flex;
    width: 32px;
    height: 32px;
    align-items: center;
    justify-content: center;
    border: 1px solid var(--color-line);
    border-radius: 8px;
    background: var(--color-panel-soft);
    color: var(--color-primary);
    cursor: pointer;
  }

  &__pager button:disabled {
    cursor: not-allowed;
    opacity: 0.48;
  }

  &__pager [data-emphasis] {
    color: var(--color-text);
    font-size: var(--font-size-sm);
    white-space: nowrap;
  }

  &__empty {
    display: grid;
    flex: 1;
    min-height: 110px;
    place-items: center;
    border: 1px dashed var(--color-line);
    border-radius: 8px;
    color: var(--color-text-muted);
    font-size: var(--font-size-base);
  }

  &__modal {
    position: fixed;
    inset: 0;
    z-index: 30;
    display: grid;
    place-items: center;
    background: rgba(15, 28, 46, 0.34);
  }

  &__modal--stack {
    z-index: 32;
  }

  &__dialog {
    display: flex;
    width: 1120px;
    max-width: calc(100vw - 32px);
    max-height: min(680px, calc(100dvh - 32px));
    flex-direction: column;
    gap: 14px;
    padding: 18px;
    border: 1px solid var(--color-line);
    border-radius: 10px;
    background: var(--color-panel);
    box-shadow: 0 24px 70px rgba(15, 28, 46, 0.24);
  }

  &__import-dialog {
    display: flex;
    width: 720px;
    max-height: 620px;
    flex-direction: column;
    gap: 14px;
    padding: 18px;
    border: 1px solid var(--color-line);
    border-radius: 10px;
    background: var(--color-panel);
    box-shadow: 0 24px 70px rgba(15, 28, 46, 0.24);
  }

  &__dialog-header,
  &__dialog-actions,
  &__pricing-toolbar {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }

  &__dialog-header h2 {
    margin: 0;
    font-size: var(--font-size-xl);
  }

  &__dialog-header button,
  &__pricing-toolbar button,
  &__dialog-actions button,
  &__pricing-row button,
  &__pricing-pagination button {
    display: inline-flex;
    height: 34px;
    align-items: center;
    justify-content: center;
    gap: 6px;
    border: 1px solid var(--color-line);
    border-radius: 8px;
    background: var(--color-panel-soft);
    color: var(--color-primary);
    cursor: pointer;
    font-size: var(--font-size-sm);
    white-space: nowrap;
  }

  &__dialog-header button,
  &__pricing-row button,
  &__pricing-pagination button {
    width: 34px;
    padding: 0;
  }

  &__pricing-toolbar {
    flex-wrap: wrap;
    padding: 12px;
    border: 1px solid var(--color-line);
    border-radius: 8px;
    background: var(--color-panel-soft);
  }

  &__pricing-toolbar .usage-view__field {
    flex: 1 1 140px;
    width: auto;
    max-width: 180px;
  }

  .usage-pricing-label {
    white-space: nowrap;
  }

  &__pricing-toolbar-actions {
    display: flex;
    flex: none;
    align-items: center;
    gap: 8px;
    white-space: nowrap;
  }

  &__pricing-export {
    display: flex;
    flex: none;
    align-items: center;
    gap: 6px;
    color: var(--color-text-muted);
    font-size: var(--font-size-sm);
    white-space: nowrap;
  }

  &__pricing-export select {
    width: 76px;
    padding: 0 8px;
    color: var(--color-text);
  }

  &__pricing-toolbar button,
  &__import-file button,
  &__dialog-actions button {
    padding: 0 12px;
  }

  &__file-input {
    display: none;
  }

  &__import-file {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  &__import-file button {
    display: inline-flex;
    height: 34px;
    align-items: center;
    justify-content: center;
    gap: 6px;
    border: 1px solid var(--color-line);
    border-radius: 8px;
    background: var(--color-panel-soft);
    color: var(--color-primary);
    cursor: pointer;
    font-size: var(--font-size-sm);
  }

  &__import-file span:not([data-emphasis]) {
    color: var(--color-text-muted);
    font-size: var(--font-size-sm);
  }

  &__import-tip {
    margin: 0;
    color: var(--color-text-muted);
    font-size: var(--font-size-sm);
  }

  &__import-textarea {
    height: 280px;
    min-height: 280px;
    resize: vertical;
    border: 1px solid var(--color-line);
    border-radius: 8px;
    background: var(--color-panel);
    color: var(--color-text);
    font-family: Consolas, "Courier New", monospace;
    font-size: var(--font-size-sm);
    line-height: 1.5;
    padding: 10px;
  }

  &__import-success {
    margin: 0;
    color: var(--color-success);
    font-size: var(--font-size-sm);
  }

  &__pricing-list {
    display: flex;
    height: 374px;
    min-height: 0;
    flex-direction: column;
    overflow: auto;
    border: 1px solid var(--color-line);
    border-radius: 8px;
    background: var(--color-panel);
  }

  &__pricing-head,
  &__pricing-row {
    display: grid;
    grid-template-columns: 190px 96px 70px 108px 108px 108px 108px 120px;
    gap: 8px;
    align-items: center;
  }

  &__pricing-head {
    position: sticky;
    top: 0;
    z-index: 1;
    min-height: 36px;
    padding: 0 12px;
    border-bottom: 1px solid var(--color-line);
    background: var(--color-panel-soft);
    color: var(--color-text-muted);
    font-size: var(--font-size-xs);
  }

  &__pricing-row {
    min-height: 42px;
    padding: 0 12px;
    border-bottom: 1px solid var(--color-line);
    background: var(--color-panel);
  }

  &__pricing-row:last-child {
    border-bottom: 0;
  }

  &__pricing-row input,
  &__pricing-row select {
    min-width: 0;
    padding: 0 9px;
    color: var(--color-text);
  }

  &__pricing-value {
    overflow: hidden;
    min-width: 0;
    padding: 0 2px;
    color: var(--color-text);
    font-size: var(--font-size-sm);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  &__pricing-category {
    display: inline-flex;
    overflow: hidden;
    width: fit-content;
    max-width: 100%;
    height: 24px;
    align-items: center;
    padding: 0 9px;
    border-radius: 7px;
    background: var(--color-primary-soft);
    color: var(--color-text-muted);
    font-size: var(--font-size-sm);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  &__pricing-actions {
    display: flex;
    gap: 6px;
    justify-content: flex-end;
  }

  &__pricing-row &__pricing-save {
    width: 72px;
  }

  &__pricing-pagination {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: flex-end;
    gap: 8px;
    color: var(--color-text-muted);
    font-size: var(--font-size-sm);
  }

  &__pricing-pagination label {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }

  &__pricing-pagination select {
    height: 32px;
    padding: 0 8px;
    color: var(--color-text);
  }

  &__dialog-actions {
    justify-content: flex-end;
  }

  &__dialog-actions button:last-child {
    border-color: var(--color-primary);
    background: var(--color-primary-solid);
    color: #ffffff;
  }

  &__dialog-actions button:disabled {
    cursor: not-allowed;
    opacity: 0.56;
  }

  &__error {
    margin: 0;
    color: var(--color-danger);
    font-size: var(--font-size-sm);
  }
}

@keyframes usage-loading-spin {
  to {
    transform: rotate(360deg);
  }
}
</style>
