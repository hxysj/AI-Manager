<template>
  <div v-if="mode === 'bar'" class="vault-bar">
    <div class="vault-bar-info">
      <ShieldCheck :size="15" class="vault-ok" />
      <span>加密便签已解锁</span>
      <span class="vault-muted"
        >（15 分钟无操作自动锁定 · 复用现有便签创建与编辑）</span
      >
    </div>
    <div class="vault-bar-actions">
      <button class="vault-btn" type="button" @click="openPasswordModal">
        <KeyRound :size="14" /><span>修改密码</span>
      </button>
      <button class="vault-btn" type="button" @click="handleLock">
        <Lock :size="14" /><span>立即锁定</span>
      </button>
      <button
        class="vault-btn vault-btn-danger-ghost"
        type="button"
        @click="openDisableModal"
      >
        <ShieldOff :size="14" /><span>关闭功能</span>
      </button>
    </div>

    <BaseModal
      v-if="passwordModalOpen"
      class="vault-modal"
      title="修改加密便签密码"
      @close="passwordModalOpen = false"
    >
      <form class="vault-form" @submit.prevent="handleChangePassword">
        <p v-if="error" class="vault-error" role="alert">{{ error }}</p>
        <label class="vault-field">
          <span>当前密码</span>
          <input
            v-model="pwdForm.currentPassword"
            class="vault-input"
            type="password"
            autocomplete="current-password"
            required
          />
        </label>
        <label class="vault-field">
          <span>新密码</span>
          <input
            v-model="pwdForm.newPassword"
            class="vault-input"
            type="password"
            autocomplete="new-password"
            placeholder="至少 4 位字符"
            required
          />
        </label>
        <label class="vault-field">
          <span>确认新密码</span>
          <input
            v-model="pwdForm.confirmPassword"
            class="vault-input"
            type="password"
            autocomplete="new-password"
            required
          />
        </label>
        <label class="vault-field">
          <span>密码提示（可选）</span>
          <input
            v-model="pwdForm.hint"
            class="vault-input"
            type="text"
            maxlength="80"
          />
        </label>
        <div class="vault-modal-actions">
          <button
            class="vault-btn"
            type="button"
            @click="passwordModalOpen = false"
          >
            取消
          </button>
          <button
            class="vault-btn vault-btn-primary"
            type="submit"
            :disabled="submitting"
          >
            {{ submitting ? "重新加密中…" : "确认修改" }}
          </button>
        </div>
      </form>
    </BaseModal>

    <BaseModal
      v-if="disableModalOpen"
      class="vault-modal"
      title="关闭加密便签"
      @close="disableModalOpen = false"
    >
      <form class="vault-form" @submit.prevent="handleDisable">
        <p v-if="error" class="vault-error" role="alert">{{ error }}</p>
        <p class="vault-muted">
          关闭后将锁定并隐藏已加密的便签，下次开启需验证原密码。
        </p>
        <label class="vault-field">
          <span>验证当前密码</span>
          <input
            v-model="disableForm.password"
            class="vault-input"
            type="password"
            autocomplete="current-password"
            required
          />
        </label>
        <label class="vault-checkbox">
          <input v-model="disableForm.clearData" type="checkbox" />
          <span>同时彻底删除所有已加密便签（不可恢复）</span>
        </label>
        <div class="vault-modal-actions">
          <button
            class="vault-btn"
            type="button"
            @click="disableModalOpen = false"
          >
            取消
          </button>
          <button
            class="vault-btn vault-btn-danger"
            type="submit"
            :disabled="submitting"
          >
            {{ submitting ? "处理中…" : "确认关闭" }}
          </button>
        </div>
      </form>
    </BaseModal>
  </div>

  <BaseModal
    v-else-if="mode === 'modal'"
    class="vault-modal"
    :title="
      !status.enabled
        ? status.configured
          ? '重新开启加密便签'
          : '开启加密便签'
        : '解锁加密便签'
    "
    @close="emit('close')"
  >
    <div v-if="!status.enabled" class="vault-modal-body">
      <p class="vault-desc">
        <template v-if="status.configured">
          加密便签当前已关闭，原有
          {{ status.itemCount }}
          条已加密便签仍安全保留。输入原密码即可重新开启。
        </template>
        <template v-else>
          开启后，你可以在创建或编辑任意便签时勾选「加密此便签」。加密便签使用本地
          AES-256-GCM 加密，随主库备份，必须输入正确密码才能查看和编辑。
        </template>
      </p>
      <p v-if="error" class="vault-error" role="alert">{{ error }}</p>
      <form class="vault-form" @submit.prevent="handleEnable">
        <label class="vault-field">
          <span>{{ status.configured ? "输入原密码" : "设置访问密码" }}</span>
          <div class="vault-input-wrap">
            <input
              v-model="enableForm.password"
              class="vault-input"
              :type="showPwd ? 'text' : 'password'"
              autocomplete="new-password"
              :placeholder="
                status.configured ? '请输入之前设置的密码' : '至少 4 位字符'
              "
              required
            />
            <button
              type="button"
              class="vault-icon-btn"
              @click="showPwd = !showPwd"
            >
              <EyeOff v-if="showPwd" :size="15" />
              <Eye v-else :size="15" />
            </button>
          </div>
        </label>
        <label v-if="!status.configured" class="vault-field">
          <span>确认访问密码</span>
          <input
            v-model="enableForm.confirmPassword"
            class="vault-input"
            :type="showPwd ? 'text' : 'password'"
            autocomplete="new-password"
            placeholder="再次输入密码"
            required
          />
        </label>
        <label v-if="!status.configured" class="vault-field">
          <span>密码提示（可选）</span>
          <input
            v-model="enableForm.hint"
            class="vault-input"
            type="text"
            maxlength="80"
            placeholder="仅用于提醒自己，请勿填写密码本身"
          />
        </label>
        <p class="vault-muted">
          密码仅用于本地派生密钥，忘记密码将无法解密已加密的便签。
        </p>
        <div class="vault-modal-actions">
          <button class="vault-btn" type="button" @click="emit('close')">
            取消
          </button>
          <button
            class="vault-btn vault-btn-primary"
            type="submit"
            :disabled="submitting"
          >
            <LockOpen :size="15" />
            <span>{{
              submitting
                ? "处理中…"
                : status.configured
                  ? "验证密码并重新开启"
                  : "开启加密便签"
            }}</span>
          </button>
        </div>
      </form>
    </div>

    <div v-else class="vault-modal-body">
      <p v-if="error" class="vault-error" role="alert">{{ error }}</p>
      <form class="vault-form" @submit.prevent="handleUnlock">
        <label class="vault-field">
          <div class="vault-field-head">
            <span>访问密码</span>
            <span v-if="status.hint" class="vault-hint">
              密码提示：{{ status.hint }}
            </span>
          </div>
          <div class="vault-input-wrap">
            <input
              ref="unlockInput"
              v-model="unlockPassword"
              class="vault-input"
              :type="showPwd ? 'text' : 'password'"
              autocomplete="current-password"
              placeholder="输入加密便签密码"
              required
            />
            <button
              type="button"
              class="vault-icon-btn"
              @click="showPwd = !showPwd"
            >
              <EyeOff v-if="showPwd" :size="15" />
              <Eye v-else :size="15" />
            </button>
          </div>
        </label>
        <div class="vault-modal-actions">
          <button class="vault-btn" type="button" @click="emit('close')">
            取消
          </button>
          <button
            class="vault-btn vault-btn-primary"
            type="submit"
            :disabled="submitting"
          >
            <LockOpen :size="15" />
            <span>{{ submitting ? "解锁中…" : "解锁进入" }}</span>
          </button>
        </div>
      </form>
    </div>
  </BaseModal>

  <section v-else class="vault-gate-wrap">
    <div v-if="!status.enabled" class="vault-card">
      <div class="vault-badge"><ShieldCheck :size="28" /></div>
      <h3 class="vault-title">
        {{ status.configured ? "重新开启加密便签" : "开启加密便签" }}
      </h3>
      <p class="vault-desc">
        <template v-if="status.configured">
          加密便签当前已关闭，原有
          {{ status.itemCount }}
          条已加密便签仍安全保留。输入原密码即可重新开启。
        </template>
        <template v-else>
          开启后，你可以在创建或编辑任意便签时勾选「加密此便签」。加密便签使用本地
          AES-256-GCM 加密，随主库备份，必须输入正确密码才能查看和编辑。
        </template>
      </p>
      <p v-if="error" class="vault-error" role="alert">{{ error }}</p>
      <form class="vault-form" @submit.prevent="handleEnable">
        <label class="vault-field">
          <span>{{ status.configured ? "输入原密码" : "设置访问密码" }}</span>
          <div class="vault-input-wrap">
            <input
              v-model="enableForm.password"
              class="vault-input"
              :type="showPwd ? 'text' : 'password'"
              autocomplete="new-password"
              :placeholder="
                status.configured ? '请输入之前设置的密码' : '至少 4 位字符'
              "
              required
            />
            <button
              type="button"
              class="vault-icon-btn"
              @click="showPwd = !showPwd"
            >
              <EyeOff v-if="showPwd" :size="15" />
              <Eye v-else :size="15" />
            </button>
          </div>
        </label>
        <label v-if="!status.configured" class="vault-field">
          <span>确认访问密码</span>
          <input
            v-model="enableForm.confirmPassword"
            class="vault-input"
            :type="showPwd ? 'text' : 'password'"
            autocomplete="new-password"
            placeholder="再次输入密码"
            required
          />
        </label>
        <label v-if="!status.configured" class="vault-field">
          <span>密码提示（可选）</span>
          <input
            v-model="enableForm.hint"
            class="vault-input"
            type="text"
            maxlength="80"
            placeholder="仅用于提醒自己，请勿填写密码本身"
          />
        </label>
        <button
          class="vault-btn vault-btn-primary vault-btn-block"
          type="submit"
          :disabled="submitting"
        >
          <LockOpen :size="15" />
          <span>{{
            submitting
              ? "处理中…"
              : status.configured
                ? "验证密码并重新开启"
                : "开启加密便签"
          }}</span>
        </button>
      </form>
      <p class="vault-muted">
        密码仅用于本地派生密钥，忘记密码将无法解密已加密的便签。
      </p>
    </div>

    <div v-else class="vault-card">
      <div class="vault-badge"><Lock :size="28" /></div>
      <h3 class="vault-title">加密便签已锁定</h3>
      <p v-if="status.hint" class="vault-hint">密码提示：{{ status.hint }}</p>
      <p v-if="error" class="vault-error" role="alert">{{ error }}</p>
      <form class="vault-form" @submit.prevent="handleUnlock">
        <label class="vault-field">
          <span>访问密码</span>
          <div class="vault-input-wrap">
            <input
              ref="unlockInput"
              v-model="unlockPassword"
              class="vault-input"
              :type="showPwd ? 'text' : 'password'"
              autocomplete="current-password"
              placeholder="输入加密便签密码"
              required
            />
            <button
              type="button"
              class="vault-icon-btn"
              @click="showPwd = !showPwd"
            >
              <EyeOff v-if="showPwd" :size="15" />
              <Eye v-else :size="15" />
            </button>
          </div>
        </label>
        <button
          class="vault-btn vault-btn-primary vault-btn-block"
          type="submit"
          :disabled="submitting"
        >
          <LockOpen :size="15" />
          <span>{{ submitting ? "解锁中…" : "解锁进入" }}</span>
        </button>
      </form>
    </div>
  </section>
</template>

<script setup>
import { nextTick, onMounted, ref } from "vue"
import {
  Eye,
  EyeOff,
  KeyRound,
  Lock,
  LockOpen,
  ShieldCheck,
  ShieldOff
} from "lucide-vue-next"
import BaseModal from "@/components/BaseModal.vue"
import { quickNotesApi } from "@/api/modules/quick-notes"

const props = defineProps({
  status: {
    type: Object,
    default: () => ({
      configured: false,
      enabled: false,
      unlocked: false,
      hint: "",
      itemCount: 0
    })
  },
  mode: { type: String, default: "gate" }
})
const emit = defineEmits(["updated", "close"])

const submitting = ref(false)
const error = ref("")
const showPwd = ref(false)
const unlockInput = ref(null)
const unlockPassword = ref("")
const enableForm = ref({ password: "", confirmPassword: "", hint: "" })
const passwordModalOpen = ref(false)
const pwdForm = ref({
  currentPassword: "",
  newPassword: "",
  confirmPassword: "",
  hint: ""
})
const disableModalOpen = ref(false)
const disableForm = ref({ password: "", clearData: false })

function formatError(err) {
  return String(err?.message || err || "操作失败").replace(
    /^系统调用失败[：:]\s*/,
    ""
  )
}

async function handleEnable() {
  error.value = ""
  if (
    !props.status.configured &&
    enableForm.value.password !== enableForm.value.confirmPassword
  ) {
    error.value = "两次输入的密码不一致"
    return
  }
  submitting.value = true
  try {
    const res = await quickNotesApi.invoke("vault-enable", {
      ...enableForm.value
    })
    enableForm.value = { password: "", confirmPassword: "", hint: "" }
    emit("updated", res)
  } catch (err) {
    error.value = formatError(err)
  } finally {
    submitting.value = false
  }
}

async function handleUnlock() {
  error.value = ""
  submitting.value = true
  try {
    const res = await quickNotesApi.invoke("vault-unlock", {
      password: unlockPassword.value
    })
    unlockPassword.value = ""
    emit("updated", res)
  } catch (err) {
    error.value = formatError(err)
  } finally {
    submitting.value = false
  }
}

async function handleLock() {
  error.value = ""
  await quickNotesApi.invoke("vault-lock", {})
  emit("updated", { ...props.status, unlocked: false })
}

function openPasswordModal() {
  error.value = ""
  pwdForm.value = {
    currentPassword: "",
    newPassword: "",
    confirmPassword: "",
    hint: props.status.hint || ""
  }
  passwordModalOpen.value = true
}

async function handleChangePassword() {
  error.value = ""
  if (pwdForm.value.newPassword !== pwdForm.value.confirmPassword) {
    error.value = "两次输入的新密码不一致"
    return
  }
  submitting.value = true
  try {
    const res = await quickNotesApi.invoke("vault-change-password", {
      ...pwdForm.value
    })
    passwordModalOpen.value = false
    emit("updated", { ...props.status, hint: res?.hint ?? pwdForm.value.hint })
  } catch (err) {
    error.value = formatError(err)
  } finally {
    submitting.value = false
  }
}

function openDisableModal() {
  error.value = ""
  disableForm.value = { password: "", clearData: false }
  disableModalOpen.value = true
}

async function handleDisable() {
  error.value = ""
  submitting.value = true
  try {
    const res = await quickNotesApi.invoke("vault-disable", {
      ...disableForm.value
    })
    disableModalOpen.value = false
    emit("updated", res)
  } catch (err) {
    error.value = formatError(err)
  } finally {
    submitting.value = false
  }
}

onMounted(async () => {
  if (
    (props.mode === "gate" || props.mode === "modal") &&
    props.status.enabled &&
    !props.status.unlocked
  ) {
    await nextTick()
    unlockInput.value?.focus()
  }
})
</script>

<style scoped lang="less">
.vault-bar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  flex-wrap: wrap;
  gap: 8px;
  padding: 9px 12px;
  margin-bottom: 10px;
  border: 1px solid var(--color-line);
  border-radius: 10px;
  background: var(--color-panel-soft);

  .vault-bar-info {
    display: flex;
    align-items: center;
    gap: 7px;
    font-size: var(--font-size-sm);

    .vault-ok {
      color: var(--color-success, #10b981);
    }
  }

  .vault-bar-actions {
    display: flex;
    align-items: center;
    gap: 6px;
  }
}

.vault-modal {
  &.base-modal {
    :deep(.base-modal__panel) {
      width: min(420px, calc(100vw - 48px));
      border-radius: 12px;
    }

    :deep(.base-modal__header) {
      align-items: center;
      padding: 18px 20px 12px;
    }

    :deep(.base-modal__header h2) {
      font-size: var(--font-size-lg);
      line-height: 1.3;
    }

    :deep(.base-modal__close) {
      width: 30px;
      height: 30px;
      font-size: 18px;
    }

    :deep(.base-modal__content) {
      padding: 4px 20px 20px;
    }
  }

  .vault-modal-body {
    display: flex;
    flex-direction: column;
    gap: 12px;

    .vault-hint {
      align-self: flex-start;
    }
  }
}

.vault-gate-wrap {
  display: flex;
  justify-content: center;
  padding: 28px 16px;

  .vault-card {
    width: 100%;
    max-width: 430px;
    padding: 26px 24px;
    border: 1px solid var(--color-line);
    border-radius: 14px;
    background: var(--color-panel);
    display: flex;
    flex-direction: column;
    align-items: center;
    text-align: center;
    gap: 11px;

    .vault-badge {
      width: 50px;
      height: 50px;
      border-radius: 14px;
      display: flex;
      align-items: center;
      justify-content: center;
      background: var(--color-primary-soft);
      color: var(--color-primary);
    }

    .vault-title {
      margin: 0;
      font-size: 17px;
    }
  }
}

.vault-desc {
  margin: 0;
  font-size: var(--font-size-sm);
  line-height: 1.6;
  color: var(--color-text-muted);
}

.vault-hint {
  margin: 0;
  padding: 3px 10px;
  border-radius: 999px;
  font-size: var(--font-size-xs);
  background: var(--color-primary-soft);
  color: var(--color-primary);
}

.vault-error {
  width: 100%;
  box-sizing: border-box;
  margin: 0;
  padding: 7px 10px;
  border-radius: 8px;
  font-size: var(--font-size-xs);
  text-align: left;
  background: rgba(239, 68, 68, 0.12);
  color: var(--color-danger, #ef4444);
}

.vault-muted {
  margin: 0;
  font-size: var(--font-size-xs);
  color: var(--color-text-muted);
}

.vault-form {
  width: 100%;
  display: flex;
  flex-direction: column;
  gap: 11px;
  text-align: left;

  .vault-field {
    display: flex;
    flex-direction: column;
    gap: 5px;
    font-size: var(--font-size-xs);
    color: var(--color-text-muted);

    .vault-field-head {
      display: flex;
      align-items: center;
      justify-content: space-between;
      gap: 8px;
    }

    .vault-input {
      width: 100%;
      height: 36px;
      box-sizing: border-box;
      padding: 0 11px;
      border: 1px solid var(--color-line);
      border-radius: 8px;
      background: var(--color-panel);
      color: var(--color-text);
      font: inherit;
      font-size: var(--font-size-sm);

      &:focus {
        outline: none;
        border-color: var(--color-primary);
        box-shadow: 0 0 0 3px var(--color-primary-soft);
      }
    }

    .vault-input-wrap {
      display: flex;
      align-items: center;
      gap: 6px;

      .vault-input {
        flex: 1;
        min-width: 0;
      }

      .vault-icon-btn {
        display: inline-flex;
        align-items: center;
        justify-content: center;
        width: 36px;
        height: 36px;
        flex: none;
        border: 1px solid var(--color-line);
        border-radius: 8px;
        background: var(--color-panel);
        color: var(--color-text-muted);
        cursor: pointer;

        :deep(.lucide) {
          display: block;
        }

        &:hover {
          background: var(--color-panel-soft);
          color: var(--color-text);
        }
      }
    }
  }

  .vault-checkbox {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: var(--font-size-sm);
    color: var(--color-text);
    cursor: pointer;
  }

  .vault-modal-actions {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 4px;
    padding-top: 12px;
    border-top: 1px solid var(--color-line);
  }
}

.vault-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 5px;
  height: 34px;
  padding: 0 13px;
  border: 1px solid var(--color-line);
  border-radius: 8px;
  background: var(--color-panel);
  color: var(--color-text);
  font: inherit;
  font-size: var(--font-size-sm);
  line-height: 1;
  cursor: pointer;
  transition:
    background-color 0.15s ease,
    border-color 0.15s ease,
    opacity 0.15s ease;

  :deep(.lucide) {
    display: block;
    flex: none;
    transform: translateY(-1px);
  }

  &:hover:not(:disabled) {
    background: var(--color-panel-soft);
  }

  &:disabled {
    opacity: 0.6;
    cursor: not-allowed;
  }

  &.vault-btn-primary {
    border-color: var(--color-primary);
    background: var(--color-primary);
    color: #fff;

    &:hover:not(:disabled) {
      filter: brightness(0.96);
    }
  }

  &.vault-btn-danger {
    border-color: var(--color-danger, #ef4444);
    background: var(--color-danger, #ef4444);
    color: #fff;
  }

  &.vault-btn-danger-ghost {
    color: var(--color-danger, #ef4444);
    border-color: rgba(239, 68, 68, 0.3);
  }

  &.vault-btn-block {
    width: 100%;
    height: 38px;
  }
}
</style>
