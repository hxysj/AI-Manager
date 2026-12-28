<template>
  <BaseModal
    v-if="visible && account"
    :title="drawerTitle"
    width="680px"
    @close="$emit('close')"
  >
    <section class="wb-detail">
      <nav class="wb-tabs" role="tablist">
        <button
          class="wb-tab"
          :class="{ 'is-active': activeTab === 'quota' }"
          type="button"
          @click="activeTab = 'quota'"
        >
          额度与近期消耗
        </button>
        <button
          v-if="account.domain !== 'workbuddy_ai'"
          class="wb-tab"
          :class="{ 'is-active': activeTab === 'models' }"
          type="button"
          @click="openModelsTab"
        >
          云端模型与倍率
        </button>
      </nav>

      <!-- Tab 1: 额度与近期消耗 -->
      <div v-if="activeTab === 'quota'" class="wb-pane">
        <div class="wb-summary">
          <div class="wb-summary__cell">
            <span>总额度</span>
            <strong>{{ formatCredits(quota.total) }}</strong>
          </div>
          <div class="wb-summary__cell">
            <span>已使用</span>
            <strong>{{ formatCredits(quota.used) }}</strong>
          </div>
          <div class="wb-summary__cell">
            <span>账号余额</span>
            <strong :class="{ 'is-low': quota.isLow }">{{
              formatCredits(quota.remaining)
            }}</strong>
          </div>
        </div>

        <div v-if="quota.lastError" class="wb-alert">
          <strong>最近一次刷新失败（保留上次成功额度）</strong>
          <p>{{ quota.lastError }}</p>
          <small v-if="quota.lastErrorAt"
            >时间：{{ formatTime(quota.lastErrorAt) }}</small
          >
        </div>

        <div v-if="quota.partialErrors.length" class="wb-warn-box">
          <strong>部分接口返回异常：</strong>
          <ul>
            <li v-for="(err, idx) in quota.partialErrors" :key="idx">
              {{ err }}
            </li>
          </ul>
        </div>

        <div v-if="quota.notifyZh || quota.notifyEn" class="wb-block">
          <h4>用量提醒</h4>
          <p>{{ quota.notifyZh || quota.notifyEn }}</p>
        </div>

        <div class="wb-block">
          <div class="wb-block__head">
            <h4>资源包明细</h4>
          </div>
          <div v-if="!quota.packages.length" class="wb-empty">
            暂无可解析的资源包明细
          </div>
          <div v-for="(pkg, idx) in quota.packages" :key="idx" class="wb-pkg">
            <div class="wb-pkg__head">
              <strong>{{ pkg.name }}</strong>
              <span class="wb-pkg__type">{{ pkg.type }}</span>
            </div>
            <div class="wb-pkg__row">
              <span
                >剩余 <strong>{{ formatCredits(pkg.remaining) }}</strong> /
                {{ formatCredits(pkg.total) }}</span
              >
              <span v-if="pkg.resetAt">重置：{{ pkg.resetAt }}</span>
              <span v-else-if="pkg.expireAt">到期：{{ pkg.expireAt }}</span>
            </div>
          </div>
        </div>

        <div v-if="account.domain !== 'workbuddy_ai'" class="wb-block">
          <div class="wb-block__head">
            <h4>近期账单消耗（前 5 条）</h4>
            <button
              class="wb-mini-btn"
              type="button"
              :disabled="usageLoading"
              @click="loadRequestUsage"
            >
              {{ usageLoading ? "查询中…" : "查询账单" }}
            </button>
          </div>
          <div v-if="usageError" class="wb-alert">{{ usageError }}</div>
          <table v-else-if="usageRows.length" class="wb-table">
            <thead>
              <tr>
                <th>时间</th>
                <th>模型</th>
                <th>消耗积分</th>
                <th>Request ID</th>
              </tr>
            </thead>
            <tbody>
              <tr v-for="(row, i) in usageRows" :key="row.requestId || i">
                <td>{{ row.requestTime || "—" }}</td>
                <td>{{ row.model || "—" }}</td>
                <td>
                  <strong>{{ row.credit ?? "—" }}</strong>
                </td>
                <td class="wb-mono">{{ shortId(row.requestId) }}</td>
              </tr>
            </tbody>
          </table>
          <div v-else class="wb-empty">
            {{
              usageLoaded
                ? "近 30 天暂无扣费记录"
                : "点击右上角「查询账单」获取实际扣费记录"
            }}
          </div>
        </div>

        <details class="wb-debug">
          <summary>查看原始额度响应（诊断字段用）</summary>
          <pre>{{ rawQuotaPreview }}</pre>
        </details>
      </div>

      <!-- Tab 2: 云端模型与倍率 -->
      <div v-else class="wb-pane">
        <div class="wb-models-toolbar">
          <span class="wb-muted">
            {{
              modelsStale
                ? "当前展示为上次缓存（最新拉取失败）"
                : `共 ${cloudModels.length} 个云端模型`
            }}
            <template v-if="limitsLoading"> · 正在获取免费额度…</template>
          </span>
          <button
            class="wb-mini-btn"
            type="button"
            :disabled="modelsLoading || limitsLoading"
            @click="loadCloudModels"
          >
            {{ modelsLoading ? "刷新中…" : "刷新" }}
          </button>
        </div>

        <div v-if="modelsError" class="wb-alert">{{ modelsError }}</div>

        <div v-if="cloudModels.length" class="wb-model-list">
          <div v-for="m in cloudModels" :key="m.id" class="wb-model-row">
            <div class="wb-model-main">
              <div class="wb-model-title">
                <strong>{{ m.name }}</strong>
                <span v-if="m.isDefault" class="wb-tag is-default">默认</span>
                <span class="wb-tag is-mult">
                  {{ m.credits ? m.credits : "倍率未知" }}
                </span>
                <span v-if="m.supportsImages" class="wb-tag">视觉</span>
              </div>
              <div class="wb-model-sub">
                <code>{{ m.id }}</code>
                <span v-if="m.descriptionZh">· {{ m.descriptionZh }}</span>
              </div>
            </div>

            <div class="wb-model-limit">
              <template v-if="limitsLoading && !rateLimits[m.id]">
                <span class="wb-muted">查询中…</span>
              </template>
              <template v-else-if="rateLimits[m.id]">
                <span
                  v-if="rateLimits[m.id].remainingPercent !== null"
                  class="wb-limit-ok"
                >
                  免费剩 {{ Math.round(rateLimits[m.id].remainingPercent) }}%
                </span>
                <span v-else class="wb-muted">—</span>
                <small v-if="rateLimits[m.id].resetAt" class="wb-limit-reset">
                  {{ rateLimits[m.id].resetAt }}
                </small>
              </template>
              <span v-else class="wb-muted">—</span>
            </div>
          </div>
        </div>
        <div v-else-if="!modelsLoading && !modelsError" class="wb-empty">
          暂无模型目录数据
        </div>
      </div>

      <footer class="wb-foot">
        <span>{{
          quota.fetchedAt
            ? `额度更新：${formatTime(quota.fetchedAt)}`
            : "尚未刷新额度"
        }}</span>
        <button class="wb-btn" type="button" @click="$emit('close')">
          关闭
        </button>
      </footer>
    </section>
  </BaseModal>
</template>

<script setup>
import { computed, reactive, ref, watch } from "vue"
import BaseModal from "@/components/BaseModal.vue"
import { workbuddyApi } from "@/api"
import { formatCredits, parseWorkBuddyQuota } from "../utils/quotaParser"

const props = defineProps({
  visible: { type: Boolean, default: false },
  account: { type: Object, default: null }
})

defineEmits(["close"])

const activeTab = ref("quota")
const usageLoading = ref(false)
const usageLoaded = ref(false)
const usageError = ref("")
const usageRows = ref([])

const modelsLoading = ref(false)
const limitsLoading = ref(false)
const modelsError = ref("")
const modelsStale = ref(false)
const cloudModels = ref([])
const rateLimits = reactive({})

const quota = computed(() => parseWorkBuddyQuota(props.account))
const drawerTitle = computed(() =>
  props.account
    ? `账号明细 · ${props.account.nickname || props.account.email || props.account.id}`
    : "账号明细"
)

const rawQuotaPreview = computed(() => {
  try {
    return JSON.stringify(props.account?.quotaRaw || {}, null, 2)
  } catch {
    return "{}"
  }
})

watch(
  () => [props.visible, props.account?.id],
  ([open]) => {
    if (open) {
      activeTab.value = "quota"
      usageLoaded.value = false
      usageError.value = ""
      usageRows.value = []
      modelsError.value = ""
      modelsStale.value = false
      cloudModels.value = []
      for (const k of Object.keys(rateLimits)) delete rateLimits[k]
    }
  }
)

function openModelsTab() {
  activeTab.value = "models"
  if (!cloudModels.value.length && !modelsLoading.value) {
    loadCloudModels()
  }
}

async function loadCloudModels() {
  if (!props.account?.id) return
  modelsLoading.value = true
  modelsError.value = ""
  try {
    const res = await workbuddyApi.cloudModels(props.account.id)
    cloudModels.value = res.models || []
    modelsStale.value = Boolean(res.stale)
    if (res.error) modelsError.value = res.error
    const ids = cloudModels.value.map((m) => m.id).filter(Boolean)
    if (ids.length) {
      await loadAllRateLimits(ids)
    }
  } catch (err) {
    modelsError.value = err?.message || String(err)
  } finally {
    modelsLoading.value = false
  }
}

async function loadAllRateLimits(ids) {
  if (!props.account?.id || !ids.length) return
  limitsLoading.value = true
  try {
    const res = await workbuddyApi.modelRateLimits(props.account.id, ids)
    for (const item of res.limits || []) {
      rateLimits[item.model] = item
    }
  } catch (err) {
    // 免费额度批量查询失败不影响模型列表展示。
    if (!modelsError.value) modelsError.value = err?.message || String(err)
  } finally {
    limitsLoading.value = false
  }
}

async function loadRequestUsage() {
  if (!props.account?.id) return
  usageLoading.value = true
  usageError.value = ""
  try {
    const res = await workbuddyApi.requestUsage({
      accountId: props.account.id,
      pageNum: 1,
      pageSize: 5
    })
    const raw = res.raw || {}
    const list =
      raw?.data?.list ||
      raw?.data?.records ||
      raw?.data?.items ||
      raw?.list ||
      raw?.records ||
      []
    usageRows.value = Array.isArray(list) ? list : []
    usageLoaded.value = true
  } catch (err) {
    usageError.value = err?.message || String(err)
  } finally {
    usageLoading.value = false
  }
}

function shortId(id) {
  const s = String(id || "")
  return s.length > 14 ? `${s.slice(0, 6)}…${s.slice(-4)}` : s || "—"
}

function formatTime(ts) {
  if (!ts) return ""
  return new Date(Number(ts)).toLocaleString()
}
</script>

<style scoped lang="less">
.wb-detail {
  display: flex;
  flex-direction: column;
  gap: 14px;
}

.wb-tabs {
  display: inline-flex;
  padding: 4px;
  gap: 4px;
  border-radius: 9px;
  border: 1px solid var(--color-line);
  background: var(--color-panel-soft);
  width: fit-content;
}

.wb-tab {
  height: 30px;
  padding: 0 14px;
  border: 0;
  border-radius: 6px;
  background: transparent;
  color: var(--color-text-muted);
  font-size: 12.5px;
  cursor: pointer;

  &.is-active {
    background: var(--color-panel);
    color: var(--color-text);
    font-weight: 600;
    box-shadow: 0 1px 2px rgba(15, 23, 42, 0.08);
  }
}

.wb-pane {
  display: flex;
  flex-direction: column;
  gap: 12px;
  max-height: 56vh;
  overflow-y: auto;
  padding-right: 2px;
}

.wb-summary {
  display: grid;
  grid-template-columns: repeat(3, 1fr);
  gap: 10px;

  &__cell {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 12px;
    border-radius: 10px;
    border: 1px solid var(--color-line);
    background: var(--color-panel-soft);

    span {
      font-size: 12px;
      color: var(--color-text-muted);
    }

    strong {
      font-size: 18px;
      color: var(--color-text);

      &.is-low {
        color: var(--color-danger);
      }
    }
  }
}

.wb-alert {
  padding: 10px 12px;
  border-radius: 9px;
  border: 1px solid var(--color-danger-line);
  background: var(--color-danger-soft);
  color: var(--color-danger);
  font-size: 12px;

  p {
    margin: 4px 0;
  }
}

.wb-warn-box {
  padding: 9px 12px;
  border-radius: 9px;
  border: 1px solid var(--color-warning-line);
  background: var(--color-warning-soft);
  color: var(--color-warning);
  font-size: 12px;

  ul {
    margin: 4px 0 0;
    padding-left: 16px;
  }
}

.wb-block {
  &__head {
    display: flex;
    justify-content: space-between;
    align-items: center;
    margin-bottom: 8px;
  }

  h4 {
    margin: 0;
    font-size: 13px;
    color: var(--color-text);
  }

  p {
    margin: 4px 0 0;
    font-size: 12.5px;
    color: var(--color-text-muted);
  }
}

.wb-pkg {
  padding: 10px 12px;
  margin-bottom: 8px;
  border-radius: 9px;
  border: 1px solid var(--color-line);
  background: var(--color-panel-soft);

  &__head,
  &__row {
    display: flex;
    justify-content: space-between;
    align-items: center;
    font-size: 12px;
    gap: 8px;
  }

  &__type {
    padding: 1px 6px;
    border-radius: 5px;
    background: var(--color-panel);
    border: 1px solid var(--color-line);
    color: var(--color-text-muted);
    font-size: 11px;
  }

  &__row {
    margin-top: 5px;
    color: var(--color-text-muted);

    strong {
      color: var(--color-text);
    }
  }
}

.wb-table {
  width: 100%;
  border-collapse: collapse;
  font-size: 12px;

  th {
    text-align: left;
    padding: 6px;
    font-weight: 500;
    color: var(--color-text-muted);
    border-bottom: 1px solid var(--color-line);
  }

  td {
    padding: 7px 6px;
    border-bottom: 1px solid var(--color-panel-soft);
  }
}

.wb-mono {
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
}

.wb-models-toolbar {
  display: flex;
  justify-content: space-between;
  align-items: center;
  font-size: 12px;
}

.wb-model-list {
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.wb-model-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  padding: 10px 12px;
  border-radius: 9px;
  border: 1px solid var(--color-line);
  background: var(--color-panel-soft);
}

.wb-model-title {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 6px;
  font-size: 13px;
}

.wb-model-sub {
  margin-top: 3px;
  font-size: 11.5px;
  color: var(--color-text-muted);

  code {
    color: var(--color-text);
  }
}

.wb-tag {
  font-size: 11px;
  padding: 1px 6px;
  border-radius: 5px;
  border: 1px solid var(--color-line);
  background: var(--color-panel);
  color: var(--color-text-muted);

  &.is-default {
    border-color: var(--color-success-line);
    background: var(--color-success-soft);
    color: var(--color-success);
  }

  &.is-mult {
    border-color: var(--color-info-line);
    background: var(--color-primary-soft);
    color: var(--color-primary);
  }
}

.wb-model-limit {
  display: flex;
  flex-direction: column;
  align-items: flex-end;
  gap: 2px;
  flex-shrink: 0;
  font-size: 12px;
}

.wb-limit-ok {
  font-size: 12px;
  font-weight: 600;
  color: var(--color-success);
  white-space: nowrap;
}

.wb-limit-reset {
  font-size: 10.5px;
  color: var(--color-text-soft);
  white-space: nowrap;
}

.wb-mini-btn {
  height: 26px;
  padding: 0 10px;
  border: 1px solid var(--color-line);
  border-radius: 6px;
  background: var(--color-panel);
  color: var(--color-text);
  font-size: 11.5px;
  cursor: pointer;

  &:hover:not(:disabled) {
    border-color: var(--color-primary);
    color: var(--color-primary);
  }

  &:disabled {
    opacity: 0.55;
    cursor: not-allowed;
  }
}

.wb-debug {
  border: 1px solid var(--color-line);
  border-radius: 8px;
  padding: 8px 10px;
  font-size: 11.5px;
  color: var(--color-text-muted);

  summary {
    cursor: pointer;
    font-weight: 500;
  }

  pre {
    margin: 8px 0 0;
    max-height: 180px;
    overflow: auto;
    font-size: 11px;
    color: var(--color-text);
    white-space: pre-wrap;
    word-break: break-all;
  }
}

.wb-empty {
  padding: 16px;
  text-align: center;
  border-radius: 9px;
  border: 1px dashed var(--color-line-strong);
  font-size: 12px;
  color: var(--color-text-soft);
}

.wb-muted {
  color: var(--color-text-soft);
}

.wb-foot {
  display: flex;
  justify-content: space-between;
  align-items: center;
  padding-top: 12px;
  border-top: 1px solid var(--color-line);
  font-size: 12px;
  color: var(--color-text-soft);
}

.wb-btn {
  height: 32px;
  padding: 0 14px;
  border: 1px solid var(--color-line);
  border-radius: 8px;
  background: var(--color-panel);
  color: var(--color-text);
  font-size: 12.5px;
  cursor: pointer;

  &:hover {
    background: var(--color-panel-soft);
  }
}
</style>
