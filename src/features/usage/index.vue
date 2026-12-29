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
    syncUsage()
    usageSyncTimer = window.setInterval(() => {
      if (!pending.value && !reportExporting.value) {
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
  const width = 1180
  const padding = 36
  const gap = 18
  const contentWidth = width - padding * 2
  const chartWidth = (contentWidth - gap) / 2
  const chartHeight = 310
  const providerItems = createReportProviderItems()
  const modelItems = createReportModelItems()
  const providerListHeight = createReportListHeight(providerItems)
  const modelListHeight = createReportListHeight(modelItems)
  const height =
    padding +
    76 +
    42 +
    118 +
    gap +
    chartHeight +
    gap +
    Math.max(providerListHeight, modelListHeight) +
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
  context.fillStyle = "#f5f7fb"
  context.fillRect(0, 0, width, height)

  let y = padding

  drawReportHeader(context, padding, y, contentWidth)
  y += 76
  drawReportFilters(context, padding, y, contentWidth)
  y += 42
  drawReportMetrics(context, padding, y, contentWidth, gap)
  y += 118 + gap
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
    providerListHeight,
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
    modelListHeight,
    "模型统计",
    `${modelStats.value.length} 个模型`,
    modelItems,
    "暂无模型统计。"
  )

  return canvas.toDataURL("image/png")
}

function drawReportHeader(context, x, y, width) {
  drawReportText(context, "TOKEN USAGE", x, y + 14, {
    color: "#7a8da8",
    font: `700 ${getFontSize("xs")}px Arial`
  })
  drawReportText(context, "模型用量统计", x, y + 48, {
    color: "#17233a",
    font: `700 ${getFontSize("xl")}px Arial`
  })
  drawReportText(
    context,
    `生成时间 ${formatDateTime(Date.now())}`,
    x + width,
    y + 44,
    {
      align: "right",
      color: "#6c7d94",
      font: `600 ${getFontSize("sm")}px Arial`
    }
  )
}

function drawReportFilters(context, x, y, width) {
  const filters = [
    rangeTypeLabel.value,
    selectedAppLabel.value,
    selectedProviderLabel.value,
    selectedRequestSourceLabel.value,
    selectedModelLabel.value
  ]
  let currentX = x

  for (const filter of filters) {
    const text = fitReportText(
      context,
      filter,
      190,
      `600 ${getFontSize("sm")}px Arial`
    )
    const itemWidth = Math.min(210, context.measureText(text).width + 26)

    if (currentX + itemWidth > x + width) {
      break
    }

    drawReportRoundRect(
      context,
      currentX,
      y,
      itemWidth,
      30,
      15,
      "#ffffff",
      "#dce5ef"
    )
    drawReportText(context, text, currentX + 13, y + 20, {
      color: "#476179",
      font: `600 ${getFontSize("sm")}px Arial`
    })
    currentX += itemWidth + 10
  }
}

function drawReportMetrics(context, x, y, width, gap) {
  const cardWidth = (width - gap * 3) / 4
  const items = [
    {
      label: "真实消耗 Tokens",
      value: formatTokenCount(summary.value.actualTokens),
      note: `新增输入 ${formatTokenCount(summary.value.inputTokens)}`
    },
    {
      label: "输出 Tokens",
      value: formatTokenCount(summary.value.outputTokens),
      note: `请求 ${formatNumber(summary.value.requestCount)} 次`
    },
    {
      label: "缓存读取",
      value: formatTokenCount(summary.value.cacheReadTokens),
      note: `命中率 ${formatPercent(summary.value.cacheHitRate)}`
    },
    {
      label: "费用估算",
      value: formatCost(summary.value.totalCostUsd),
      note: `${displayCurrencyLabel.value} · 汇率 ${formatExchangeRate(exchangeRate.value)}`
    }
  ]

  items.forEach((item, index) => {
    const cardX = x + index * (cardWidth + gap)

    drawReportRoundRect(
      context,
      cardX,
      y,
      cardWidth,
      100,
      14,
      "#ffffff",
      "#dde6f0"
    )
    drawReportText(context, item.label, cardX + 18, y + 28, {
      color: "#718197",
      font: `700 ${getFontSize("sm")}px Arial`
    })
    drawReportText(
      context,
      fitReportText(
        context,
        item.value,
        cardWidth - 36,
        `700 ${getFontSize("xl")}px Arial`
      ),
      cardX + 18,
      y + 62,
      {
        color: "#19314d",
        font: `700 ${getFontSize("xl")}px Arial`
      }
    )
    drawReportText(
      context,
      fitReportText(
        context,
        item.note,
        cardWidth - 36,
        `600 ${getFontSize("xs")}px Arial`
      ),
      cardX + 18,
      y + 84,
      {
        color: "#8290a4",
        font: `600 ${getFontSize("xs")}px Arial`
      }
    )
  })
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
  drawReportRoundRect(context, x, y, width, height, 14, "#ffffff", "#dde6f0")
  drawReportSectionHeader(context, x + 18, y + 20, width - 36, title, subtitle)

  if (image) {
    drawReportImage(context, image, x + 18, y + 62, width - 36, height - 82)
  } else {
    drawReportText(context, emptyText, x + width / 2, y + height / 2 + 12, {
      align: "center",
      color: "#8b98aa",
      font: `600 ${getFontSize("sm")}px Arial`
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
  drawReportRoundRect(context, x, y, width, height, 14, "#ffffff", "#dde6f0")
  drawReportSectionHeader(context, x + 18, y + 20, width - 36, title, subtitle)

  if (!items.length) {
    drawReportText(context, emptyText, x + width / 2, y + 86, {
      align: "center",
      color: "#8b98aa",
      font: `600 ${getFontSize("sm")}px Arial`
    })
    return
  }

  let currentY = y + 62

  items.forEach((item) => {
    drawReportRoundRect(
      context,
      x + 14,
      currentY,
      width - 28,
      58,
      12,
      "#f8fafc",
      "#e5edf5"
    )
    drawReportText(
      context,
      fitReportText(
        context,
        item.title,
        width - 210,
        `700 ${getFontSize("sm")}px Arial`
      ),
      x + 30,
      currentY + 23,
      {
        color: "#253852",
        font: `700 ${getFontSize("sm")}px Arial`
      }
    )
    drawReportText(
      context,
      fitReportText(
        context,
        item.description,
        width - 210,
        `600 ${getFontSize("xs")}px Arial`
      ),
      x + 30,
      currentY + 43,
      {
        color: "#7a8799",
        font: `600 ${getFontSize("xs")}px Arial`
      }
    )
    drawReportText(context, item.value, x + width - 30, currentY + 24, {
      align: "right",
      color: "#1c3450",
      font: `700 ${getFontSize("base")}px Arial`
    })
    drawReportText(context, item.note, x + width - 30, currentY + 43, {
      align: "right",
      color: "#7a8799",
      font: `600 ${getFontSize("xs")}px Arial`
    })
    currentY += 66
  })
}

function drawReportSectionHeader(context, x, y, width, title, subtitle) {
  drawReportText(context, title, x, y, {
    color: "#1e334d",
    font: `700 ${getFontSize("lg")}px Arial`
  })
  drawReportText(
    context,
    fitReportText(context, subtitle, width, `600 ${getFontSize("xs")}px Arial`),
    x,
    y + 21,
    {
      color: "#7a8799",
      font: `600 ${getFontSize("xs")}px Arial`
    }
  )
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
  context.fillStyle = options.color || "#1f2937"
  context.font = options.font || `${getFontSize("sm")}px Arial`
  context.textAlign = options.align || "left"
  context.textBaseline = "alphabetic"
  context.fillText(String(text || ""), x, y)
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
  context.beginPath()
  context.moveTo(x + radius, y)
  context.lineTo(x + width - radius, y)
  context.quadraticCurveTo(x + width, y, x + width, y + radius)
  context.lineTo(x + width, y + height - radius)
  context.quadraticCurveTo(
    x + width,
    y + height,
    x + width - radius,
    y + height
  )
  context.lineTo(x + radius, y + height)
  context.quadraticCurveTo(x, y + height, x, y + height - radius)
  context.lineTo(x, y + radius)
  context.quadraticCurveTo(x, y, x + radius, y)
  context.closePath()
  context.fillStyle = fill
  context.fill()

  if (stroke) {
    context.strokeStyle = stroke
    context.lineWidth = 1
    context.stroke()
  }
}

function fitReportText(context, text, maxWidth, font) {
  const value = String(text || "")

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
  const items = providerStats.value.slice(0, 24).map((item) => ({
    title: item.providerName || "未识别来源",
    description: item.providerType || "未识别类型",
    value: formatTokenCount(item.actualTokens),
    note: `${formatNumber(item.requestCount)} 次 · ${formatCost(item.totalCostUsd)}`
  }))

  if (providerStats.value.length > 24) {
    items.push({
      title: `还有 ${providerStats.value.length - 24} 个 Provider 未显示`,
      description: "可在页面筛选后导出更细的报告",
      value: "",
      note: ""
    })
  }

  return items
}

function createReportModelItems() {
  const items = modelStats.value.slice(0, 24).map((item) => ({
    title: item.model || "未识别模型",
    description: `${formatAppName(item.appType)} · ${item.providerName || "未识别来源"}`,
    value: formatTokenCount(item.actualTokens),
    note: `缓存 ${formatTokenCount(item.cacheReadTokens)} · ${formatCost(item.totalCostUsd)}`
  }))

  if (modelStats.value.length > 24) {
    items.push({
      title: `还有 ${modelStats.value.length - 24} 个模型未显示`,
      description: "可在页面筛选后导出更细的报告",
      value: "",
      note: ""
    })
  }

  return items
}

function createReportListHeight(items) {
  return items.length ? 82 + items.length * 66 + 12 : 136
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
