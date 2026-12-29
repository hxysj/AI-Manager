<template>
  <article class="wb-settings-card">
    <div class="wb-settings-head">
      <div class="wb-settings-main">
        <div class="wb-settings-icon" aria-hidden="true">
          <AiIcon
            name="codebuddy.svg"
            class="wb-settings-logo"
            alt="WorkBuddy"
          />
        </div>
        <div class="wb-settings-copy">
          <h3 class="wb-settings-title">WorkBuddy 客户端与 CLI</h3>
          <p class="wb-settings-desc">
            用于国内版 / 国际版客户端安装检测、本机登录态导入及自定义路径配置
          </p>
        </div>
      </div>

      <button
        class="wb-settings-btn"
        type="button"
        :disabled="detecting"
        @click="detect"
      >
        <RefreshCw :size="14" :class="{ 'wb-spin': detecting }" />
        <span>{{ detecting ? "检测中" : "重新检测" }}</span>
      </button>
    </div>

    <div v-if="detection" class="wb-env-grid">
      <div
        v-for="item in [detection.domestic, detection.international]"
        :key="item.domain"
        class="wb-env-box"
      >
        <div class="wb-env-box__head">
          <strong>{{ item.label }}</strong>
          <span class="wb-status-pill" :class="{ 'is-ready': item.installed }">
            {{
              item.installed ? (item.running ? "运行中" : "已安装") : "未检测到"
            }}
          </span>
        </div>
        <div class="wb-env-box__rows">
          <div>
            <span>客户端：</span>
            <code v-if="item.clientFound" :title="item.clientPath">{{
              item.clientPath
            }}</code>
            <span v-else class="wb-muted">未找到</span>
          </div>
          <div>
            <span>CLI：</span>
            <code v-if="item.cliFound" :title="item.cliPath">
              {{ item.cliPath
              }}{{ item.cliVersion ? ` (${item.cliVersion})` : "" }}
            </code>
            <span v-else class="wb-muted">未找到</span>
          </div>
          <div>
            <span>ACP 网关组件：</span>
            <code v-if="item.acpCliFound" :title="item.acpCliPath">
              已就绪（{{
                item.acpRuntimeKind === "electron"
                  ? "内置 Electron"
                  : item.acpRuntimeKind === "node"
                    ? "系统 Node"
                    : "缺少运行时"
              }}）
            </code>
            <span v-else class="wb-muted">未检测到 codebuddy-lite-wb.mjs</span>
          </div>
          <div>
            <span>本机登录态：</span>
            <span v-if="item.canImportLocal" class="wb-ready-text">
              可用（{{ item.activeAuthFormat || "已检测" }}）
            </span>
            <span
              v-else-if="item.activeAuthFormat === 'encrypted-json'"
              class="wb-warn-text"
            >
              已检测到加密登录态（暂不支持直接导入，请用 OAuth 登录）
            </span>
            <span v-else class="wb-muted">未检测到或已登出</span>
          </div>
        </div>
      </div>
    </div>

    <div class="wb-fields">
      <label class="wb-field">
        <span>国内版客户端路径</span>
        <input
          v-model="form.domesticClientPath"
          class="wb-input"
          type="text"
          spellcheck="false"
          placeholder="留空自动检测 WorkBuddy.exe"
        />
      </label>
      <label class="wb-field">
        <span>国内版 CLI 路径</span>
        <input
          v-model="form.domesticCliPath"
          class="wb-input"
          type="text"
          spellcheck="false"
          placeholder="留空自动检测 workbuddy / codebuddy"
        />
      </label>
      <label class="wb-field">
        <span>国际版客户端路径</span>
        <input
          v-model="form.aiClientPath"
          class="wb-input"
          type="text"
          spellcheck="false"
          placeholder="留空自动检测 WorkBuddyAI.exe"
        />
      </label>
      <label class="wb-field">
        <span>国际版 CLI 路径</span>
        <input
          v-model="form.aiCliPath"
          class="wb-input"
          type="text"
          spellcheck="false"
          placeholder="留空自动检测 workbuddy-ai"
        />
      </label>
      <label class="wb-field wb-field--full">
        <span>Node 路径</span>
        <input
          v-model="form.nodePath"
          class="wb-input"
          type="text"
          spellcheck="false"
          :placeholder="detection?.node?.path || '留空自动检测系统 node'"
        />
      </label>
    </div>

    <div class="wb-settings-foot">
      <button
        class="wb-settings-btn wb-settings-btn--primary"
        type="button"
        :disabled="saving"
        @click="saveConfig"
      >
        {{ saving ? "保存中…" : "保存并重新检测" }}
      </button>
    </div>
  </article>
</template>

<script setup>
import { onMounted, reactive, ref } from "vue"
import { RefreshCw } from "lucide-vue-next"
import AiIcon from "@/components/AiIcon.vue"
import { workbuddyApi } from "@/api"
import { createMessage } from "@/utils/message"

const detection = ref(null)
const detecting = ref(false)
const saving = ref(false)
const form = reactive({
  domesticClientPath: "",
  domesticCliPath: "",
  aiClientPath: "",
  aiCliPath: "",
  nodePath: ""
})

function syncForm(cfg) {
  if (!cfg) return
  form.domesticClientPath = cfg.domesticClientPath || ""
  form.domesticCliPath = cfg.domesticCliPath || ""
  form.aiClientPath = cfg.aiClientPath || ""
  form.aiCliPath = cfg.aiCliPath || ""
  form.nodePath = cfg.nodePath || ""
}

async function detect() {
  detecting.value = true
  try {
    const res = await workbuddyApi.detect()
    detection.value = res
    syncForm(res?.config)
  } catch (err) {
    createMessage.error(err?.message || String(err))
  } finally {
    detecting.value = false
  }
}

async function saveConfig() {
  saving.value = true
  try {
    const res = await workbuddyApi.saveConfig({ ...form })
    detection.value = res.detection
    syncForm(res.config)
    createMessage.success("WorkBuddy 路径配置已保存")
  } catch (err) {
    createMessage.error(err?.message || String(err))
  } finally {
    saving.value = false
  }
}

onMounted(detect)
</script>

<style scoped lang="less">
.wb-settings-card {
  display: flex;
  flex-direction: column;
  gap: 14px;
  padding: 18px 20px;
  border: 1px solid var(--color-line);
  border-radius: 12px;
  background: var(--color-panel);
}

.wb-settings-head {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
}

.wb-settings-main {
  display: flex;
  align-items: center;
  gap: 14px;
  min-width: 0;
}

.wb-settings-icon {
  display: grid;
  place-items: center;
  width: 44px;
  height: 44px;
  border-radius: 10px;
  border: 1px solid var(--color-line);
  background: var(--color-panel-soft);
  flex-shrink: 0;
}

.wb-settings-logo {
  width: 24px;
  height: 24px;
}

.wb-settings-copy {
  min-width: 0;
}

.wb-settings-title {
  margin: 0;
  font-size: 15px;
  color: var(--color-text);
}

.wb-settings-desc {
  margin: 4px 0 0;
  font-size: 12.5px;
  color: var(--color-text-muted);
}

.wb-env-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 10px;

  @media (max-width: 820px) {
    grid-template-columns: 1fr;
  }
}

.wb-env-box {
  padding: 11px 13px;
  border-radius: 9px;
  border: 1px solid var(--color-line);
  background: var(--color-panel-soft);

  &__head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    margin-bottom: 6px;
    font-size: 13px;
  }

  &__rows {
    display: flex;
    flex-direction: column;
    gap: 3px;
    font-size: 12px;
    color: var(--color-text-muted);

    > div {
      overflow: hidden;
      text-overflow: ellipsis;
      white-space: nowrap;
    }

    code {
      color: var(--color-text);
      font-size: 11.5px;
    }
  }
}

.wb-status-pill {
  font-size: 11px;
  padding: 2px 8px;
  border-radius: 999px;
  border: 1px solid var(--color-line);
  background: var(--color-panel);
  color: var(--color-text-muted);

  &.is-ready {
    border-color: var(--color-success-line);
    background: var(--color-success-soft);
    color: var(--color-success);
  }
}

.wb-ready-text {
  color: var(--color-success);
}

.wb-warn-text {
  color: var(--color-warning);
}

.wb-muted {
  color: var(--color-text-soft);
}

.wb-fields {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 10px;

  @media (max-width: 820px) {
    grid-template-columns: 1fr;
  }
}

.wb-field {
  display: flex;
  flex-direction: column;
  gap: 5px;

  &--full {
    grid-column: 1 / -1;
  }

  span {
    font-size: 12px;
    color: var(--color-text-muted);
    font-weight: 500;
  }
}

.wb-input {
  height: 34px;
  padding: 0 10px;
  border: 1px solid var(--color-line);
  border-radius: 8px;
  background: var(--color-panel);
  color: var(--color-text);
  font-size: 12.5px;
  outline: none;

  &:focus {
    border-color: var(--color-primary);
    box-shadow: 0 0 0 3px var(--color-primary-soft);
  }
}

.wb-settings-foot {
  display: flex;
  justify-content: flex-end;
}

.wb-settings-btn {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  height: 32px;
  padding: 0 12px;
  border: 1px solid var(--color-line);
  border-radius: 8px;
  background: var(--color-panel);
  color: var(--color-text);
  font-size: 12.5px;
  font-weight: 500;
  cursor: pointer;

  &:hover:not(:disabled) {
    background: var(--color-panel-soft);
    border-color: var(--color-line-strong);
  }

  &--primary {
    border-color: var(--color-primary-solid);
    background: var(--color-primary-solid);
    color: #fff;

    &:hover:not(:disabled) {
      background: var(--color-primary-solid);
      filter: brightness(0.95);
    }
  }

  &:disabled {
    opacity: 0.55;
    cursor: not-allowed;
  }
}

.wb-spin {
  animation: wb-rot 0.9s linear infinite;
}

@keyframes wb-rot {
  from {
    transform: rotate(0deg);
  }
  to {
    transform: rotate(360deg);
  }
}
</style>
