<template>
  <article
    class="provider-card wb-card"
    :class="{
      'provider-card-error': account.status === 'WORKBUDDY_REAUTH_REQUIRED'
    }"
  >
    <span class="provider-avatar">
      <AiIcon
        name="codebuddy.svg"
        class="provider-avatar-icon"
        alt="WorkBuddy 图标"
      />
    </span>

    <div class="provider-main">
      <div class="provider-title">
        <span class="provider-name" data-emphasis :title="displayTitle">
          {{ displayTitle }}
        </span>
        <span class="provider-tag wb-tag-domain">
          {{
            account.domain === "workbuddy_ai"
              ? "WorkBuddy 国际"
              : "WorkBuddy 国内"
          }}
        </span>
        <span
          v-if="account.planType || account.paymentType"
          class="provider-tag provider-plan-tag"
        >
          {{ account.planType || account.paymentType }}
        </span>
        <span v-if="account.isEnterprise" class="provider-tag wb-tag-ent">
          企业版
        </span>
        <span
          v-else-if="account.codexAcpEligible"
          class="provider-tag wb-tag-codex"
        >
          可接 Codex
        </span>
        <span
          v-if="account.autoCheckinEnabled"
          class="provider-tag wb-tag-auto"
          :title="`自动签到 ${account.autoCheckinStart || '09:00'}–${account.autoCheckinEnd || '18:00'}`"
        >
          自动签到
        </span>
        <span
          v-if="account.status === 'WORKBUDDY_REAUTH_REQUIRED'"
          class="provider-tag missing-tag"
          :title="account.statusReason || '需要重新授权'"
        >
          需重新授权
        </span>
        <span
          v-for="tag in account.tags || []"
          :key="tag"
          class="provider-tag wb-tag-custom"
        >
          {{ tag }}
        </span>
      </div>

      <div class="wb-card__meta">
        <span v-if="account.email && account.email !== displayTitle">{{
          account.email
        }}</span>
        <span v-if="account.uid" :title="account.uid">UID {{ shortUid }}</span>
        <span>
          签到：
          <strong v-if="account.lastCheckinTime">{{
            formatDateTime(account.lastCheckinTime)
          }}</strong>
          <span v-else class="wb-muted">未记录</span>
          <template v-if="account.checkinStreak > 0">
            <span class="wb-streak">
              · 连续 {{ account.checkinStreak }} 天</span
            >
          </template>
        </span>
      </div>

      <div class="wb-quota">
        <div class="wb-quota__info">
          <template v-if="quota.hasData">
            <span class="wb-quota__value">
              剩余 <strong>{{ formatCredits(quota.remaining) }}</strong> /
              {{ formatCredits(quota.total) }}
            </span>
            <span class="wb-quota__pct" :class="{ 'is-low': quota.isLow }">
              {{ quota.percentRemaining }}%
            </span>
            <span v-if="quota.resetAt" class="wb-muted"
              >· 重置 {{ quota.resetAt }}</span
            >
          </template>
          <span v-else class="wb-muted">暂无额度数据</span>
          <span
            v-if="quota.lastError"
            class="wb-err-text"
            :title="quota.lastError"
          >
            刷新失败（保留旧额度）
          </span>
        </div>
        <div v-if="quota.hasData" class="wb-quota__track">
          <div
            class="wb-quota__fill"
            :class="{ 'is-low': quota.isLow }"
            :style="{ width: `${quota.percentRemaining}%` }"
          ></div>
        </div>
      </div>
    </div>

    <div class="provider-actions">
      <button
        v-if="account.status === 'WORKBUDDY_REAUTH_REQUIRED'"
        class="btn provider-reauth-button"
        type="button"
        :disabled="busy"
        @click="$emit('reauth', account)"
      >
        <LogIn :size="14" />重新授权
      </button>
      <button
        v-else
        class="btn wb-checkin-btn"
        type="button"
        :disabled="busy"
        @click="$emit('checkin', account)"
      >
        <CalendarCheck :size="14" />签到
      </button>

      <div class="icon-actions">
        <button
          class="icon-button"
          type="button"
          title="签到设置与日志"
          aria-label="签到设置与日志"
          @click="$emit('config-checkin', account)"
        >
          <CalendarCog :size="15" />
        </button>
        <button
          class="icon-button"
          type="button"
          title="刷新额度"
          aria-label="刷新额度"
          :disabled="busy"
          @click="$emit('refresh-quota', account)"
        >
          <RefreshCw :size="15" />
        </button>
        <button
          class="icon-button"
          type="button"
          title="额度明细"
          aria-label="额度明细"
          @click="$emit('view-quota', account)"
        >
          <Eye :size="15" />
        </button>
        <button
          class="icon-button"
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
          class="icon-button"
          type="button"
          title="续期 Token"
          aria-label="续期 Token"
          :disabled="busy"
          @click="$emit('refresh-token', account)"
        >
          <KeyRound :size="15" />
        </button>
        <button
          class="icon-button icon-danger"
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
  </article>
</template>

<script setup>
import { computed } from "vue"
import {
  CalendarCheck,
  CalendarCog,
  Eye,
  KeyRound,
  LogIn,
  RefreshCw,
  Tag,
  Trash2
} from "lucide-vue-next"
import AiIcon from "@/components/AiIcon.vue"
import { formatCredits, parseWorkBuddyQuota } from "../utils/quotaParser"

const props = defineProps({
  account: { type: Object, required: true },
  busy: { type: Boolean, default: false }
})

defineEmits([
  "checkin",
  "config-checkin",
  "refresh-quota",
  "view-quota",
  "refresh-token",
  "reauth",
  "edit-tags",
  "delete"
])

const quota = computed(() => parseWorkBuddyQuota(props.account))
const displayTitle = computed(
  () => props.account.nickname || props.account.email || props.account.id
)
const shortUid = computed(() => {
  const uid = String(props.account.uid || "")
  return uid.length > 14 ? `${uid.slice(0, 6)}…${uid.slice(-4)}` : uid
})

function formatDateTime(ts) {
  if (!ts) return ""
  const d = new Date(Number(ts))
  const mm = String(d.getMonth() + 1).padStart(2, "0")
  const dd = String(d.getDate()).padStart(2, "0")
  const hh = String(d.getHours()).padStart(2, "0")
  const mi = String(d.getMinutes()).padStart(2, "0")
  return `${mm}-${dd} ${hh}:${mi}`
}
</script>

<style scoped lang="less">
.wb-tag-domain {
  background: var(--color-success-soft);
  color: var(--color-success);
  border-color: var(--color-success-line);
}

.wb-tag-ent {
  background: var(--color-warning-soft);
  color: var(--color-warning);
  border-color: var(--color-warning-line);
}

.wb-tag-codex {
  background: var(--color-primary-soft);
  color: var(--color-primary);
  border-color: var(--color-info-line);
}

.wb-tag-auto {
  background: var(--color-success-soft);
  color: var(--color-success);
  border-color: var(--color-success-line);
}

.wb-tag-custom {
  background: var(--color-panel-soft);
  color: var(--color-text-muted);
}

.wb-card__meta {
  display: flex;
  flex-wrap: wrap;
  gap: 4px 12px;
  margin-top: 5px;
  font-size: 12px;
  color: var(--color-text-muted);
}

.wb-streak {
  color: var(--color-success);
  font-weight: 600;
}

.wb-quota {
  display: flex;
  flex-direction: column;
  gap: 5px;
  margin-top: 8px;
  max-width: 420px;

  &__info {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    color: var(--color-text-muted);
  }

  &__value strong {
    color: var(--color-text);
  }

  &__pct {
    font-weight: 600;
    color: var(--color-success);

    &.is-low {
      color: var(--color-danger);
    }
  }

  &__track {
    height: 6px;
    border-radius: 999px;
    background: var(--color-panel-soft);
    border: 1px solid var(--color-line);
    overflow: hidden;
  }

  &__fill {
    height: 100%;
    border-radius: 999px;
    background: var(--color-primary);
    transition: width 0.25s ease;

    &.is-low {
      background: var(--color-danger);
    }
  }
}

.wb-checkin-btn {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  height: 30px;
  padding: 0 11px;
  border-color: var(--color-info-line);
  background: var(--color-primary-soft);
  color: var(--color-primary);
  font-size: 12px;
  font-weight: 600;

  &:hover:not(:disabled) {
    border-color: var(--color-primary);
  }
}

.wb-muted {
  color: var(--color-text-soft);
}

.wb-err-text {
  color: var(--color-danger);
  font-weight: 500;
}
</style>
