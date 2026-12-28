<template>
  <article class="agy-cli-card">
    <div class="agy-cli-heading">
      <div class="agy-cli-main">
        <div class="agy-cli-icon" aria-hidden="true">
          <Terminal :size="24" />
        </div>
        <div class="agy-cli-copy">
          <h3 class="agy-cli-title">Antigravity CLI</h3>
          <p class="agy-cli-description">
            用于 Google 官方账号统一登录、凭据续期和额度查询
            <template v-if="cliInfo?.version">
              · v{{ cliInfo.version }}</template
            >
            <template v-if="cliInfo?.installed">
              · 统一登录{{
                cliInfo?.capabilities?.unifiedLogin ? "支持" : "不支持"
              }}
            </template>
          </p>
        </div>
      </div>
      <span
        class="agy-cli-status"
        :class="{
          'agy-cli-status-ready': cliInfo?.status === 'ready',
          'agy-cli-status-warn':
            cliInfo?.installed && cliInfo?.status !== 'ready'
        }"
      >
        {{ statusLabel }}
      </span>
    </div>

    <div class="agy-cli-field">
      <label class="agy-cli-label" for="settings-agy-cli-path">CLI 路径</label>
      <div class="agy-cli-path-row">
        <input
          id="settings-agy-cli-path"
          v-model="draftPath"
          class="agy-cli-input"
          type="text"
          spellcheck="false"
          :placeholder="cliInfo?.path || '留空自动检测（PATH 或默认目录）'"
          :disabled="installing"
          @change="savePath(draftPath)"
          @keydown.enter="$event.target.blur()"
        />
        <div class="agy-cli-buttons">
          <button
            class="agy-cli-btn"
            type="button"
            :disabled="loading || installing"
            @click="selectExecutable"
          >
            <FolderOpen :size="15" /><span>选择</span>
          </button>
          <button
            class="agy-cli-btn"
            type="button"
            :disabled="loading || installing || !draftPath"
            title="恢复自动检测"
            @click="savePath('')"
          >
            <RotateCcw :size="15" /><span>自动</span>
          </button>
          <button
            class="agy-cli-btn"
            type="button"
            :disabled="!cliInfo?.path"
            @click="openCliDir"
          >
            <ExternalLink :size="15" /><span>打开</span>
          </button>
        </div>
      </div>
    </div>

    <div
      v-if="installState?.status && installState.status !== 'idle'"
      class="agy-install-progress"
    >
      <div class="agy-install-progress-head">
        <span class="agy-install-message" role="status">
          {{ installState.message }}
        </span>
        <span
          v-if="installing && installState.progress > 0"
          class="agy-install-pct"
        >
          {{ installState.progress }}%
        </span>
      </div>
      <div v-if="installing" class="agy-progress-track">
        <span
          class="agy-progress-fill"
          :style="{ width: `${installState.progress || 8}%` }"
        ></span>
      </div>
    </div>

    <div class="agy-cli-footer">
      <p
        v-if="
          cliInfo?.message &&
          (!installState?.status || installState.status === 'idle')
        "
        class="agy-cli-meta"
        role="status"
      >
        {{ cliInfo.message }}
      </p>
      <div v-else class="agy-cli-meta"></div>
      <div class="agy-cli-buttons">
        <button
          class="agy-cli-btn"
          type="button"
          :disabled="loading || installing"
          @click="checkCli()"
        >
          <RefreshCw :size="15" :class="{ 'agy-spinning': loading }" />
          <span>{{ loading ? "检测中…" : "重新检测" }}</span>
        </button>
        <button
          v-if="installing"
          class="agy-cli-btn"
          type="button"
          @click="cancelInstall"
        >
          <span>取消</span>
        </button>
        <button
          v-else
          class="agy-cli-btn agy-cli-btn-primary"
          type="button"
          :disabled="loading"
          @click="startInstall"
        >
          <Download :size="15" />
          <span>{{ cliInfo?.installed ? "一键升级" : "一键安装" }}</span>
        </button>
        <button class="agy-cli-btn" type="button" @click="openInstallDocs">
          <ExternalLink :size="15" />
          <span>文档</span>
        </button>
      </div>
    </div>
  </article>
</template>

<script setup>
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue"
import {
  Download,
  ExternalLink,
  FolderOpen,
  RefreshCw,
  RotateCcw,
  Terminal
} from "lucide-vue-next"
import { antigravityApi } from "@/api/modules/antigravity"
import { systemApi } from "@/api/modules/system"
import { useAntigravityCliInstall } from "@/features/providers/composables/useAntigravityCliInstall"
import { createMessage } from "@/utils/message"

const INSTALL_DOCS_URL = "https://antigravity.google/docs/cli"

const props = defineProps({
  modelValue: { type: String, default: "" }
})
const emit = defineEmits(["update:modelValue", "save"])

const draftPath = ref(props.modelValue || "")
const cliInfo = ref(null)
const loading = ref(false)
const installer = useAntigravityCliInstall({
  onInstalled: async (result) => {
    if (result.updatedConfiguredPath) {
      draftPath.value = result.updatedConfiguredPath
      emit("update:modelValue", result.updatedConfiguredPath)
      emit("save", result.updatedConfiguredPath)
    }
    await checkCli(result.updatedConfiguredPath || draftPath.value)
  }
})
const installState = installer.installState
const installing = installer.installing
const startInstall = installer.startInstall
const cancelInstall = installer.cancelInstall

watch(
  () => props.modelValue,
  (value) => {
    draftPath.value = value || ""
  }
)

const statusLabel = computed(() => {
  if (installing.value) return "安装中"
  if (loading.value) return "检测中"
  if (!cliInfo.value?.installed) return "未检测"
  return (
    {
      ready: "已就绪",
      partial: "部分可用",
      unsupported: "版本不支持"
    }[cliInfo.value.status] || "已安装"
  )
})

async function checkCli(pathOverride) {
  loading.value = true
  try {
    cliInfo.value = await antigravityApi.cliCheck(
      pathOverride !== undefined ? pathOverride : draftPath.value
    )
  } catch (error) {
    createMessage.error(error?.message || String(error))
  } finally {
    loading.value = false
  }
}

async function savePath(nextPath) {
  const cleaned = String(nextPath || "").trim()
  draftPath.value = cleaned
  emit("update:modelValue", cleaned)
  emit("save", cleaned)
  await checkCli(cleaned)
}

async function selectExecutable() {
  const selected = await systemApi.selectFile({
    title: "选择 Antigravity CLI 可执行文件",
    defaultPath: draftPath.value || cliInfo.value?.path || undefined
  })
  if (!selected) return
  await savePath(selected)
}

function openCliDir() {
  if (!cliInfo.value?.path) return
  const dir = cliInfo.value.path.replace(/[\\/][^\\/]+$/, "")
  systemApi.openPath({ targetPath: dir }).catch((error) => {
    createMessage.error(error?.message || String(error))
  })
}

function openInstallDocs() {
  systemApi.openExternal({ url: INSTALL_DOCS_URL }).catch((error) => {
    createMessage.error(error?.message || String(error))
  })
}

onMounted(async () => {
  await checkCli(draftPath.value)
  await installer.resumeIfActive()
})

onBeforeUnmount(() => {
  installer.dispose()
})
</script>

<style scoped lang="less">
.agy-cli-card {
  display: flex;
  flex-direction: column;
  align-items: stretch;
  gap: 12px;
  padding: 18px 24px;
  border: 1px solid var(--color-line);
  border-radius: 16px;
  background: var(--color-panel);
  box-shadow: 0 1px 3px rgba(0, 0, 0, 0.03);
  transition:
    box-shadow 0.2s ease,
    transform 0.2s ease;

  &:hover {
    box-shadow: 0 6px 20px rgba(0, 0, 0, 0.06);
  }

  .agy-cli-heading {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }

  .agy-cli-main {
    display: flex;
    align-items: center;
    gap: 18px;
    min-width: 0;
    flex: 1;
  }

  .agy-cli-icon {
    display: flex;
    width: 52px;
    height: 52px;
    flex: none;
    align-items: center;
    justify-content: center;
    border-radius: 14px;
    background: #eff6ff;
    color: #2563eb;
  }

  .agy-cli-copy {
    display: flex;
    min-width: 0;
    flex-direction: column;
    gap: 4px;
  }

  .agy-cli-title {
    margin: 0;
    font-size: 18px;
    color: var(--color-text);
    letter-spacing: -0.01em;
  }

  .agy-cli-description {
    margin: 0;
    color: var(--color-text-muted);
    font-size: 13px;
    line-height: 1.5;
  }

  .agy-cli-status {
    flex: none;
    padding: 4px 8px;
    border-radius: 999px;
    background: var(--color-panel-soft);
    color: var(--color-text-muted);
    font-size: var(--font-size-xs);

    &.agy-cli-status-ready {
      background: var(--color-success-soft);
      color: var(--color-success);
    }

    &.agy-cli-status-warn {
      background: var(--color-warning-soft);
      color: var(--color-warning);
    }
  }

  .agy-cli-field {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .agy-cli-label {
    color: var(--color-text-muted);
    font-size: var(--font-size-xs);
  }

  .agy-cli-path-row {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .agy-cli-input {
    min-width: 0;
    flex: 1;
    height: 32px;
    padding: 0 10px;
    border: 1px solid var(--color-line);
    border-radius: 8px;
    background: var(--color-panel);
    color: var(--color-text);
    font-size: var(--font-size-sm);
    outline: none;

    &:focus {
      border-color: var(--color-line-strong);
    }

    &:disabled {
      opacity: 0.6;
    }
  }

  .agy-install-progress {
    display: flex;
    flex-direction: column;
    gap: 6px;

    .agy-install-progress-head {
      display: flex;
      align-items: center;
      justify-content: space-between;
      gap: 12px;
      font-size: var(--font-size-xs);
      color: var(--color-text-muted);
    }

    .agy-install-pct {
      font-variant-numeric: tabular-nums;
      color: var(--color-text);
    }

    .agy-progress-track {
      height: 5px;
      border-radius: 999px;
      background: var(--color-panel-soft);
      overflow: hidden;
    }

    .agy-progress-fill {
      display: block;
      height: 100%;
      border-radius: 999px;
      background: #2563eb;
      transition: width 0.2s ease;
    }
  }

  .agy-cli-footer {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    flex-wrap: wrap;
  }

  .agy-cli-meta {
    margin: 0;
    min-width: 0;
    flex: 1;
    color: var(--color-text-muted);
    font-size: var(--font-size-xs);
    line-height: 1.5;
  }

  .agy-cli-buttons {
    display: flex;
    align-items: center;
    gap: 10px;
    flex: none;
  }

  .agy-cli-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    height: 32px;
    padding: 0 12px;
    border: 1px solid var(--color-line);
    border-radius: 8px;
    background: var(--color-panel);
    color: var(--color-text);
    font-size: 13px;
    white-space: nowrap;
    cursor: pointer;
    transition:
      background 0.15s ease,
      border-color 0.15s ease;

    span {
      line-height: 1;
    }

    &.agy-cli-btn-primary {
      background: #eff6ff;
      color: #2563eb;
      border-color: rgba(37, 99, 235, 0.28);

      &:not(:disabled):hover {
        background: #dbeafe;
        border-color: rgba(37, 99, 235, 0.42);
      }
    }

    &:not(:disabled):hover {
      background: var(--color-panel-soft);
      border-color: var(--color-line-strong);
    }

    &:disabled {
      cursor: not-allowed;
      opacity: 0.5;
    }
  }

  .agy-spinning {
    animation: agy-spin 1s linear infinite;
  }
}

@keyframes agy-spin {
  to {
    transform: rotate(360deg);
  }
}
</style>
