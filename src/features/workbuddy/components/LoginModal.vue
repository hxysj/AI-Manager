<template>
  <BaseModal
    v-if="visible"
    :title="modalTitle"
    width="480px"
    @close="$emit('close')"
  >
    <section class="wb-login">
      <!-- 顶部品牌与版本切换 -->
      <div class="wb-login__top">
        <div class="wb-brand">
          <span class="wb-brand__avatar">
            <AiIcon
              name="codebuddy.svg"
              class="wb-brand__icon"
              alt="WorkBuddy"
            />
          </span>
          <div class="wb-brand__text">
            <strong>{{ domainTitle }}</strong>
            <span>{{ domainHost }}</span>
          </div>
        </div>

        <div
          v-if="!targetAccountId"
          class="wb-domain-seg"
          role="tablist"
          aria-label="选择版本"
        >
          <button
            class="wb-domain-seg__btn"
            :class="{ 'is-active': selectedDomain === 'workbuddy' }"
            type="button"
            role="tab"
            :aria-selected="selectedDomain === 'workbuddy'"
            :disabled="isLocked"
            @click="selectedDomain = 'workbuddy'"
          >
            国内版
          </button>
          <button
            class="wb-domain-seg__btn"
            :class="{ 'is-active': selectedDomain === 'workbuddy_ai' }"
            type="button"
            role="tab"
            :aria-selected="selectedDomain === 'workbuddy_ai'"
            :disabled="isLocked"
            @click="selectedDomain = 'workbuddy_ai'"
          >
            国际版
          </button>
        </div>
      </div>

      <!-- 登录方式切换 -->
      <nav v-if="!targetAccountId" class="wb-mode-tabs" aria-label="添加方式">
        <button
          class="wb-mode-tab"
          :class="{ 'is-active': mode === 'oauth' }"
          type="button"
          :disabled="isLocked"
          @click="mode = 'oauth'"
        >
          <Globe2 :size="14" />
          <span>浏览器 OAuth</span>
        </button>
        <button
          class="wb-mode-tab"
          :class="{ 'is-active': mode === 'local' }"
          type="button"
          :disabled="isLocked"
          @click="mode = 'local'"
        >
          <FolderDown :size="14" />
          <span>本机导入</span>
        </button>
        <button
          class="wb-mode-tab"
          :class="{ 'is-active': mode === 'token' }"
          type="button"
          :disabled="isLocked"
          @click="mode = 'token'"
        >
          <KeyRound :size="14" />
          <span>手动 Token</span>
        </button>
      </nav>

      <!-- 内容区 -->
      <div v-if="mode === 'oauth'" class="wb-pane">
        <p class="wb-intro">
          {{
            targetAccountId
              ? "请使用与目标账号相同 UID / 企业 ID 的账号完成浏览器重新授权。"
              : "点击发起授权后会在浏览器打开官方登录页，完成后自动拉取账号资料与初始额度。"
          }}
        </p>

        <div
          v-if="oauthSession"
          class="wb-status-card"
          :class="`is-${oauthSession.status}`"
        >
          <div class="wb-status-card__head">
            <span class="wb-dot"></span>
            <strong>{{ oauthSession.message }}</strong>
          </div>

          <div v-if="oauthSession.authUrl" class="wb-field">
            <span class="wb-field__label">授权链接</span>
            <div class="wb-link-row">
              <input
                class="wb-input"
                :value="oauthSession.authUrl"
                readonly
                type="text"
              />
              <button
                class="wb-icon-btn"
                type="button"
                title="复制链接"
                aria-label="复制链接"
                @click="copyAuthUrl"
              >
                <Copy :size="15" />
              </button>
            </div>
          </div>
          <p v-if="oauthSession.status === 'pending'" class="wb-hint">
            等待回调中（10 分钟内有效），授权完成后将自动保存并关闭窗口。
          </p>
        </div>
      </div>

      <div v-else-if="mode === 'local'" class="wb-pane">
        <p class="wb-intro">
          自动读取本机 <code>{{ authFileName }}</code> 登录态，支持
          uid+token、普通 token 与 JWT。
          <template v-if="effectiveDomain === 'workbuddy_ai'">
            会自动忽略已迁移或已登出的旧共享文件。
          </template>
        </p>
        <label class="wb-field">
          <span class="wb-field__label">登录态文件路径（可选）</span>
          <input
            v-model="localPath"
            class="wb-input"
            type="text"
            placeholder="留空自动探测本机路径"
            spellcheck="false"
            :disabled="importing"
          />
        </label>
      </div>

      <div v-else class="wb-pane">
        <p class="wb-intro">
          粘贴已有登录凭据，系统会自动拉取账号身份与额度信息并加密存储。
        </p>
        <label class="wb-field">
          <span class="wb-field__label">Access Token / uid+token / JWT</span>
          <textarea
            v-model="manualToken"
            class="wb-textarea"
            rows="3"
            placeholder="粘贴 accessToken、uid+token 或 JWT Token"
            spellcheck="false"
            :disabled="importing"
          ></textarea>
        </label>
        <label class="wb-field">
          <span class="wb-field__label"
            >Refresh Token（可选，用于自动续期）</span
          >
          <input
            v-model="manualRefreshToken"
            class="wb-input"
            type="text"
            placeholder="如暂无可留空"
            spellcheck="false"
            :disabled="importing"
          />
        </label>
      </div>

      <!-- 底部操作栏 -->
      <footer class="wb-footer">
        <button class="wb-btn" type="button" @click="$emit('close')">
          <span>取消</span>
        </button>

        <template v-if="mode === 'oauth'">
          <button
            v-if="oauthSession?.status === 'pending'"
            class="wb-btn wb-btn--danger"
            type="button"
            @click="cancelOAuth"
          >
            <span>取消授权</span>
          </button>
          <button
            class="wb-btn wb-btn--primary"
            type="button"
            :disabled="starting || oauthSession?.status === 'pending'"
            @click="startOAuth"
          >
            <ExternalLink :size="14" />
            <span>{{
              starting
                ? "正在启动…"
                : oauthSession?.status === "pending"
                  ? "等待浏览器授权…"
                  : "发起浏览器授权"
            }}</span>
          </button>
        </template>

        <button
          v-else-if="mode === 'local'"
          class="wb-btn wb-btn--primary"
          type="button"
          :disabled="importing"
          @click="importLocal"
        >
          <FolderDown :size="14" />
          <span>{{ importing ? "导入中…" : "导入本机账号" }}</span>
        </button>

        <button
          v-else
          class="wb-btn wb-btn--primary"
          type="button"
          :disabled="importing || !manualToken.trim()"
          @click="importToken"
        >
          <Check :size="14" />
          <span>{{ importing ? "验证中…" : "导入并验证" }}</span>
        </button>
      </footer>
    </section>
  </BaseModal>
</template>

<script setup>
import { computed, onBeforeUnmount, ref, watch } from "vue"
import {
  Check,
  Copy,
  ExternalLink,
  FolderDown,
  Globe2,
  KeyRound
} from "lucide-vue-next"
import AiIcon from "@/components/AiIcon.vue"
import BaseModal from "@/components/BaseModal.vue"
import { workbuddyApi } from "@/api"
import { createMessage } from "@/utils/message"

const props = defineProps({
  visible: { type: Boolean, default: false },
  domain: { type: String, default: "workbuddy" },
  targetAccountId: { type: String, default: "" },
  defaultMode: { type: String, default: "oauth" }
})

const emit = defineEmits(["close", "success"])
const message = createMessage

const selectedDomain = ref(props.domain || "workbuddy")
const mode = ref(props.defaultMode || "oauth")
const starting = ref(false)
const importing = ref(false)
const oauthSession = ref(null)
const localPath = ref("")
const manualToken = ref("")
const manualRefreshToken = ref("")

let unlistenOAuth = null

const isLocked = computed(
  () =>
    starting.value ||
    importing.value ||
    oauthSession.value?.status === "pending"
)

const effectiveDomain = computed(() =>
  props.targetAccountId ? props.domain : selectedDomain.value
)

const domainTitle = computed(() =>
  effectiveDomain.value === "workbuddy_ai"
    ? "WorkBuddy AI 国际版"
    : "WorkBuddy 国内版"
)

const domainHost = computed(() =>
  effectiveDomain.value === "workbuddy_ai"
    ? "www.workbuddy.ai"
    : "www.workbuddy.cn"
)

const authFileName = computed(() =>
  effectiveDomain.value === "workbuddy_ai"
    ? "workbuddy-desktop-ai.info"
    : "workbuddy-desktop.info"
)

const modalTitle = computed(() =>
  props.targetAccountId ? "重新授权 WorkBuddy 账号" : "添加 WorkBuddy 官方账号"
)

watch(
  () => props.visible,
  (open) => {
    if (open) {
      selectedDomain.value = props.domain || "workbuddy"
      mode.value = props.targetAccountId
        ? "oauth"
        : props.defaultMode || "oauth"
      oauthSession.value = null
      if (!unlistenOAuth) {
        unlistenOAuth = workbuddyApi.onOAuthUpdate((payload) => {
          if (
            !oauthSession.value ||
            payload?.loginId !== oauthSession.value.loginId
          ) {
            return
          }
          oauthSession.value = payload
          if (payload.status === "success") {
            message.success("WorkBuddy 账号授权成功")
            emit("success", payload.accountId)
            emit("close")
          } else if (["failed", "timeout"].includes(payload.status)) {
            message.error(payload.message || "授权失败")
          }
        })
      }
    }
  },
  { immediate: true }
)

onBeforeUnmount(() => {
  if (unlistenOAuth) {
    unlistenOAuth()
    unlistenOAuth = null
  }
})

async function startOAuth() {
  starting.value = true
  try {
    const res = await workbuddyApi.startOAuth(
      effectiveDomain.value,
      props.targetAccountId
    )
    oauthSession.value = res
  } catch (err) {
    message.error(err?.message || String(err))
  } finally {
    starting.value = false
  }
}

async function cancelOAuth() {
  if (!oauthSession.value?.loginId) return
  try {
    await workbuddyApi.cancelOAuth(oauthSession.value.loginId)
    oauthSession.value = null
  } catch (err) {
    message.error(err?.message || String(err))
  }
}

async function copyAuthUrl() {
  if (!oauthSession.value?.authUrl) return
  try {
    await navigator.clipboard.writeText(oauthSession.value.authUrl)
    message.success("已复制授权链接")
  } catch {
    message.warning("复制失败，请手动复制")
  }
}

async function importLocal() {
  importing.value = true
  try {
    const acc = await workbuddyApi.importLocal(
      effectiveDomain.value,
      localPath.value.trim()
    )
    message.success(`已导入账号：${acc.email || acc.uid || acc.id}`)
    emit("success", acc.id)
    emit("close")
  } catch (err) {
    message.error(err?.message || String(err))
  } finally {
    importing.value = false
  }
}

async function importToken() {
  importing.value = true
  try {
    const acc = await workbuddyApi.importToken(
      effectiveDomain.value,
      manualToken.value.trim(),
      manualRefreshToken.value.trim()
    )
    message.success(`已导入账号：${acc.email || acc.uid || acc.id}`)
    manualToken.value = ""
    manualRefreshToken.value = ""
    emit("success", acc.id)
    emit("close")
  } catch (err) {
    message.error(err?.message || String(err))
  } finally {
    importing.value = false
  }
}
</script>

<style scoped lang="less">
.wb-login {
  display: flex;
  flex-direction: column;
  gap: 16px;
}

.wb-login__top {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  padding: 12px 14px;
  border: 1px solid var(--color-line);
  border-radius: 10px;
  background: var(--color-panel-soft);
}

.wb-brand {
  display: flex;
  align-items: center;
  gap: 10px;
  min-width: 0;

  &__avatar {
    display: grid;
    place-items: center;
    width: 36px;
    height: 36px;
    border-radius: 9px;
    border: 1px solid var(--color-line);
    background: var(--color-panel);
    flex-shrink: 0;
  }

  &__icon {
    width: 20px;
    height: 20px;
  }

  &__text {
    display: flex;
    flex-direction: column;
    min-width: 0;

    strong {
      font-size: var(--font-size-base);
      color: var(--color-text);
      line-height: 1.3;
    }

    span {
      font-size: 12px;
      color: var(--color-text-muted);
    }
  }
}

.wb-domain-seg {
  display: inline-flex;
  padding: 3px;
  border-radius: 8px;
  border: 1px solid var(--color-line);
  background: var(--color-panel);
  gap: 2px;
  flex-shrink: 0;

  &__btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    height: 26px;
    padding: 0 11px;
    border: 0;
    border-radius: 6px;
    background: transparent;
    color: var(--color-text-muted);
    font-family:
      "Microsoft YaHei UI", "Microsoft YaHei", "PingFang SC", "Noto Sans SC",
      sans-serif;
    font-size: 12px;
    line-height: 1;
    cursor: pointer;
    transition: all 0.15s ease;

    &.is-active {
      background: var(--color-primary-soft);
      color: var(--color-primary);
      font-weight: 600;
    }

    &:disabled {
      opacity: 0.55;
      cursor: not-allowed;
    }
  }
}

.wb-mode-tabs {
  display: grid;
  grid-template-columns: repeat(3, 1fr);
  gap: 4px;
  padding: 4px;
  border-radius: 9px;
  border: 1px solid var(--color-line);
  background: var(--color-panel-soft);
}

.wb-mode-tab {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 6px;
  height: 32px;
  padding: 0 8px;
  border: 0;
  border-radius: 6px;
  background: transparent;
  color: var(--color-text-muted);
  font-family:
    "Microsoft YaHei UI", "Microsoft YaHei", "PingFang SC", "Noto Sans SC",
    sans-serif;
  font-size: 12.5px;
  line-height: 1;
  cursor: pointer;
  transition: all 0.15s ease;

  :deep(svg) {
    display: block;
    flex-shrink: 0;
  }

  span {
    display: inline-flex;
    align-items: center;
    line-height: 1;
  }

  &:hover:not(:disabled):not(.is-active) {
    color: var(--color-text);
  }

  &.is-active {
    background: var(--color-panel);
    color: var(--color-text);
    font-weight: 600;
    box-shadow: 0 1px 3px rgba(15, 23, 42, 0.08);
  }

  &:disabled {
    opacity: 0.55;
    cursor: not-allowed;
  }
}

.wb-pane {
  display: flex;
  flex-direction: column;
  gap: 12px;
  min-height: 86px;
}

.wb-intro {
  margin: 0;
  font-size: 13px;
  line-height: 1.55;
  color: var(--color-text-muted);

  code {
    padding: 1px 5px;
    border-radius: 4px;
    background: var(--color-panel-soft);
    border: 1px solid var(--color-line);
    color: var(--color-text);
    font-size: 12px;
  }
}

.wb-field {
  display: flex;
  flex-direction: column;
  gap: 6px;

  &__label {
    font-size: 12px;
    font-weight: 500;
    color: var(--color-text-muted);
  }
}

.wb-input,
.wb-textarea {
  width: 100%;
  border: 1px solid var(--color-line);
  border-radius: 8px;
  background: var(--color-panel);
  color: var(--color-text);
  font-size: 13px;
  outline: none;
  transition:
    border-color 0.15s ease,
    box-shadow 0.15s ease;

  &:focus {
    border-color: var(--color-primary);
    box-shadow: 0 0 0 3px var(--color-primary-soft);
  }

  &:disabled {
    opacity: 0.6;
  }
}

.wb-input {
  height: 36px;
  padding: 0 11px;
}

.wb-textarea {
  padding: 9px 11px;
  resize: vertical;
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  font-size: 12px;
}

.wb-link-row {
  display: flex;
  gap: 6px;
}

.wb-icon-btn {
  display: grid;
  place-items: center;
  width: 36px;
  height: 36px;
  flex-shrink: 0;
  border: 1px solid var(--color-line);
  border-radius: 8px;
  background: var(--color-panel);
  color: var(--color-text-muted);
  cursor: pointer;

  &:hover {
    color: var(--color-text);
    border-color: var(--color-line-strong);
  }
}

.wb-status-card {
  display: flex;
  flex-direction: column;
  gap: 10px;
  padding: 12px 14px;
  border-radius: 10px;
  border: 1px solid var(--color-info-line);
  background: var(--color-primary-soft);

  &__head {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 13px;
    color: var(--color-text);
  }

  &.is-success {
    border-color: var(--color-success-line);
    background: var(--color-success-soft);
    .wb-dot {
      background: var(--color-success);
    }
  }

  &.is-failed,
  &.is-timeout {
    border-color: var(--color-danger-line);
    background: var(--color-danger-soft);
    .wb-dot {
      background: var(--color-danger);
    }
  }
}

.wb-dot {
  width: 8px;
  height: 8px;
  border-radius: 999px;
  background: var(--color-primary);
  flex-shrink: 0;
}

.wb-hint {
  margin: 0;
  font-size: 12px;
  color: var(--color-text-muted);
}

.wb-footer {
  display: flex;
  align-items: center;
  justify-content: flex-end;
  gap: 8px;
  padding-top: 12px;
  border-top: 1px solid var(--color-line);
}

.wb-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 6px;
  height: 34px;
  padding: 0 14px;
  border: 1px solid var(--color-line);
  border-radius: 8px;
  background: var(--color-panel);
  color: var(--color-text);
  font-family:
    "Microsoft YaHei UI", "Microsoft YaHei", "PingFang SC", "Noto Sans SC",
    sans-serif;
  font-size: 13px;
  font-weight: 500;
  line-height: 1;
  cursor: pointer;
  transition: all 0.15s ease;

  :deep(svg) {
    display: block;
    flex-shrink: 0;
  }

  span {
    display: inline-flex;
    align-items: center;
    line-height: 1;
  }

  &:hover:not(:disabled) {
    border-color: var(--color-line-strong);
    background: var(--color-panel-soft);
  }

  &:disabled {
    opacity: 0.5;
    cursor: not-allowed;
  }

  &--primary {
    border-color: var(--color-primary-solid);
    background: var(--color-primary-solid);
    color: #fff;

    &:hover:not(:disabled) {
      border-color: var(--color-primary-solid);
      background: var(--color-primary-solid);
      filter: brightness(0.95);
    }
  }

  &--danger {
    border-color: var(--color-danger-line);
    background: var(--color-danger-soft);
    color: var(--color-danger);

    &:hover:not(:disabled) {
      background: var(--color-danger-soft);
      border-color: var(--color-danger);
    }
  }
}
</style>
