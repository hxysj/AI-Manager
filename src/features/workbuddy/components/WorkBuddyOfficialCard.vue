<template>
  <article
    class="wb-card"
    :class="{
      'is-error': account.status === 'WORKBUDDY_REAUTH_REQUIRED'
    }"
  >
    <span class="wb-card-avatar">
      <AiIcon name="codebuddy.svg" class="wb-card-icon" alt="WorkBuddy 图标" />
    </span>

    <div class="wb-card-main">
      <div class="wb-card-title-row">
        <span class="wb-card-name" data-emphasis :title="displayTitle">
          {{ displayTitle }}
        </span>
        <span
          v-for="agent in runningAgents"
          :key="agent.id"
          class="wb-running-tag"
          :title="`${agent.label} 正在使用此账号`"
        >
          <span class="wb-running-dot"></span>
          {{ agent.label }}
        </span>
        <span class="wb-pill wb-pill-primary">
          {{
            account.domain === "workbuddy_ai"
              ? "WorkBuddy 国际"
              : "WorkBuddy 国内"
          }}
        </span>
        <span v-if="planLabel" class="wb-pill wb-pill-primary">
          {{ planLabel }}
        </span>
        <span v-if="account.isEnterprise" class="wb-pill wb-pill-warning">
          企业版
        </span>
        <span
          v-if="account.autoCheckinEnabled"
          class="wb-pill wb-pill-success"
          :title="`自动签到 ${account.autoCheckinStart || '09:00'}–${account.autoCheckinEnd || '18:00'}`"
        >
          自动签到
        </span>
        <span
          v-if="account.status === 'WORKBUDDY_REAUTH_REQUIRED'"
          class="wb-pill wb-pill-danger"
          :title="account.statusReason || '需要重新授权'"
        >
          需重新授权
        </span>
        <span v-for="tag in account.tags || []" :key="tag" class="wb-pill">
          {{ tag }}
        </span>
      </div>

      <!-- 合并总余额与临期资源包到单一轻边框容器，与 GPT 官方账号卡片视觉层级保持一致 -->
      <div
        class="wb-quota-panel"
        :class="[summaryToneClass, { 'quota-refreshing': refreshing }]"
        :aria-busy="refreshing"
        :title="quota.lastError || undefined"
      >
        <div class="wb-quota-summary">
          <div class="wb-quota-heading">
            <span class="wb-quota-ring" aria-hidden="true"></span>
            <span class="wb-quota-label">
              {{ quota.hasData ? "总余额" : "暂无额度" }}
            </span>

            <div class="wb-quota-stats">
              <template v-if="quota.hasData && quota.unlimited">
                <span class="wb-quota-amount">不限量</span>
                <span class="wb-quota-percent" data-emphasis>∞</span>
              </template>
              <template v-else-if="quota.hasData && quota.total !== null">
                <span class="wb-quota-amount">
                  {{ formatCredits(quota.remaining) }} /
                  {{ formatCredits(quota.total) }} 积分
                </span>
                <span
                  v-if="quota.percentRemaining !== null"
                  class="wb-quota-percent"
                  data-emphasis
                >
                  {{ quota.percentRemaining }}%
                </span>
              </template>
              <template v-else-if="quota.hasData">
                <span class="wb-quota-amount">
                  {{ formatCredits(quota.remaining) }} 积分
                </span>
              </template>
              <span v-else class="wb-quota-hint">
                {{
                  quota.partialErrors.length ? "点明细查看原因" : "点击刷新获取"
                }}
              </span>
            </div>
          </div>

          <div
            v-if="
              quota.hasData &&
              !quota.unlimited &&
              quota.percentRemaining !== null
            "
            class="wb-quota-track"
          >
            <span
              class="wb-quota-fill"
              :style="{ width: `${quota.percentRemaining}%` }"
            ></span>
          </div>

          <div
            v-if="quota.hasData && !allPackages.length && quota.resetAt"
            class="wb-quota-meta"
          >
            <span>{{ formatCountdown(quota.resetAt, "重置") }}</span>
          </div>
        </div>

        <!-- 临期资源包：仅展示状态点、剩余与紧凑过期时间，悬停查看完整包名 -->
        <div
          v-if="expiringPackages.length || allPackages.length"
          class="wb-expiring-bar"
        >
          <div v-if="expiringPackages.length" class="wb-expiring-list">
            <span class="wb-expiring-label">临期</span>
            <span
              v-for="pkg in expiringPackages"
              :key="pkg.key"
              class="wb-expiring-item"
              :class="pkgToneClass(pkg)"
              :title="pkgTooltip(pkg)"
            >
              <span class="wb-expiring-dot" aria-hidden="true"></span>
              <span class="wb-expiring-remain" data-emphasis>
                剩 {{ formatCredits(pkg.remaining) }}
              </span>
              <span class="wb-expiring-time">
                ({{ formatPkgShortTime(pkg) }})
              </span>
            </span>
          </div>

          <button
            v-if="allPackages.length"
            class="wb-more-link"
            type="button"
            @click="packagesModalOpen = true"
          >
            <span>查看全部 {{ allPackages.length }} 个</span>
            <ChevronRight :size="13" />
          </button>
        </div>
      </div>
    </div>

    <div class="wb-card-actions">
      <div class="wb-primary-row">
        <button
          v-if="account.status === 'WORKBUDDY_REAUTH_REQUIRED'"
          class="wb-primary-btn is-danger"
          type="button"
          :disabled="busy"
          @click="$emit('reauth', account)"
        >
          <LogIn :size="14" />
          <span>重新授权</span>
        </button>
        <button
          v-else-if="checkinState === 'checked_in'"
          class="wb-primary-btn is-checked"
          type="button"
          :title="checkinButtonTitle"
          disabled
        >
          <CalendarCheck :size="14" />
          <span>已签到</span>
        </button>
        <button
          v-else-if="checkinState === 'inactive'"
          class="wb-primary-btn is-inactive"
          type="button"
          title="签到活动未开启或不适用"
          disabled
        >
          <CalendarCheck :size="14" />
          <span>未开启</span>
        </button>
        <button
          v-else
          class="wb-primary-btn"
          type="button"
          :title="checkinButtonTitle"
          :disabled="busy"
          @click="$emit('checkin', account)"
        >
          <CalendarCheck :size="14" />
          <span>签到</span>
        </button>
        <div
          v-if="
            canApplyToAgents &&
            account.status !== 'WORKBUDDY_REAUTH_REQUIRED' &&
            detectedAgents.length
          "
          class="wb-apply-wrap"
          @click.stop
        >
          <button
            class="wb-primary-btn"
            type="button"
            :aria-expanded="applyOpen"
            :disabled="busy"
            @click="$emit('toggle-apply', gatewayProvider.id)"
          >
            <Bot :size="14" />
            <span>应用到</span>
            <ChevronDown :size="13" />
          </button>
          <div
            v-if="applyOpen"
            class="wb-apply-popover"
            role="menu"
            :aria-label="`将 ${displayTitle} 应用到 Agent`"
          >
            <button
              v-for="agent in detectedAgents"
              :key="agent.id"
              class="wb-apply-option"
              :class="{ 'is-active': activeAgentIds.includes(agent.id) }"
              type="button"
              role="menuitem"
              :disabled="switchingAgents[agent.id]"
              @click="
                $emit('apply-agent', { agent, provider: gatewayProvider })
              "
            >
              <AiIcon
                v-if="agent.icon"
                class="wb-apply-icon"
                :name="agent.icon"
                :alt="agentDisplayName(agent)"
              />
              <Bot v-else :size="14" class="wb-apply-fallback" />
              <span class="wb-apply-name">{{ agentDisplayName(agent) }}</span>
              <span
                v-if="activeAgentIds.includes(agent.id)"
                class="wb-apply-badge"
                >使用中</span
              >
            </button>
          </div>
        </div>
      </div>

      <div class="wb-icon-row">
        <button
          class="wb-icon-btn"
          type="button"
          title="签到设置与日志"
          aria-label="签到设置与日志"
          @click="$emit('config-checkin', account)"
        >
          <CalendarCog :size="15" />
        </button>
        <button
          class="wb-icon-btn"
          :class="{ 'is-refreshing': refreshing }"
          type="button"
          :title="refreshing ? '刷新中…' : '刷新额度'"
          :aria-label="refreshing ? '刷新中…' : '刷新额度'"
          :aria-busy="refreshing"
          :disabled="busy || refreshing"
          @click="$emit('refresh-quota', account)"
        >
          <RefreshCw :size="15" :class="{ 'wb-spin': refreshing }" />
        </button>
        <button
          class="wb-icon-btn"
          type="button"
          title="额度、近期消耗与模型倍率"
          aria-label="额度、近期消耗与模型倍率"
          @click="$emit('view-quota', account)"
        >
          <Eye :size="15" />
        </button>
        <button
          class="wb-icon-btn"
          type="button"
          title="编辑标签"
          aria-label="编辑标签"
          @click="$emit('edit-tags', account)"
        >
          <Tag :size="15" />
        </button>
        <button
          v-if="
            account.hasRefreshToken &&
            account.status !== 'WORKBUDDY_REAUTH_REQUIRED'
          "
          class="wb-icon-btn"
          type="button"
          title="续期 Token"
          aria-label="续期 Token"
          :disabled="busy"
          @click="$emit('refresh-token', account)"
        >
          <KeyRound :size="15" />
        </button>
        <button
          class="wb-icon-btn is-danger"
          type="button"
          title="删除账号"
          aria-label="删除账号"
          :disabled="busy"
          @click="$emit('delete', account)"
        >
          <Trash2 :size="15" />
        </button>
      </div>
    </div>

    <!-- 全部资源包使用情况弹框 -->
    <Teleport to="body">
      <BaseModal
        v-if="packagesModalOpen"
        :title="`全部资源包 · ${displayTitle}`"
        :description="`共 ${allPackages.length} 个资源包，按最近失效/重置时间排序`"
        width="760px"
        @close="packagesModalOpen = false"
      >
        <div class="wb-packages-modal">
          <div class="wb-packages-summary">
            <div class="wb-packages-summary-item">
              <span class="wb-packages-summary-label">总余额</span>
              <span class="wb-packages-summary-value" data-emphasis>
                {{
                  quota.unlimited
                    ? "不限量"
                    : `${formatCredits(quota.remaining)} 积分`
                }}
              </span>
            </div>
            <div class="wb-packages-summary-item">
              <span class="wb-packages-summary-label">总额度</span>
              <span class="wb-packages-summary-value" data-emphasis>
                {{
                  quota.total !== null
                    ? `${formatCredits(quota.total)} 积分`
                    : "—"
                }}
              </span>
            </div>
            <div class="wb-packages-summary-item">
              <span class="wb-packages-summary-label">已使用</span>
              <span class="wb-packages-summary-value" data-emphasis>
                {{
                  quota.used !== null
                    ? `${formatCredits(quota.used)} 积分`
                    : "—"
                }}
              </span>
            </div>
            <div class="wb-packages-summary-item">
              <span class="wb-packages-summary-label">可用包数</span>
              <span class="wb-packages-summary-value" data-emphasis>
                {{ activeWithRemainCount }} / {{ allPackages.length }}
              </span>
            </div>
          </div>

          <div class="wb-packages-grid">
            <div
              v-for="pkg in allPackages"
              :key="pkg.key"
              class="wb-pkg-modal-card"
              :class="pkgToneClass(pkg)"
            >
              <div class="wb-pkg-modal-head">
                <span class="wb-pkg-modal-ring" aria-hidden="true"></span>
                <span class="wb-pkg-modal-name" :title="pkg.name">
                  {{ pkg.name }}
                </span>
                <span class="wb-pkg-status-tag" :class="pkgStatusClass(pkg)">
                  {{ pkgStatusLabel(pkg) }}
                </span>
              </div>

              <div class="wb-pkg-modal-usage">
                <span>
                  剩余
                  <span class="wb-pkg-modal-num" data-emphasis>
                    {{ formatCredits(pkg.remaining) }}
                  </span>
                  <template v-if="pkg.total !== null">
                    / {{ formatCredits(pkg.total) }}
                  </template>
                </span>
                <span v-if="pkg.used !== null" class="wb-pkg-modal-used">
                  已用 {{ formatCredits(pkg.used) }}
                </span>
              </div>

              <div v-if="pkg.percentRemaining !== null" class="wb-pkg-track">
                <span
                  class="wb-pkg-fill"
                  :style="{ width: `${pkg.percentRemaining}%` }"
                ></span>
              </div>

              <div class="wb-pkg-modal-foot">
                <span
                  v-if="pkg.percentRemaining !== null"
                  class="wb-pkg-percent"
                  data-emphasis
                >
                  {{ pkg.percentRemaining }}%
                </span>
                <span class="wb-pkg-modal-time">
                  <template v-if="pkg.expireAt">
                    {{ formatCountdown(pkg.expireAt, "失效") }} ·
                    {{ pkg.expireAt }}
                  </template>
                  <template v-else-if="pkg.resetAt">
                    {{ formatCountdown(pkg.resetAt, "重置") }} ·
                    {{ pkg.resetAt }}
                  </template>
                  <template v-else>长期有效</template>
                </span>
              </div>
            </div>
          </div>

          <div class="wb-packages-footer">
            <button
              class="wb-packages-close-btn"
              type="button"
              @click="packagesModalOpen = false"
            >
              关闭
            </button>
          </div>
        </div>
      </BaseModal>
    </Teleport>
  </article>
</template>

<script setup>
import { computed, ref } from "vue"
import {
  Bot,
  CalendarCheck,
  CalendarCog,
  ChevronDown,
  ChevronRight,
  Eye,
  KeyRound,
  LogIn,
  RefreshCw,
  Tag,
  Trash2
} from "lucide-vue-next"
import AiIcon from "@/components/AiIcon.vue"
import BaseModal from "@/components/BaseModal.vue"
import { formatCredits, parseWorkBuddyQuota } from "../utils/quotaParser"

const props = defineProps({
  account: { type: Object, required: true },
  busy: { type: Boolean, default: false },
  refreshing: { type: Boolean, default: false },
  gatewayProvider: { type: Object, default: null },
  detectedAgents: { type: Array, default: () => [] },
  runningAgents: { type: Array, default: () => [] },
  activeAgentIds: { type: Array, default: () => [] },
  switchingAgents: { type: Object, default: () => ({}) },
  applyOpen: { type: Boolean, default: false }
})

defineEmits([
  "checkin",
  "config-checkin",
  "refresh-quota",
  "view-quota",
  "refresh-token",
  "reauth",
  "edit-tags",
  "toggle-apply",
  "apply-agent",
  "delete"
])

const canApplyToAgents = computed(() => {
  if (props.account?.isEnterprise) return false
  return Boolean(
    props.gatewayProvider?.id && props.gatewayProvider?.enabled !== false
  )
})

// cliTargets 中的项不一定带 label，按 id 兜底映射，避免下拉项只剩图标。
const agentDisplayName = (agent) =>
  agent?.label ||
  { codex: "Codex", claude: "Claude Code", "claude-desktop": "Claude Desktop" }[
    agent?.id
  ] ||
  agent?.name ||
  agent?.id ||
  ""

const packagesModalOpen = ref(false)
const quota = computed(() => parseWorkBuddyQuota(props.account))
const displayTitle = computed(
  () => props.account.nickname || props.account.email || props.account.id
)

function isLocalToday(ts) {
  const value = Number(ts || 0)
  if (!Number.isFinite(value) || value <= 0) return false
  const date = new Date(value)
  const now = new Date()
  return (
    date.getFullYear() === now.getFullYear() &&
    date.getMonth() === now.getMonth() &&
    date.getDate() === now.getDate()
  )
}

// 优先依据服务端同步回来的签到状态四态（checked_in / inactive / unchecked / unknown），本地当日时间作补充兜底。
const checkinState = computed(() => {
  const remote = props.account?.quotaRaw?.checkinStatus
  const remoteToday =
    remote &&
    isLocalToday(remote.checkedAt || props.account?.quotaRaw?.fetchedAt)
  if (remoteToday) {
    if (remote.todayCheckedIn === true || remote.state === "checked_in") {
      return "checked_in"
    }
    if (remote.active === false || remote.state === "inactive") {
      return "inactive"
    }
    if (remote.todayCheckedIn === false || remote.state === "unchecked") {
      return isLocalToday(props.account?.lastCheckinTime)
        ? "checked_in"
        : "unchecked"
    }
    if (isLocalToday(props.account?.lastCheckinTime)) {
      return "checked_in"
    }
    return "unknown"
  }
  return isLocalToday(props.account?.lastCheckinTime) ? "checked_in" : "unknown"
})

const checkinButtonTitle = computed(() => {
  const remote = props.account?.quotaRaw?.checkinStatus
  if (checkinState.value === "checked_in") {
    const parts = ["今日已签到"]
    if (isLocalToday(props.account?.lastCheckinTime)) {
      const date = new Date(Number(props.account.lastCheckinTime))
      const hh = String(date.getHours()).padStart(2, "0")
      const mm = String(date.getMinutes()).padStart(2, "0")
      parts[0] = `今日已于 ${hh}:${mm} 签到`
    }
    const streak = Number(
      remote?.streakDays || props.account?.checkinStreak || 0
    )
    if (streak > 0) parts.push(`连续签到 ${streak} 天`)
    if (remote?.todayCredit != null)
      parts.push(`今日奖励 ${remote.todayCredit} 积分`)
    return parts.join(" · ")
  }
  if (checkinState.value === "unknown") {
    return remote?.error
      ? `签到状态未知（${remote.error}），可点刷新或手动签到`
      : "签到状态未知，可点刷新或手动签到"
  }
  return "点击执行每日签到"
})

// 与 ServiceProviderCenter 保持同一套套餐中文标签映射。
const planLabel = computed(() => {
  const raw = props.account.planType || props.account.paymentType || ""
  if (!raw) return ""
  const map = {
    free: "免费版",
    FREE: "免费版",
    "free-tier": "免费版",
    plus: "Plus",
    pro: "Pro",
    team: "Team",
    business: "Business",
    enterprise: "Enterprise"
  }
  return map[raw] || map[String(raw).toLowerCase()] || raw
})

function parseTimeMs(raw) {
  if (!raw) return Number.POSITIVE_INFINITY
  const ms = Date.parse(String(raw).replace(" ", "T"))
  return Number.isFinite(ms) ? ms : Number.POSITIVE_INFINITY
}

// 取失效时间与重置时间中较早的一个，用于判断资源包紧急程度。
function getPkgDeadlineMs(pkg) {
  return Math.min(parseTimeMs(pkg.expireAt), parseTimeMs(pkg.resetAt))
}

const allPackages = computed(() => {
  if (!quota.value.hasData || quota.value.unlimited) return []
  const source = quota.value.packages?.length
    ? quota.value.packages
    : quota.value.activePackages || []
  return [...source].sort((a, b) => {
    const rank = (pkg) => (pkg.expired ? 2 : pkg.remaining > 0 ? 0 : 1)
    const diff = rank(a) - rank(b)
    if (diff !== 0) return diff
    return getPkgDeadlineMs(a) - getPkgDeadlineMs(b)
  })
})

const activeWithRemainCount = computed(
  () =>
    allPackages.value.filter((pkg) => !pkg.expired && pkg.remaining > 0).length
)

// 外层展示最近即将失效的 3 个包：优先有剩余额度的未过期包，不足时用其余未过期包补齐。
const expiringPackages = computed(() => {
  const nonExpired = allPackages.value.filter((pkg) => !pkg.expired)
  const withRemain = nonExpired.filter((pkg) => pkg.remaining > 0)
  if (withRemain.length >= 3) return withRemain.slice(0, 3)
  const empty = nonExpired.filter((pkg) => pkg.remaining <= 0)
  return [...withRemain, ...empty].slice(0, 3)
})

function pkgStatusLabel(pkg) {
  if (pkg.expired) return "已过期"
  if (pkg.remaining <= 0) return "已用完"
  const deadline = getPkgDeadlineMs(pkg)
  if (Number.isFinite(deadline) && deadline - Date.now() <= 3 * 86400000) {
    return "即将失效"
  }
  return "可用"
}

function pkgStatusClass(pkg) {
  if (pkg.expired) return "is-expired"
  if (pkg.remaining <= 0) return "is-empty"
  const deadline = getPkgDeadlineMs(pkg)
  if (Number.isFinite(deadline) && deadline - Date.now() <= 3 * 86400000) {
    return "is-soon"
  }
  return "is-ok"
}

const summaryToneClass = computed(() => {
  if (!quota.value.hasData) return "quota-unknown"
  if (quota.value.unlimited) return "quota-ok"
  if (quota.value.percentRemaining !== null) {
    if (quota.value.percentRemaining <= 15) return "quota-danger"
    if (quota.value.percentRemaining <= 35) return "quota-warning"
  }
  return "quota-ok"
})

function pkgToneClass(pkg) {
  if (pkg.expired) return "quota-unknown"
  if (pkg.percentRemaining !== null) {
    if (pkg.percentRemaining <= 15) return "quota-danger"
    if (pkg.percentRemaining <= 35) return "quota-warning"
  }
  return "quota-ok"
}

function pkgTooltip(pkg) {
  const parts = [pkg.name]
  if (pkg.total !== null) {
    parts.push(
      `剩余 ${formatCredits(pkg.remaining)} / ${formatCredits(pkg.total)}`
    )
  } else {
    parts.push(`剩余 ${formatCredits(pkg.remaining)}`)
  }
  if (pkg.resetAt) parts.push(`重置时间：${pkg.resetAt}`)
  if (pkg.expireAt) parts.push(`失效时间：${pkg.expireAt}`)
  return parts.join("\n")
}

// 紧凑倒计时用于外层单行临期条，避免窄宽下出现省略号截断。
function formatPkgShortTime(pkg) {
  const raw = pkg.expireAt || pkg.resetAt
  if (!raw) return "长期"
  const ms = Date.parse(String(raw).replace(" ", "T"))
  if (!Number.isFinite(ms)) return "待定"
  const diffMin = Math.floor((ms - Date.now()) / 60000)
  if (diffMin <= 0) return "即将过期"
  if (diffMin < 60) return `${diffMin}分后`
  const days = Math.floor(diffMin / 1440)
  const hours = Math.floor((diffMin % 1440) / 60)
  if (days === 0) return `${hours}时后`
  if (days < 7) return `${days}天${hours}时`
  return `${days}天后`
}

function formatCountdown(raw, suffix) {
  if (!raw) return ""
  const ms = Date.parse(String(raw).replace(" ", "T"))
  if (!Number.isFinite(ms)) return `${raw} ${suffix}`
  const diffMin = Math.floor((ms - Date.now()) / 60000)
  if (diffMin <= 0) return suffix === "重置" ? "即将重置" : "即将失效"
  const days = Math.floor(diffMin / 1440)
  const hours = Math.floor((diffMin % 1440) / 60)
  const mins = diffMin % 60
  return `${days ? `${days}d ` : ""}${hours}h ${mins}m后${suffix}`
}
</script>

<style scoped lang="less">
.wb-card {
  display: flex;
  flex: none;
  align-items: flex-start;
  gap: 14px;
  padding: 16px 18px 16px 12px;
  border: 1px solid var(--color-line);
  border-radius: 12px;
  background: var(--color-panel);
  transition:
    border-color 0.18s ease,
    background 0.18s ease;

  &:hover {
    border-color: var(--color-info-line);
  }

  &.is-error {
    border-color: var(--color-danger-line);
  }

  .wb-card-avatar {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 32px;
    height: 32px;
    border: 1px solid var(--color-line);
    border-radius: 12px;
    background: var(--color-panel-soft);

    .wb-card-icon {
      width: 22px;
      height: 22px;
    }
  }

  .wb-card-main {
    display: flex;
    flex: 1;
    min-width: 0;
    flex-direction: column;
    gap: 8px;

    .wb-card-title-row {
      display: flex;
      flex-wrap: wrap;
      align-items: center;
      gap: 7px;
      min-width: 0;
      min-height: 32px;

      .wb-card-name {
        overflow: hidden;
        min-width: 0;
        color: var(--color-text);
        font-size: var(--font-size-lg);
        text-overflow: ellipsis;
        white-space: nowrap;
      }

      .wb-running-tag {
        display: inline-flex;
        flex: none;
        align-items: center;
        gap: 5px;
        padding: 2px 7px;
        border-radius: 5px;
        background: var(--color-success-soft);
        color: var(--color-success);
        font-size: var(--font-size-xs);

        .wb-running-dot {
          width: 5px;
          height: 5px;
          border-radius: 50%;
          background: currentColor;
        }
      }

      .wb-pill {
        display: inline-flex;
        flex: none;
        box-sizing: border-box;
        height: 21px;
        align-items: center;
        justify-content: center;
        padding: 0 8px;
        border: 1px solid var(--color-line);
        border-radius: 999px;
        background: var(--color-panel-soft);
        color: var(--color-text-muted);
        font-size: 11.5px;
        line-height: 1;
        white-space: nowrap;

        &.wb-pill-primary {
          border-color: var(--color-primary-solid);
          background: var(--color-primary-soft);
          color: var(--color-primary);
        }

        &.wb-pill-success {
          border-color: var(--color-success-line);
          background: var(--color-success-soft);
          color: var(--color-success);
        }

        &.wb-pill-warning {
          border-color: var(--color-warning-line);
          background: var(--color-warning-soft);
          color: var(--color-warning);
        }

        &.wb-pill-danger {
          border-color: var(--color-danger-line);
          background: var(--color-danger-soft);
          color: var(--color-danger);
        }
      }
    }

    .wb-quota-panel {
      --quota-color: #12b981;
      --quota-bg: #f6fffb;
      display: flex;
      width: 100%;
      max-width: 560px;
      flex-direction: column;
      border: 1px solid var(--color-line);
      border-radius: 8px;
      background: var(--quota-bg);

      &.quota-warning {
        --quota-color: #f59e0b;
        --quota-bg: var(--color-warning-soft);
      }

      &.quota-danger {
        --quota-color: var(--color-danger);
        --quota-bg: var(--color-danger-soft);
      }

      &.quota-unknown {
        --quota-color: var(--color-text-soft);
        --quota-bg: var(--color-panel-soft);
      }

      .wb-quota-summary {
        display: flex;
        flex-direction: column;
        gap: 7px;
        padding: 9px 12px 10px;

        .wb-quota-heading {
          display: flex;
          align-items: center;
          gap: 7px;
          color: var(--color-text-muted);
          font-size: var(--font-size-sm);

          .wb-quota-ring {
            width: 16px;
            height: 16px;
            flex: none;
            box-sizing: border-box;
            border: 3.5px solid var(--quota-color);
            border-radius: 50%;
          }

          .wb-quota-label {
            flex: none;
            color: var(--color-text-muted);
          }

          .wb-quota-stats {
            display: flex;
            align-items: baseline;
            gap: 8px;
            margin-left: auto;
            min-width: 0;

            .wb-quota-amount {
              color: var(--color-text);
              font-variant-numeric: tabular-nums;
              white-space: nowrap;
            }

            .wb-quota-percent {
              color: var(--quota-color);
              font-size: var(--font-size-md);
              font-variant-numeric: tabular-nums;
              line-height: 1;
              white-space: nowrap;
            }

            .wb-quota-hint {
              color: var(--color-text-muted);
              white-space: nowrap;
            }
          }
        }

        .wb-quota-track {
          height: 5px;
          overflow: hidden;
          border-radius: 999px;
          background: var(--color-line);

          .wb-quota-fill {
            display: block;
            height: 100%;
            border-radius: inherit;
            background: var(--quota-color);
            transition: width 0.45s ease;
          }
        }

        .wb-quota-meta {
          display: flex;
          justify-content: flex-end;
          color: var(--color-text-muted);
          font-size: var(--font-size-sm);
        }
      }

      .wb-expiring-bar {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 12px;
        padding: 7px 12px;
        border-top: 1px solid var(--color-line);

        .wb-expiring-list {
          display: flex;
          flex: 1;
          min-width: 0;
          flex-wrap: wrap;
          align-items: center;
          gap: 4px 12px;

          .wb-expiring-label {
            flex: none;
            color: var(--color-text-muted);
            font-size: 12px;
          }

          .wb-expiring-item {
            --dot-color: #12b981;
            display: inline-flex;
            flex: none;
            align-items: center;
            gap: 4px;
            font-size: 12px;
            white-space: nowrap;

            &.quota-warning {
              --dot-color: #f59e0b;
            }

            &.quota-danger {
              --dot-color: var(--color-danger);
            }

            &.quota-unknown {
              --dot-color: var(--color-text-soft);
            }

            .wb-expiring-dot {
              width: 6px;
              height: 6px;
              flex: none;
              border-radius: 50%;
              background: var(--dot-color);
            }

            .wb-expiring-remain {
              color: var(--color-text);
              font-variant-numeric: tabular-nums;
            }

            .wb-expiring-time {
              color: var(--color-text-muted);
              font-variant-numeric: tabular-nums;
            }
          }
        }

        .wb-more-link {
          display: inline-flex;
          flex: none;
          align-items: center;
          gap: 2px;
          padding: 0;
          border: 0;
          background: transparent;
          color: var(--color-primary);
          font-size: 12px;
          white-space: nowrap;
          cursor: pointer;

          &:hover {
            text-decoration: underline;
          }
        }
      }

      &.quota-refreshing {
        .wb-quota-summary {
          .wb-quota-track {
            background-image: linear-gradient(
              100deg,
              transparent 20%,
              var(--quota-color) 50%,
              transparent 80%
            );
            background-size: 200% 100%;
            animation: wb-quota-loading 1.2s linear infinite;

            .wb-quota-fill {
              opacity: 0.45;
            }
          }

          .wb-quota-heading {
            .wb-quota-ring {
              animation: wb-ring-pulse 1.2s ease-in-out infinite;
            }
          }
        }
      }
    }
  }

  .wb-card-actions {
    display: flex;
    flex: none;
    flex-direction: column;
    align-items: flex-end;
    align-self: center;
    gap: 10px;

    .wb-primary-row {
      display: flex;
      align-items: center;
      gap: 8px;

      .wb-apply-wrap {
        position: relative;

        .wb-apply-popover {
          position: absolute;
          top: calc(100% + 6px);
          right: 0;
          z-index: 20;
          min-width: 176px;
          padding: 6px;
          border: 1px solid var(--color-line);
          border-radius: 10px;
          background: var(--color-panel);
          box-shadow: 0 10px 28px rgba(15, 23, 42, 0.12);
          display: flex;
          flex-direction: column;
          gap: 2px;

          .wb-apply-option {
            display: flex;
            align-items: center;
            gap: 8px;
            width: 100%;
            padding: 7px 9px;
            border: 0;
            border-radius: 7px;
            background: transparent;
            color: var(--color-text);
            font-size: 12.5px;
            text-align: left;
            cursor: pointer;

            &:hover:not(:disabled) {
              background: var(--color-panel-soft);
            }

            &.is-active {
              background: var(--color-success-soft);
              color: var(--color-success);
            }

            &:disabled {
              opacity: 0.55;
              cursor: not-allowed;
            }

            .wb-apply-icon {
              width: 15px;
              height: 15px;
              flex: none;
            }

            .wb-apply-fallback {
              flex: none;
            }

            .wb-apply-name {
              flex: 1;
              min-width: 0;
            }

            .wb-apply-badge {
              flex: none;
              font-size: 11px;
              color: var(--color-success);
            }
          }
        }
      }
    }

    .wb-primary-btn {
      display: inline-flex;
      align-items: center;
      gap: 6px;
      height: 32px;
      padding: 0 13px;
      border: 1px solid var(--color-line-strong);
      border-radius: 8px;
      background: var(--color-panel);
      color: var(--color-text);
      font-size: 12.5px;
      cursor: pointer;
      transition: all 0.15s ease;

      &:hover:not(:disabled) {
        border-color: var(--color-primary);
        background: var(--color-primary-soft);
        color: var(--color-primary);
      }

      &.is-danger {
        border-color: var(--color-danger-line);
        background: var(--color-danger-soft);
        color: var(--color-danger);
      }

      &:disabled {
        opacity: 0.55;
        cursor: not-allowed;
      }

      &.is-checked {
        border-color: var(--color-success-line);
        background: var(--color-success-soft);
        color: var(--color-success);
        opacity: 1;
        cursor: default;
      }

      &.is-inactive {
        border-color: var(--color-line);
        background: var(--color-panel-soft);
        color: var(--color-text-muted);
        opacity: 0.85;
        cursor: default;
      }
    }

    .wb-icon-row {
      display: flex;
      align-items: center;
      gap: 6px;

      .wb-icon-btn {
        display: inline-flex;
        align-items: center;
        justify-content: center;
        width: 28px;
        height: 28px;
        border: 0;
        border-radius: 6px;
        background: transparent;
        color: var(--color-text-muted);
        cursor: pointer;
        transition:
          color 0.14s ease,
          background 0.14s ease;

        &:hover:not(:disabled) {
          background: var(--color-primary-soft);
          color: var(--color-primary);
        }

        &.is-refreshing {
          color: var(--color-primary);
        }

        &.is-danger:hover:not(:disabled) {
          background: var(--color-danger-soft);
          color: var(--color-danger);
        }

        &:disabled {
          opacity: 0.45;
          cursor: not-allowed;
        }

        .wb-spin {
          animation: wb-rot 0.9s linear infinite;
        }
      }
    }
  }
}

.wb-packages-modal {
  display: flex;
  flex-direction: column;
  gap: 14px;

  .wb-packages-summary {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 10px;

    .wb-packages-summary-item {
      display: flex;
      flex-direction: column;
      gap: 4px;
      padding: 10px 12px;
      border: 1px solid var(--color-line);
      border-radius: 8px;
      background: var(--color-panel-soft);

      .wb-packages-summary-label {
        font-size: 12px;
        color: var(--color-text-muted);
      }

      .wb-packages-summary-value {
        font-size: 15px;
        color: var(--color-text);
        font-variant-numeric: tabular-nums;
      }
    }
  }

  .wb-packages-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 10px;
    max-height: 440px;
    overflow-y: auto;
    padding-right: 2px;

    .wb-pkg-modal-card {
      --quota-color: #12b981;
      --quota-bg: var(--color-panel);
      display: flex;
      flex-direction: column;
      gap: 8px;
      padding: 10px 12px;
      border: 1px solid var(--color-line);
      border-radius: 8px;
      background: var(--quota-bg);

      &.quota-warning {
        --quota-color: #f59e0b;
        --quota-bg: var(--color-warning-soft);
      }

      &.quota-danger {
        --quota-color: var(--color-danger);
        --quota-bg: var(--color-danger-soft);
      }

      &.quota-unknown {
        --quota-color: var(--color-text-soft);
        --quota-bg: var(--color-panel-soft);
      }

      .wb-pkg-modal-head {
        display: flex;
        align-items: center;
        gap: 7px;

        .wb-pkg-modal-ring {
          width: 16px;
          height: 16px;
          flex: none;
          box-sizing: border-box;
          border: 3.5px solid var(--quota-color);
          border-radius: 50%;
        }

        .wb-pkg-modal-name {
          flex: 1;
          min-width: 0;
          overflow: hidden;
          text-overflow: ellipsis;
          white-space: nowrap;
          font-size: 13px;
          color: var(--color-text);
        }

        .wb-pkg-status-tag {
          flex: none;
          padding: 1px 7px;
          border: 1px solid var(--color-line);
          border-radius: 999px;
          background: var(--color-panel-soft);
          color: var(--color-text-muted);
          font-size: 11px;

          &.is-ok {
            border-color: var(--color-success-line);
            background: var(--color-success-soft);
            color: var(--color-success);
          }

          &.is-soon {
            border-color: var(--color-warning-line);
            background: var(--color-warning-soft);
            color: var(--color-warning);
          }

          &.is-empty {
            border-color: var(--color-danger-line);
            background: var(--color-danger-soft);
            color: var(--color-danger);
          }
        }
      }

      .wb-pkg-modal-usage {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 8px;
        font-size: 12px;
        color: var(--color-text-muted);
        font-variant-numeric: tabular-nums;

        .wb-pkg-modal-num {
          color: var(--color-text);
        }

        .wb-pkg-modal-used {
          color: var(--color-text-muted);
        }
      }

      .wb-pkg-track {
        height: 5px;
        overflow: hidden;
        border-radius: 999px;
        background: var(--color-line);

        .wb-pkg-fill {
          display: block;
          height: 100%;
          border-radius: inherit;
          background: var(--quota-color);
          transition: width 0.45s ease;
        }
      }

      .wb-pkg-modal-foot {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 8px;
        font-size: 12px;
        color: var(--color-text-muted);

        .wb-pkg-percent {
          flex: none;
          color: var(--quota-color);
          font-variant-numeric: tabular-nums;
        }

        .wb-pkg-modal-time {
          min-width: 0;
          overflow: hidden;
          text-overflow: ellipsis;
          white-space: nowrap;
        }
      }
    }
  }

  .wb-packages-footer {
    display: flex;
    justify-content: flex-end;

    .wb-packages-close-btn {
      display: inline-flex;
      align-items: center;
      height: 32px;
      padding: 0 14px;
      border: 1px solid var(--color-line-strong);
      border-radius: 8px;
      background: var(--color-panel);
      color: var(--color-text);
      font-size: 12.5px;
      cursor: pointer;

      &:hover {
        border-color: var(--color-primary);
        background: var(--color-primary-soft);
        color: var(--color-primary);
      }
    }
  }
}

@keyframes wb-rot {
  from {
    transform: rotate(0deg);
  }
  to {
    transform: rotate(360deg);
  }
}

@keyframes wb-quota-loading {
  from {
    background-position: 200% 0;
  }
  to {
    background-position: -200% 0;
  }
}

@keyframes wb-ring-pulse {
  0%,
  100% {
    opacity: 1;
  }
  50% {
    opacity: 0.45;
  }
}
</style>
