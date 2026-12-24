<template>
  <div class="official-detail">
    <header class="official-detail-heading">
      <div class="official-detail-title">
        <span class="official-detail-icon"><Database :size="21" /></span>
        <div class="official-detail-copy">
          <h3 class="official-detail-name">官方账号完整信息</h3>
          <p class="official-detail-caption">{{ subtitle }}</p>
        </div>
      </div>
      <button
        class="official-detail-button"
        type="button"
        :disabled="loading"
        @click="$emit('refresh')"
      >
        <RefreshCw
          :size="14"
          class="official-detail-refresh-icon"
          :class="{ 'official-detail-spinning': loading }"
        />
        {{ loading ? "刷新中…" : "刷新" }}
      </button>
    </header>

    <div
      v-if="loading && !detail"
      class="official-detail-state"
      role="status"
      aria-live="polite"
    >
      <RefreshCw :size="22" class="official-detail-spinning" />
      <span>正在读取官方账号完整信息…</span>
    </div>

    <div
      v-else-if="error && !detail"
      class="official-detail-state"
      role="alert"
    >
      <AlertCircle :size="22" class="official-detail-state-error-icon" />
      <p class="official-detail-state-text">{{ error }}</p>
      <button
        class="official-detail-button"
        type="button"
        @click="$emit('refresh')"
      >
        <RefreshCw :size="14" />重试
      </button>
    </div>

    <template v-if="detail">
      <p v-if="error" class="official-detail-notice" role="status">
        <AlertCircle :size="15" />
        <span>刷新失败：{{ error }}（当前展示最近一次加载的数据）</span>
      </p>

      <section class="official-detail-section">
        <div class="official-detail-section-heading">
          <h4 class="official-detail-section-title">账号与配置全字段</h4>
          <span class="official-detail-caption">{{ kindLabel }}</span>
        </div>
        <dl class="official-detail-fields">
          <div
            v-for="field in accountFields"
            :key="field.label"
            class="official-detail-field"
          >
            <dt class="official-detail-field-label">{{ field.label }}</dt>
            <dd class="official-detail-field-value">{{ field.value }}</dd>
          </div>
        </dl>
      </section>

      <section class="official-detail-section">
        <div class="official-detail-section-heading">
          <h4 class="official-detail-section-title">
            <KeyRound :size="15" />授权凭据（auth）
          </h4>
          <div v-if="hasAuth" class="official-detail-actions">
            <button
              class="official-detail-button"
              type="button"
              @click="showSecret = !showSecret"
            >
              <Eye v-if="!showSecret" :size="14" />
              <EyeOff v-else :size="14" />
              {{ showSecret ? "隐藏明文" : "显示明文" }}
            </button>
            <button
              class="official-detail-button"
              type="button"
              @click="copyPlainAuth"
            >
              <Copy :size="14" />复制明文
            </button>
          </div>
        </div>
        <div
          v-if="detail.authError"
          class="official-detail-notice official-detail-notice-danger"
          role="alert"
        >
          <AlertCircle :size="15" />
          <span>授权凭据解密失败：{{ detail.authError }}</span>
        </div>
        <p v-else-if="!hasAuth" class="official-detail-empty" role="status">
          尚未登录或未保存授权凭据。
        </p>
        <template v-else>
          <p class="official-detail-hint">
            {{
              showSecret
                ? "当前正在显示明文令牌，请注意不要泄露给无关人员。"
                : "敏感字段已默认脱敏；点击「显示明文」临时查看，切换账号或关闭弹窗会自动恢复脱敏。"
            }}
          </p>
          <pre class="official-detail-json">{{ displayedAuthJson }}</pre>
        </template>
      </section>

      <section
        v-for="block in rawJsonBlocks"
        :key="block.key"
        class="official-detail-section"
      >
        <div class="official-detail-section-heading">
          <h4 class="official-detail-section-title">{{ block.label }}</h4>
          <button
            class="official-detail-button"
            type="button"
            @click="copyJson(block.value, block.label)"
          >
            <Copy :size="14" />复制 JSON
          </button>
        </div>
        <pre class="official-detail-json">{{ formatJson(block.value) }}</pre>
      </section>

      <section class="official-detail-section">
        <div class="official-detail-section-heading">
          <h4 class="official-detail-section-title">完整记录 JSON</h4>
          <button
            class="official-detail-button"
            type="button"
            @click="copyRecordJson"
          >
            <Copy :size="14" />复制 JSON
          </button>
        </div>
        <p class="official-detail-hint">
          包含数据库中该官方账号的全部返回字段，其中 auth
          的脱敏状态与上方保持一致。
        </p>
        <pre class="official-detail-json">{{ fullRecordJson }}</pre>
      </section>
    </template>
  </div>
</template>

<script setup>
import { computed, onBeforeUnmount, ref, watch } from "vue"
import {
  AlertCircle,
  Copy,
  Database,
  Eye,
  EyeOff,
  KeyRound,
  RefreshCw
} from "lucide-vue-next"
import { formatDateTime } from "@/utils/formatters"
import { createMessage } from "@/utils/message"

const props = defineProps({
  detail: { type: Object, default: null },
  displayName: { type: String, default: "" },
  loading: { type: Boolean, default: false },
  error: { type: String, default: "" }
})
defineEmits(["refresh"])

const SENSITIVE_KEY_PATTERN = /(token|secret|key|cookie|password)/i
const GOOGLE_AUTH_STATUS_LABELS = {
  ready: "已就绪",
  setup_required: "待开通服务",
  reauth_required: "需重新登录",
  error: "最近刷新失败"
}

const showSecret = ref(false)

watch(
  () => props.detail?.id,
  () => {
    showSecret.value = false
  }
)

onBeforeUnmount(() => {
  showSecret.value = false
})

const subtitle = computed(
  () =>
    props.detail?.email ||
    props.detail?.accountId ||
    props.displayName ||
    "未命名官方账号"
)
const isGoogle = computed(() => props.detail?.kind === "google_account")
const kindLabel = computed(() =>
  isGoogle.value ? "Google 官方账号" : "GPT / Codex 官方账号"
)
const hasAuth = computed(
  () =>
    Boolean(props.detail?.auth) &&
    typeof props.detail.auth === "object" &&
    Object.keys(props.detail.auth).length > 0
)

const accountFields = computed(() => {
  const detail = props.detail
  if (!detail) return []
  const metadata = detail.metadata || {}
  const fields = [
    { label: "服务商 ID", value: textOr(detail.id) },
    { label: "显示名称", value: textOr(detail.name) },
    { label: "账号类型", value: `${kindLabel.value}（${detail.kind}）` },
    { label: "启用状态", value: detail.enabled ? "已启用" : "已停用" },
    { label: "账号邮箱", value: textOr(detail.email, "官方未提供") },
    {
      label: isGoogle.value ? "Google Subject" : "官方账号 ID",
      value: textOr(detail.accountId)
    },
    {
      label: "凭据状态",
      value: detail.authError
        ? "凭据解密失败"
        : detail.hasCredential
          ? "已保存凭据"
          : "尚未登录"
    },
    { label: "凭据代次", value: textOr(detail.credentialGeneration) },
    { label: "刷新状态", value: textOr(detail.refreshStatus, "无异常记录") },
    { label: "访问令牌到期", value: formatTime(detail.expiresAt) },
    { label: "账号信息更新时间", value: formatTime(detail.accountUpdatedAt) },
    { label: "上游协议", value: textOr(detail.upstreamProtocol) },
    { label: "基础地址", value: textOr(detail.baseUrl, "官方默认地址") },
    { label: "网络代理", value: detail.proxy || "使用系统网络设置" },
    { label: "配置修订版", value: textOr(detail.revision) },
    { label: "创建时间", value: formatTime(detail.createdAt) },
    { label: "配置更新时间", value: formatTime(detail.updatedAt) }
  ]
  if (detail.note) {
    fields.push({ label: "备注", value: detail.note })
  }
  if (isGoogle.value) {
    fields.push(
      {
        label: "本地转发端口",
        value: textOr(detail.googleGatewayPort, "未设置")
      },
      {
        label: "Cloud Code 项目",
        value: textOr(metadata.project, "尚未获取")
      },
      { label: "套餐信息", value: textOr(metadata.plan, "尚未获取") },
      {
        label: "授权状态",
        value:
          GOOGLE_AUTH_STATUS_LABELS[metadata.status] ||
          metadata.status ||
          "尚未获取"
      }
    )
  } else {
    fields.push(
      {
        label: "套餐类型",
        value: textOr(detail.quota?.plan_type, "尚未获取")
      },
      {
        label: "官方目录模型数",
        value: Array.isArray(detail.codexCatalogModels)
          ? `${detail.codexCatalogModels.length} 个`
          : "尚未同步"
      }
    )
  }
  return fields
})

const rawJsonBlocks = computed(() => {
  const detail = props.detail
  if (!detail) return []
  const blocks = isGoogle.value
    ? [
        {
          key: "metadata",
          label: "官方元数据（metadata）",
          value: detail.metadata ?? null
        }
      ]
    : [
        {
          key: "quota",
          label: "官方额度原始数据（quota）",
          value: detail.quota ?? null
        },
        {
          key: "codexCatalogModels",
          label: "官方模型目录（codexCatalogModels）",
          value: detail.codexCatalogModels ?? null
        }
      ]
  if (isNonEmptyObject(detail.headers)) {
    blocks.push({
      key: "headers",
      label: "自定义请求头（headers）",
      value: detail.headers
    })
  }
  return blocks
})

const displayedAuthJson = computed(() => {
  if (!props.detail?.auth) return ""
  return formatJson(
    showSecret.value ? props.detail.auth : maskAuth(props.detail.auth)
  )
})

const fullRecordJson = computed(() => {
  if (!props.detail) return ""
  const auth = props.detail.auth
  return formatJson({
    ...props.detail,
    auth: auth && !showSecret.value ? maskAuth(auth) : (auth ?? null)
  })
})

function textOr(value, fallback = "未记录") {
  if (value === null || value === undefined || value === "") return fallback
  return String(value)
}

function formatTime(value) {
  if (value === null || value === undefined || value === "") return "未记录"
  const date = new Date(value)
  return Number.isFinite(date.getTime()) ? formatDateTime(value) : String(value)
}

function isNonEmptyObject(value) {
  return (
    value !== null &&
    typeof value === "object" &&
    !Array.isArray(value) &&
    Object.keys(value).length > 0
  )
}

function maskSecretString(value) {
  if (!value) return value
  if (value.length < 12) return "••••••••"
  return `${value.slice(0, 6)}••••••${value.slice(-4)}`
}

function maskAuth(value, key = "") {
  if (typeof value === "string") {
    return SENSITIVE_KEY_PATTERN.test(key) ? maskSecretString(value) : value
  }
  if (Array.isArray(value)) {
    return value.map((item) => maskAuth(item, key))
  }
  if (value && typeof value === "object") {
    return Object.fromEntries(
      Object.entries(value).map(([childKey, childValue]) => [
        childKey,
        maskAuth(childValue, childKey)
      ])
    )
  }
  return value
}

function formatJson(value) {
  return JSON.stringify(value ?? null, null, 2)
}

async function writeClipboard(text, label) {
  try {
    await navigator.clipboard.writeText(text)
    createMessage.success(`${label}已复制。`)
  } catch (error) {
    createMessage.error(`复制失败：${error?.message || error}`)
  }
}

function copyPlainAuth() {
  if (!props.detail?.auth) return
  writeClipboard(formatJson(props.detail.auth), "授权凭据明文")
}

function copyJson(value, label) {
  writeClipboard(formatJson(value), label)
}

function copyRecordJson() {
  writeClipboard(fullRecordJson.value, "完整记录 JSON")
}
</script>

<style scoped lang="less">
.official-detail {
  display: flex;
  flex: 1;
  min-width: 0;
  min-height: 0;
  flex-direction: column;
  gap: 16px;
  padding-right: 4px;
  overflow-y: auto;

  .official-detail-heading {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    padding: 16px 18px;
    border: 1px solid var(--color-line);
    border-radius: 12px;
    background: var(--color-panel-soft);
  }

  .official-detail-title {
    display: flex;
    min-width: 0;
    align-items: center;
    gap: 12px;
  }

  .official-detail-icon {
    display: flex;
    flex: none;
    width: 42px;
    height: 42px;
    align-items: center;
    justify-content: center;
    border: 1px solid var(--color-line);
    border-radius: 10px;
    background: var(--color-panel);
    color: var(--color-primary);
  }

  .official-detail-copy {
    display: flex;
    min-width: 0;
    flex-direction: column;
    gap: 5px;
  }

  .official-detail-name {
    margin: 0;
    font-size: var(--font-size-lg);
  }

  .official-detail-caption {
    margin: 0;
    color: var(--color-text-muted);
    font-size: var(--font-size-xs);
    overflow-wrap: anywhere;
  }

  .official-detail-section {
    flex: none;
    min-width: 0;
    padding: 18px;
    border: 1px solid var(--color-line);
    border-radius: 10px;
    background: var(--color-panel);
  }

  .official-detail-section-heading {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 10px 12px;
    margin-bottom: 14px;
  }

  .official-detail-section-title {
    display: flex;
    align-items: center;
    gap: 7px;
    margin: 0;
    font-size: var(--font-size-base);
  }

  .official-detail-actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }

  .official-detail-button {
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    gap: 6px;
    padding: 7px 12px;
    border: 1px solid var(--color-line);
    border-radius: 6px;
    background: var(--color-panel);
    color: var(--color-text);
    font: inherit;
    font-size: 13px;
    white-space: nowrap;
    cursor: pointer;

    &:hover:not(:disabled) {
      border-color: var(--color-info-line);
      background: var(--color-primary-soft);
      color: var(--color-primary);
    }

    &:disabled {
      opacity: 0.5;
      cursor: default;
    }
  }

  .official-detail-fields {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 14px 24px;
    margin: 0;
  }

  .official-detail-field {
    display: flex;
    min-width: 0;
    align-items: baseline;
    gap: 12px;
  }

  .official-detail-field-label {
    flex: none;
    width: 120px;
    color: var(--color-text-muted);
    font-size: var(--font-size-xs);
  }

  .official-detail-field-value {
    flex: 1;
    min-width: 0;
    margin: 0;
    font-size: var(--font-size-sm);
    overflow-wrap: anywhere;
    word-break: break-word;
  }

  .official-detail-json {
    max-height: 360px;
    margin: 0;
    padding: 12px 14px;
    overflow: auto;
    border: 1px solid var(--color-line);
    border-radius: 8px;
    background: var(--color-panel-soft);
    color: var(--color-text);
    font-family: "JetBrains Mono", "Consolas", monospace;
    font-size: var(--font-size-xs);
    line-height: 1.6;
    white-space: pre-wrap;
    word-break: break-all;
  }

  .official-detail-hint {
    margin: 0 0 10px;
    color: var(--color-text-muted);
    font-size: var(--font-size-xs);
    line-height: 1.6;
  }

  .official-detail-notice {
    display: flex;
    flex: none;
    align-items: flex-start;
    gap: 8px;
    margin: 0;
    padding: 10px 12px;
    border-radius: 6px;
    background: var(--color-warning-soft);
    color: var(--color-warning);
    font-size: var(--font-size-sm);
    overflow-wrap: anywhere;
  }

  .official-detail-notice-danger {
    background: var(--color-danger-soft);
    color: var(--color-danger);
  }

  .official-detail-empty {
    margin: 0;
    padding: 18px;
    border: 1px dashed var(--color-line);
    border-radius: 8px;
    color: var(--color-text-muted);
    font-size: var(--font-size-sm);
    text-align: center;
  }

  .official-detail-state {
    display: flex;
    flex: 1;
    min-height: 220px;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 12px;
    border: 1px dashed var(--color-line);
    border-radius: 10px;
    color: var(--color-text-muted);
    font-size: var(--font-size-sm);
    text-align: center;
  }

  .official-detail-state-error-icon {
    color: var(--color-danger);
  }

  .official-detail-state-text {
    max-width: 520px;
    margin: 0;
    overflow-wrap: anywhere;
  }

  .official-detail-spinning {
    animation: official-detail-spin 1s linear infinite;
  }
}

@keyframes official-detail-spin {
  to {
    transform: rotate(360deg);
  }
}
</style>
