<template>
  <BaseModal
    v-if="visible && account"
    :title="`签到设置 · ${account.nickname || account.email || account.id}`"
    width="500px"
    @close="$emit('close')"
  >
    <section class="wb-acc-checkin">
      <div class="wb-acc-row">
        <label class="wb-switch">
          <input v-model="form.enabled" type="checkbox" />
          <span class="wb-switch__track"><i></i></span>
          <span>启用此账号自动签到</span>
        </label>

        <button
          class="wb-btn wb-btn--soft"
          type="button"
          :disabled="checking"
          @click="runNow"
        >
          <CalendarCheck :size="14" />
          {{ checking ? "签到中…" : "立即签到" }}
        </button>
      </div>

      <div class="wb-window-row">
        <span class="wb-label">每日随机时间窗</span>
        <div class="wb-time-inputs">
          <input v-model="form.startTime" type="time" class="wb-time" />
          <span>至</span>
          <input v-model="form.endTime" type="time" class="wb-time" />
        </div>
      </div>

      <div v-if="schedule" class="wb-schedule-info">
        <div>
          <span>今日计划</span>
          <strong>{{ schedule.scheduledTime || "—" }}</strong>
        </div>
        <div>
          <span>当前状态</span>
          <span class="wb-chip" :class="`is-${statusTone}`">
            {{ statusLabel }}
          </span>
        </div>
        <div>
          <span>重试次数</span>
          <strong>{{ schedule.retryCount || 0 }}</strong>
        </div>
      </div>

      <div class="wb-logs-block">
        <h4>最近记录</h4>
        <div v-if="!logs.length" class="wb-empty">暂无签到记录</div>
        <div v-else class="wb-logs">
          <div v-for="log in logs" :key="log.id" class="wb-log">
            <div class="wb-log__top">
              <strong>{{
                log.triggerType === "auto" ? "自动" : "手动"
              }}</strong>
              <span class="wb-chip" :class="`is-${logTone(log.status)}`">
                {{ logText(log.status) }}
              </span>
              <span class="wb-log__time">{{ formatTime(log.createdAt) }}</span>
            </div>
            <div class="wb-log__msg">{{ log.message }}</div>
          </div>
        </div>
      </div>

      <footer class="wb-footer">
        <button class="wb-btn" type="button" @click="$emit('close')">
          关闭
        </button>
        <button
          class="wb-btn wb-btn--primary"
          type="button"
          :disabled="saving"
          @click="save"
        >
          {{ saving ? "保存中…" : "保存设置" }}
        </button>
      </footer>
    </section>
  </BaseModal>
</template>

<script setup>
import { computed, reactive, ref, watch } from "vue"
import { CalendarCheck } from "lucide-vue-next"
import BaseModal from "@/components/BaseModal.vue"
import { workbuddyApi } from "@/api"
import { createMessage } from "@/utils/message"

const props = defineProps({
  visible: { type: Boolean, default: false },
  account: { type: Object, default: null }
})

const emit = defineEmits(["close", "changed"])

const saving = ref(false)
const checking = ref(false)
const schedule = ref(null)
const logs = ref([])
const form = reactive({
  enabled: false,
  startTime: "09:00",
  endTime: "18:00"
})

watch(
  () => [props.visible, props.account?.id],
  async ([open, id]) => {
    if (open && id) {
      await loadOverview()
    }
  },
  { immediate: true }
)

async function loadOverview() {
  if (!props.account?.id) return
  try {
    const res = await workbuddyApi.accountCheckinOverview(props.account.id)
    form.enabled = Boolean(res.enabled)
    form.startTime = res.startTime || "09:00"
    form.endTime = res.endTime || "18:00"
    schedule.value = res.schedule || null
    logs.value = res.logs || []
  } catch (err) {
    createMessage.error(err?.message || String(err))
  }
}

async function save() {
  if (!props.account?.id) return
  saving.value = true
  try {
    const res = await workbuddyApi.saveAccountCheckin({
      accountId: props.account.id,
      enabled: form.enabled,
      startTime: form.startTime,
      endTime: form.endTime
    })
    schedule.value = res.overview?.schedule || schedule.value
    createMessage.success("已保存此账号的自动签到设置")
    emit("changed")
  } catch (err) {
    createMessage.error(err?.message || String(err))
  } finally {
    saving.value = false
  }
}

async function runNow() {
  if (!props.account?.id) return
  checking.value = true
  try {
    const res = await workbuddyApi.checkin(props.account.id)
    if (res.status === "success" || res.status === "already_checked") {
      createMessage.success(res.message || "签到完成")
    } else if (res.status === "inactive") {
      createMessage.warning(res.message || "活动未开启")
    } else {
      createMessage.error(res.message || "签到失败")
    }
    await loadOverview()
    emit("changed")
  } catch (err) {
    createMessage.error(err?.message || String(err))
  } finally {
    checking.value = false
  }
}

function logText(status) {
  const map = {
    success: "签到成功",
    already_checked: "今日已签",
    inactive: "活动未开",
    reauth_required: "需重新授权",
    network_error: "网络错误",
    failed: "失败"
  }
  return map[status] || status || "待执行"
}

function logTone(status) {
  if (status === "success" || status === "already_checked") return "ok"
  if (
    status === "reauth_required" ||
    status === "failed" ||
    status === "network_error"
  )
    return "err"
  return "muted"
}

const statusLabel = computed(() => {
  if (!schedule.value) return "等待执行"
  if (schedule.value.doneToday) {
    return schedule.value.lastStatus === "already_checked"
      ? "今日已签"
      : "已完成"
  }
  if (schedule.value.lastStatus) return logText(schedule.value.lastStatus)
  return form.enabled ? "等待执行" : "未启用"
})

const statusTone = computed(() => {
  if (!schedule.value) return "muted"
  if (schedule.value.doneToday) return "ok"
  return logTone(schedule.value.lastStatus)
})

function formatTime(ts) {
  if (!ts) return ""
  return new Date(Number(ts)).toLocaleString()
}
</script>

<style scoped lang="less">
.wb-acc-checkin {
  display: flex;
  flex-direction: column;
  gap: 14px;
}

.wb-acc-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  padding: 12px 14px;
  border-radius: 10px;
  border: 1px solid var(--color-line);
  background: var(--color-panel-soft);
}

.wb-switch {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  font-size: 13px;
  color: var(--color-text);
  cursor: pointer;

  input {
    position: absolute;
    opacity: 0;
    width: 0;
    height: 0;
  }

  &__track {
    position: relative;
    width: 36px;
    height: 20px;
    border-radius: 999px;
    background: var(--color-line-strong);
    transition: background 0.16s ease;

    i {
      position: absolute;
      top: 2px;
      left: 2px;
      width: 16px;
      height: 16px;
      border-radius: 999px;
      background: #fff;
      transition: transform 0.16s ease;
    }
  }

  input:checked + &__track {
    background: var(--color-primary);

    i {
      transform: translateX(16px);
    }
  }
}

.wb-window-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
}

.wb-label {
  font-size: 12.5px;
  color: var(--color-text-muted);
}

.wb-time-inputs {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  font-size: 12px;
  color: var(--color-text-muted);
}

.wb-time {
  height: 32px;
  padding: 0 8px;
  border: 1px solid var(--color-line);
  border-radius: 7px;
  background: var(--color-panel);
  color: var(--color-text);
  font-size: 12.5px;
}

.wb-schedule-info {
  display: grid;
  grid-template-columns: repeat(3, 1fr);
  gap: 8px;

  > div {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 9px 11px;
    border-radius: 8px;
    border: 1px solid var(--color-line);
    background: var(--color-panel-soft);
    font-size: 12px;

    > span:first-child {
      color: var(--color-text-muted);
    }
  }
}

.wb-logs-block {
  h4 {
    margin: 0 0 8px;
    font-size: 12.5px;
    color: var(--color-text-muted);
  }
}

.wb-logs {
  display: flex;
  flex-direction: column;
  gap: 7px;
  max-height: 220px;
  overflow-y: auto;
}

.wb-log {
  padding: 8px 10px;
  border-radius: 8px;
  border: 1px solid var(--color-line);
  background: var(--color-panel-soft);
  font-size: 12px;

  &__top {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  &__time {
    margin-left: auto;
    font-size: 11px;
    color: var(--color-text-soft);
  }

  &__msg {
    margin-top: 3px;
    color: var(--color-text-muted);
  }
}

.wb-chip {
  width: fit-content;
  font-size: 11px;
  padding: 1px 7px;
  border-radius: 999px;
  border: 1px solid transparent;

  &.is-ok {
    background: var(--color-success-soft);
    border-color: var(--color-success-line);
    color: var(--color-success);
  }

  &.is-err {
    background: var(--color-danger-soft);
    border-color: var(--color-danger-line);
    color: var(--color-danger);
  }

  &.is-muted {
    background: var(--color-panel);
    border-color: var(--color-line);
    color: var(--color-text-muted);
  }
}

.wb-empty {
  padding: 14px;
  text-align: center;
  border-radius: 8px;
  border: 1px dashed var(--color-line-strong);
  font-size: 12px;
  color: var(--color-text-soft);
}

.wb-footer {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
  padding-top: 12px;
  border-top: 1px solid var(--color-line);
}

.wb-btn {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  height: 32px;
  padding: 0 13px;
  border: 1px solid var(--color-line);
  border-radius: 8px;
  background: var(--color-panel);
  color: var(--color-text);
  font-size: 12.5px;
  font-weight: 500;
  cursor: pointer;

  &--soft {
    border-color: var(--color-info-line);
    background: var(--color-primary-soft);
    color: var(--color-primary);
  }

  &--primary {
    border-color: var(--color-primary-solid);
    background: var(--color-primary-solid);
    color: #fff;
  }

  &:disabled {
    opacity: 0.55;
    cursor: not-allowed;
  }
}
</style>
