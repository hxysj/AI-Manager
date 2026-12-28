<template>
  <BaseModal
    v-if="visible && account"
    :title="drawerTitle"
    :description="account.email || account.uid || ''"
    width="520px"
    @close="$emit('close')"
  >
    <section class="wb-quota-detail">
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
          <span>剩余</span>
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

      <div v-if="quota.notifyZh || quota.notifyEn" class="wb-block">
        <h4>用量提醒</h4>
        <p>{{ quota.notifyZh || quota.notifyEn }}</p>
      </div>

      <div class="wb-block">
        <h4>资源包明细</h4>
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

      <footer class="wb-foot">
        <span>{{
          quota.fetchedAt
            ? `最后更新：${formatTime(quota.fetchedAt)}`
            : "尚未刷新"
        }}</span>
        <button class="wb-btn" type="button" @click="$emit('close')">
          关闭
        </button>
      </footer>
    </section>
  </BaseModal>
</template>

<script setup>
import { computed } from "vue"
import BaseModal from "@/components/BaseModal.vue"
import { formatCredits, parseWorkBuddyQuota } from "../utils/quotaParser"

const props = defineProps({
  visible: { type: Boolean, default: false },
  account: { type: Object, default: null }
})

defineEmits(["close"])

const quota = computed(() => parseWorkBuddyQuota(props.account))
const drawerTitle = computed(() =>
  props.account
    ? `额度明细 · ${props.account.nickname || props.account.email || props.account.id}`
    : "额度明细"
)

function formatTime(ts) {
  if (!ts) return ""
  return new Date(Number(ts)).toLocaleString()
}
</script>

<style scoped lang="less">
.wb-quota-detail {
  display: flex;
  flex-direction: column;
  gap: 14px;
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

.wb-block {
  h4 {
    margin: 0 0 8px;
    font-size: 13px;
    color: var(--color-text);
  }

  p {
    margin: 0;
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

.wb-empty {
  padding: 16px;
  text-align: center;
  border-radius: 9px;
  border: 1px dashed var(--color-line-strong);
  font-size: 12px;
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
