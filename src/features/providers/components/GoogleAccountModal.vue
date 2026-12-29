<template>
  <BaseModal :title="modalTitle" width="460px" @close="close">
    <section class="google-account">
      <p v-if="recoveryNotice" class="google-notice" role="status">
        {{ recoveryNotice }}
      </p>

      <!-- 顶部身份与 CLI 状态合并为一行，避免重复说明 -->
      <div class="google-top-row">
        <div class="google-brand">
          <AiIcon class="google-icon" name="google" alt="Google" />
          <div class="google-brand-text">
            <span class="google-brand-title">{{
              account?.google?.email || account?.google?.name || "Google 账号"
            }}</span>
            <span v-if="account?.google?.plan" class="google-plan">{{
              planLabel
            }}</span>
          </div>
        </div>

        <div class="google-cli-pill" :class="cliPillClass">
          <span class="google-cli-dot"></span>
          <span>{{ cliStatusText }}</span>
          <button
            v-if="!waiting"
            class="google-pill-action"
            type="button"
            :disabled="cliLoading"
            title="重新检测 Antigravity CLI"
            @click="agyLogin.detectCli()"
          >
            {{ cliLoading ? "检测中" : "重检" }}
          </button>
        </div>
      </div>

      <!-- CLI 不可用时提供内联一键安装 / 升级 -->
      <div
        v-if="
          cliInfo && (!cliInfo.installed || !cliInfo.capabilities?.unifiedLogin)
        "
        class="google-cli-install"
        role="status"
      >
        <div class="google-cli-install-row">
          <span class="google-cli-install-text">
            {{
              installing
                ? installState.message
                : !cliInfo.installed
                  ? "未检测到 agy CLI"
                  : `agy 不兼容${cliInfo.version ? `（v${cliInfo.version}）` : ""}`
            }}
          </span>
          <button
            v-if="installing"
            class="google-pill-action"
            type="button"
            @click="cancelInstall"
          >
            取消
          </button>
          <button
            v-else
            class="google-inline-install-btn"
            type="button"
            :disabled="cliLoading || busy"
            @click="startInstall"
          >
            {{ cliInfo.installed ? "一键升级" : "一键安装" }}
          </button>
        </div>
        <div v-if="installing" class="google-progress-track">
          <span
            class="google-progress-fill"
            :style="{ width: `${installState.progress || 8}%` }"
          ></span>
        </div>
      </div>

      <!-- 初始 / 失败重试状态：保留代理输入便于直接调整 -->
      <label v-if="!waiting && status !== 'success'" class="google-field">
        <span class="google-field-label">代理（可选）</span>
        <input
          v-model="proxy"
          class="google-input"
          placeholder="留空自动读取系统代理（如 http://127.0.0.1:7897）"
          spellcheck="false"
          :disabled="busy || waiting"
        />
      </label>

      <!-- 等待授权 / 失败诊断步骤条（失败时不直接跳回空白页） -->
      <div v-if="showSteps" class="google-steps">
        <span
          v-for="step in loginSteps"
          :key="step.key"
          class="google-step"
          :class="{
            'google-step-done': step.done,
            'google-step-active': step.active,
            'google-step-failed': step.failed
          }"
        >
          {{ step.failed ? "✕" : step.done ? "✓" : step.active ? "●" : "○" }}
          {{ step.label }}
        </span>
      </div>

      <!-- 等待授权输入区 -->
      <template v-if="waiting">
        <div v-if="loginState.authUrl" class="google-auth-box">
          <div class="google-field">
            <span class="google-field-label">授权链接</span>
            <div class="google-auth-link">
              <input
                class="google-input"
                :value="loginState.authUrl"
                readonly
                aria-label="Google 授权链接"
              />
              <button class="google-button" type="button" @click="copyLink">
                复制
              </button>
              <button
                class="google-button"
                type="button"
                @click="reopenBrowser"
              >
                打开
              </button>
            </div>
          </div>

          <label v-if="showManualSubmit" class="google-field">
            <span class="google-field-label">授权结果</span>
            <input
              v-model="manualInput"
              class="google-input"
              placeholder="粘贴授权码或回调地址"
              spellcheck="false"
              :disabled="busy"
              @keyup.enter="submitAuthorization"
            />
          </label>
        </div>
      </template>

      <!-- 成功状态 -->
      <div
        v-if="status === 'success'"
        class="google-success-panel"
        role="status"
      >
        <div class="google-success-title">✓ 登录成功</div>
        <div
          v-if="loginState.email || account?.google?.email"
          class="google-success-email"
        >
          {{ loginState.email || account?.google?.email }}
        </div>
        <div v-if="!loginState.quotaRefreshed" class="google-success-warn">
          额度暂未获取，可稍后手动刷新
        </div>
      </div>

      <!-- 错误 / 状态提示 -->
      <div
        v-if="message && status !== 'success'"
        class="google-status"
        :class="{ 'google-error': failed }"
        role="status"
      >
        <div>{{ message }}</div>
        <div v-if="failed && errorDetail" class="google-error-detail">
          {{ errorDetail }}
        </div>
        <div
          v-if="failed && codeSubmitted"
          class="google-error-hint"
        >
          本次授权码已随失败会话失效，请重新发起授权获取新链接。
        </div>
      </div>
      <p
        v-if="account?.google?.message && status !== 'success' && !message"
        class="google-status google-error"
      >
        {{ account.google.message }}
      </p>

      <!-- 底部操作 -->
      <div class="google-actions">
        <button
          v-if="status === 'success'"
          class="google-button google-primary"
          type="button"
          @click="finishSuccess"
        >
          完成
        </button>
        <template v-else-if="waiting">
          <button
            class="google-button"
            type="button"
            :disabled="busy"
            @click="cancel"
          >
            取消
          </button>
          <button
            v-if="showManualSubmit"
            class="google-button google-primary"
            type="button"
            :disabled="busy || !manualInput.trim()"
            @click="submitAuthorization"
          >
            完成授权
          </button>
        </template>
        <button
          v-else
          class="google-button google-primary"
          type="button"
          :disabled="
            busy ||
            installing ||
            (cliInfo &&
              (!cliInfo.installed || !cliInfo.capabilities?.unifiedLogin))
          "
          @click="login"
        >
          <AiIcon class="google-button-icon" name="google" alt="" />
          {{
            status === "failed" || status === "expired"
              ? "重新发起授权"
              : account?.id
                ? "重新授权"
                : "使用 Google 登录"
          }}
        </button>
      </div>
    </section>
  </BaseModal>
</template>

<script setup>
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue"
import BaseModal from "@/components/BaseModal.vue"
import AiIcon from "@/components/AiIcon.vue"
import { systemApi } from "@/api/modules/system"
import { useAntigravityLogin } from "../composables/useAntigravityLogin"
import { useAntigravityCliInstall } from "../composables/useAntigravityCliInstall"
import { createMessage } from "@/utils/message"

const props = defineProps({
  provider: { type: Object, default: null },
  serviceMode: { type: Boolean, default: true },
  recoveryNotice: { type: String, default: "" }
})
const emit = defineEmits(["close", "created"])

const agyLogin = useAntigravityLogin()
const cliInstaller = useAntigravityCliInstall({
  onInstalled: async () => {
    await agyLogin.detectCli()
  }
})
const installState = cliInstaller.installState
const installing = cliInstaller.installing
const startInstall = cliInstaller.startInstall
const cancelInstall = cliInstaller.cancelInstall
const account = ref(props.provider)
const proxy = ref(props.provider?.proxy || props.provider?.google?.proxy || "")
const emittedSuccess = ref(false)

const cliInfo = computed(() => agyLogin.cliInfo.value)
const cliLoading = computed(() => agyLogin.cliLoading.value)
const loginState = computed(() => agyLogin.loginState.value)
const status = computed(() => agyLogin.status.value)
const waiting = computed(() => agyLogin.waiting.value)
const showSteps = computed(() => agyLogin.showSteps.value)
const errorDetail = computed(() => agyLogin.errorDetail.value)
const codeSubmitted = computed(() => agyLogin.codeSubmitted.value)
const failedStep = computed(() => agyLogin.failedStep.value)
const showManualSubmit = computed(() => agyLogin.showManualSubmit.value)
const manualInput = agyLogin.manualInput
const busy = computed(() => agyLogin.busy.value)
const message = computed(() => agyLogin.message.value)
const failed = computed(() => agyLogin.failed.value)

const modalTitle = computed(() =>
  account.value?.id ? "重新授权 Google 账号" : "添加 Google 账号"
)

const planLabel = computed(
  () =>
    ({
      "g1-pro-tier": "Pro",
      "g1-ultra-tier": "Ultra",
      "free-tier": "免费版",
      FREE: "免费版"
    })[account.value?.google?.plan] || account.value?.google?.plan
)

const cliPillClass = computed(() => ({
  "google-cli-ready": cliInfo.value?.status === "ready",
  "google-cli-warn":
    cliInfo.value?.installed && cliInfo.value?.status !== "ready",
  "google-cli-missing": cliInfo.value && !cliInfo.value.installed
}))

const cliStatusText = computed(() => {
  if (cliLoading.value) return "CLI 检测中"
  if (!cliInfo.value) return "CLI 未检测"
  if (!cliInfo.value.installed) return "CLI 未安装"
  const ver = cliInfo.value.version ? ` v${cliInfo.value.version}` : ""
  if (cliInfo.value.status === "ready") return `CLI 就绪${ver}`
  if (cliInfo.value.status === "partial") return `CLI 部分可用${ver}`
  return `CLI 不兼容${ver}`
})

const loginSteps = computed(() => {
  const order = [
    "preparing",
    "starting_cli",
    "waiting_authorization",
    "verifying",
    "saving"
  ]
  const isTerminalFail = status.value === "failed" || status.value === "expired"
  const activeKey = isTerminalFail ? failedStep.value || "verifying" : status.value
  const currentIdx = Math.max(0, order.indexOf(activeKey))
  return [
    {
      key: "cli",
      label: "检测 CLI",
      done: currentIdx > 0,
      active: !isTerminalFail && currentIdx === 0,
      failed: isTerminalFail && currentIdx === 0
    },
    {
      key: "url",
      label: "生成链接",
      done: currentIdx > 1,
      active: !isTerminalFail && currentIdx === 1,
      failed: isTerminalFail && currentIdx === 1
    },
    {
      key: "auth",
      label: "浏览器授权",
      done: currentIdx > 2,
      active: !isTerminalFail && currentIdx === 2,
      failed: isTerminalFail && currentIdx === 2
    },
    {
      key: "verify",
      label: "验证身份",
      done: currentIdx > 3,
      active: !isTerminalFail && currentIdx === 3,
      failed: isTerminalFail && currentIdx === 3
    },
    {
      key: "save",
      label: "保存账号",
      done: status.value === "success",
      active: !isTerminalFail && currentIdx === 4,
      failed: isTerminalFail && currentIdx === 4
    }
  ]
})

watch(
  () => props.provider,
  (provider) => {
    if (provider) {
      account.value = provider
      if (!proxy.value)
        proxy.value = provider.proxy || provider.google?.proxy || ""
    }
  }
)

function emitCreatedOnce(providerId) {
  if (emittedSuccess.value) return
  emittedSuccess.value = true
  emit("created", providerId)
}

function login() {
  emittedSuccess.value = false
  return agyLogin.start(
    {
      providerId: account.value?.id,
      proxy: proxy.value
    },
    (result) => {
      if (props.recoveryNotice) {
        emitCreatedOnce(result.providerId)
      }
    }
  )
}

function submitAuthorization() {
  return agyLogin.submit()
}

function finishSuccess() {
  emitCreatedOnce(loginState.value.providerId)
  emit("close")
}

function cancel() {
  return agyLogin.cancel()
}

async function copyLink() {
  try {
    await navigator.clipboard.writeText(loginState.value.authUrl)
    createMessage.success("授权链接已复制。")
  } catch (error) {
    createMessage.error(error.message || String(error))
  }
}

function reopenBrowser() {
  if (!loginState.value.authUrl) return
  systemApi.openExternal({ url: loginState.value.authUrl }).catch((error) => {
    createMessage.error(error?.message || String(error))
  })
}

async function close() {
  if (busy.value) return
  if (status.value === "success") {
    emitCreatedOnce(loginState.value.providerId)
  } else if (waiting.value && !(await cancel())) {
    return
  }
  emit("close")
}

onMounted(async () => {
  await agyLogin.detectCli()
  await cliInstaller.resumeIfActive()
})

onBeforeUnmount(() => {
  cliInstaller.dispose()
  agyLogin.dispose()
})
</script>

<style scoped lang="less">
.google-account {
  display: flex;
  flex-direction: column;
  min-height: 0;
  overflow-y: auto;
  overscroll-behavior: contain;
  gap: 16px;
  color: var(--color-text);

  .google-notice {
    margin: 0;
    padding: 9px 12px;
    border-radius: 8px;
    font-size: var(--font-size-sm);
    color: #8a5612;
    background: rgba(234, 153, 53, 0.1);
  }

  .google-top-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 12px 14px;
    border: 1px solid var(--color-line);
    border-radius: 10px;
    background: var(--color-panel);
  }

  .google-brand {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
  }

  .google-icon {
    width: 22px;
    height: 22px;
    flex: none;
  }

  .google-brand-text {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }

  .google-brand-title {
    font-weight: 600;
    font-size: 14px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .google-plan {
    flex: none;
    padding: 2px 7px;
    border-radius: 999px;
    font-size: var(--font-size-xs);
    background: rgba(52, 168, 83, 0.1);
    color: #258343;
  }

  .google-cli-pill {
    flex: none;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 4px 10px;
    border-radius: 999px;
    font-size: var(--font-size-xs);
    color: var(--color-text-muted);
    background: var(--color-panel-soft);

    .google-cli-dot {
      width: 7px;
      height: 7px;
      border-radius: 999px;
      background: currentColor;
    }

    &.google-cli-ready {
      color: #258343;
      background: rgba(52, 168, 83, 0.1);
    }

    &.google-cli-warn {
      color: #b76e1f;
      background: rgba(234, 153, 53, 0.12);
    }

    &.google-cli-missing {
      color: #c5553d;
      background: rgba(234, 67, 53, 0.08);
    }
  }

  .google-pill-action {
    margin-left: 2px;
    padding: 0;
    border: 0;
    background: transparent;
    color: #3977d9;
    font-size: var(--font-size-xs);
    cursor: pointer;

    &:disabled {
      opacity: 0.5;
      cursor: default;
    }
  }

  .google-field {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .google-field-label {
    font-size: var(--font-size-xs);
    color: var(--color-text-muted);
  }

  .google-input {
    min-width: 0;
    height: 36px;
    padding: 0 12px;
    border: 1px solid var(--color-line);
    border-radius: 8px;
    color: inherit;
    background: var(--color-panel);
    font-size: var(--font-size-sm);
    outline: none;

    &:focus {
      border-color: var(--color-line-strong);
    }
  }

  .google-steps {
    display: flex;
    flex-wrap: wrap;
    gap: 8px 14px;
    font-size: var(--font-size-xs);
    color: var(--color-text-muted);

    .google-step-done {
      color: #258343;
    }

    .google-step-active {
      color: var(--color-text);
      font-weight: 500;
    }

    .google-step-failed {
      color: #c5553d;
      font-weight: 500;
    }
  }

  .google-auth-box {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .google-auth-link {
    display: flex;
    gap: 8px;

    .google-input {
      flex: 1;
    }
  }

  .google-success-panel {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    padding: 18px;
    border: 1px solid rgba(52, 168, 83, 0.25);
    border-radius: 10px;
    background: rgba(52, 168, 83, 0.06);

    .google-success-title {
      font-size: 15px;
      font-weight: 600;
      color: #258343;
    }

    .google-success-email {
      font-size: var(--font-size-sm);
      color: var(--color-text-muted);
    }

    .google-success-warn {
      font-size: var(--font-size-xs);
      color: #b76e1f;
    }
  }

  .google-cli-install {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 9px 12px;
    border-radius: 8px;
    background: rgba(234, 67, 53, 0.07);
    color: #c5553d;
    font-size: var(--font-size-sm);

    .google-cli-install-row {
      display: flex;
      align-items: center;
      justify-content: space-between;
      gap: 10px;
    }

    .google-cli-install-text {
      min-width: 0;
      overflow-wrap: anywhere;
    }

    .google-inline-install-btn {
      flex: none;
      height: 26px;
      padding: 0 10px;
      border: 1px solid rgba(37, 99, 235, 0.28);
      border-radius: 6px;
      background: #eff6ff;
      color: #2563eb;
      font-size: var(--font-size-xs);
      font-weight: 500;
      cursor: pointer;

      &:hover:not(:disabled) {
        background: #dbeafe;
      }

      &:disabled {
        opacity: 0.5;
        cursor: default;
      }
    }

    .google-progress-track {
      height: 4px;
      border-radius: 999px;
      background: rgba(37, 99, 235, 0.14);
      overflow: hidden;
    }

    .google-progress-fill {
      display: block;
      height: 100%;
      border-radius: 999px;
      background: #2563eb;
      transition: width 0.2s ease;
    }
  }

  .google-status {
    margin: 0;
    padding: 8px 12px;
    border-radius: 8px;
    font-size: var(--font-size-sm);
    background: rgba(66, 133, 244, 0.07);
    line-height: 1.5;
    overflow-wrap: anywhere;

    &.google-error {
      color: #c5553d;
      background: rgba(234, 67, 53, 0.07);
    }

    .google-error-detail {
      margin-top: 6px;
      padding: 6px 8px;
      border-radius: 6px;
      background: rgba(255, 255, 255, 0.65);
      color: #8f3a29;
      font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
      font-size: var(--font-size-xs);
      line-height: 1.45;
      overflow-wrap: anywhere;
    }

    .google-error-hint {
      margin-top: 6px;
      color: #8a5612;
      font-size: var(--font-size-xs);
    }
  }

  .google-actions {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 10px;
  }

  .google-button {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    height: 36px;
    padding: 0 16px;
    border: 1px solid var(--color-line);
    border-radius: 8px;
    color: inherit;
    background: var(--color-panel);
    font-size: var(--font-size-sm);
    cursor: pointer;

    &:disabled {
      opacity: 0.5;
      cursor: default;
    }

    &.google-primary {
      background: rgba(66, 133, 244, 0.1);
      color: #3977d9;
      border-color: rgba(66, 133, 244, 0.28);
      font-weight: 500;
    }

    .google-button-icon {
      width: 16px;
      height: 16px;
    }
  }
}
</style>
