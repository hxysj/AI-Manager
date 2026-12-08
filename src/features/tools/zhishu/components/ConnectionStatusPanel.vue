<template>
  <section class="connection-status" aria-label="网页 AI 连接状态">
    <div class="stats">
      <div class="panel stat">
        <div class="tiny muted">接入网站</div>
        <div class="value">{{ models.length }}</div>
      </div>
      <div class="panel stat">
        <div class="tiny muted">登录可用</div>
        <div class="value state-good">{{ onlineModelCount }}</div>
      </div>
      <div class="panel stat">
        <div class="tiny muted">需要处理</div>
        <div class="value state-warn">
          {{ models.length - onlineModelCount }}
        </div>
      </div>
    </div>
    <div class="panel bridge-strip">
      <div class="row">
        <div class="bridge-symbol" aria-hidden="true">◉</div>
        <span>统一 Chrome 浏览器通道</span>
      </div>
      <div class="row connection-tools">
        <select
          id="zhishu-profile"
          v-model="profile"
          class="profile-select"
          aria-label="Chrome 配置"
          :disabled="linking || opening"
        >
          <option value="" disabled>选择浏览器配置</option>
          <option v-for="item in profiles" :key="item.id" :value="item.id">
            {{ item.name || item.id }}
          </option>
        </select>
        <span v-if="connected" class="pill ok"
          ><i class="dot" />桥接已连接</span
        >
        <button
          v-else
          class="btn small"
          type="button"
          :disabled="!profile || linking"
          @click="$emit('connect')"
        >
          {{
            linking
              ? "正在连接…"
              : activeProfile?.installed
                ? "配对智枢扩展"
                : "安装智枢扩展"
          }}
        </button>
      </div>
    </div>
    <p v-if="notice" class="work-notice" role="status">{{ notice }}</p>
    <div class="site-grid">
      <article v-for="model in models" :key="model.id" class="panel site-card">
        <div class="spread">
          <label class="row connection-choice">
            <img class="model-logo" :src="modelLogos[model.id]" alt="" />
            <span
              >{{ model.name
              }}<small class="site-domain muted">{{ model.site }}</small></span
            >
            <input
              v-model="connectionProviders"
              type="checkbox"
              :value="model.id"
              :disabled="opening"
              :aria-label="`选择 ${model.name}`"
            />
          </label>
          <span
            class="pill connection-state"
            :data-connection-state="modelStatus(model.id)"
            >{{ statusLabel(modelStatus(model.id)) }}</span
          >
        </div>
        <div class="site-state-grid">
          <div class="site-state">
            <span class="state-label">浏览器通道</span>
            <div :class="connected ? 'state-good' : 'state-bad'">
              {{ connected ? "Chrome 已连接" : "扩展未连接" }}
            </div>
          </div>
          <div class="site-state">
            <span class="state-label">网站账号</span>
            <div
              class="connection-state"
              :data-connection-state="modelStatus(model.id)"
            >
              {{ statusLabel(modelStatus(model.id)) }}
            </div>
          </div>
        </div>
        <div class="site-actions">
          <button
            type="button"
            class="btn small"
            :disabled="!connected || opening"
            @click="$emit('open-model', model.id)"
          >
            打开网站
          </button>
          <button
            type="button"
            class="btn small"
            :disabled="!connected || refreshing || opening"
            @click="$emit('check-model', model.id)"
          >
            检测状态
          </button>
        </div>
      </article>
    </div>
    <footer class="connection-actions">
      <button
        type="button"
        class="btn primary"
        :disabled="!connected || opening || !connectionProviders.length"
        @click="$emit('open-selected', connectionProviders)"
      >
        <ExternalLink :size="14" aria-hidden="true" />打开所选网页
      </button>
    </footer>
  </section>
</template>

<script setup>
import { computed } from "vue"
import { ExternalLink } from "lucide-vue-next"
import chatgptLogo from "@/assets/ai-icons/openai.svg"
import claudeLogo from "@/assets/ai-icons/claude.svg"
import deepseekLogo from "@/assets/ai-icons/deepseek.svg"
import doubaoLogo from "@/assets/ai-icons/doubao.svg"
import geminiLogo from "@/assets/ai-icons/gemini.svg"
import grokLogo from "@/assets/ai-icons/grok.svg"
import kimiLogo from "@/assets/ai-icons/kimi.svg"
import { models, statusLabel } from "../models"

const modelLogos = {
  chatgpt: chatgptLogo,
  claude: claudeLogo,
  deepseek: deepseekLogo,
  doubao: doubaoLogo,
  gemini: geminiLogo,
  grok: grokLogo,
  kimi: kimiLogo
}

const profile = defineModel("profile", { type: String, required: true })
const connectionProviders = defineModel("providers", {
  type: Array,
  required: true
})
const props = defineProps({
  profiles: { type: Array, required: true },
  modelStates: { type: Object, required: true },
  onlineModelCount: { type: Number, required: true },
  notice: { type: String, default: "" },
  connected: Boolean,
  linking: Boolean,
  opening: Boolean,
  refreshing: Boolean
})
defineEmits(["connect", "open-model", "check-model", "open-selected"])

const activeProfile = computed(() =>
  props.profiles.find((item) => item.id === profile.value)
)

function modelStatus(provider) {
  return props.connected ? props.modelStates[provider] : "disconnected"
}
</script>

<style scoped lang="less">
.connection-status {
  min-height: 0;
  flex: 1;
  overflow: auto;
  padding: 14px 18px;
  background: var(--surface);
  .panel {
    background: var(--surface);
    border: 1px solid var(--line);
    border-radius: var(--radius);
    box-shadow: var(--shadow-sm);
  }
  .row {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .spread {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
  }
  .muted {
    color: var(--muted);
  }
  .tiny {
    font-size: 12px;
  }
  .pill {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    border-radius: 20px;
    padding: 3px 9px;
    font-size: 12px;
    background: var(--surface-3);
    color: var(--text-2);
    white-space: nowrap;
    &.ok {
      background: var(--green-bg);
      color: var(--green);
    }
  }
  .connection-state {
    color: var(--connection-tone, var(--text-2));
    &[data-connection-state="ready"] {
      --connection-tone: var(--green);
      --connection-bg: var(--green-bg);
    }
    &[data-connection-state="login-required"] {
      --connection-tone: var(--color-warning);
      --connection-bg: var(--amber-bg);
    }
    &[data-connection-state="unavailable"] {
      --connection-tone: var(--red);
      --connection-bg: var(--red-bg);
    }
    &.pill {
      background: var(--connection-bg, var(--surface-3));
    }
  }
  .work-notice {
    margin: 0;
    padding: 7px 9px;
    background: var(--amber-bg);
    color: var(--amber);
    overflow-wrap: anywhere;
  }
  .btn {
    border: 1px solid var(--line);
    background: var(--surface);
    color: var(--text-2);
    padding: 6px 11px;
    border-radius: 8px;
    font-size: 14px;
    display: inline-flex;
    align-items: center;
    gap: 5px;
    white-space: nowrap;
    transition: 0.15s;
    &:hover {
      border-color: var(--blue-border);
      background: var(--blue-soft);
      color: var(--blue);
    }
    &:disabled {
      opacity: 0.5;
      cursor: not-allowed;
    }
    &.primary {
      background: var(--blue);
      border-color: var(--blue);
      color: #fff;
      &:hover {
        background: var(--blue-hover);
        border-color: var(--blue-hover);
        color: #fff;
      }
    }
    &.small {
      padding: 4px 9px;
      font-size: 13px;
      border-radius: 7px;
    }
  }
  .stats {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 10px;
    margin-bottom: 12px;
    .stat {
      padding: 12px 14px;
      .value {
        font-size: 24px;
        margin-top: 2px;
      }
    }
  }
  .bridge-strip {
    padding: 13px 16px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 14px;
    margin-bottom: 14px;
    flex-wrap: wrap;
    .row {
      .bridge-symbol {
        width: 38px;
        height: 38px;
        border-radius: 10px;
        background: var(--blue-soft);
        color: var(--blue);
        display: grid;
        place-items: center;
        font-size: 22px;
      }
    }
    .connection-tools {
      .profile-select {
        max-width: 180px;
        padding: 4px 8px;
        border: 1px solid var(--line-strong);
        border-radius: 7px;
        background: var(--surface);
        color: var(--text);
        outline: none;
        &:focus {
          border-color: var(--blue);
          box-shadow: 0 0 0 3px rgba(57, 120, 216, 0.12);
        }
      }
      .pill {
        .dot {
          width: 7px;
          height: 7px;
          border-radius: 50%;
          display: inline-block;
          background: var(--green);
          margin-right: 5px;
        }
      }
    }
  }
  .site-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 10px;
    .site-card {
      padding: 12px 14px;
      min-width: 0;
      .spread {
        .connection-choice {
          flex-wrap: wrap;
          .site-domain {
            display: block;
            overflow-wrap: anywhere;
          }
          .model-logo {
            box-sizing: border-box;
            display: block;
            width: 28px;
            height: 28px;
            flex: none;
            padding: 4px;
            border-radius: 8px;
            background: #fff;
            object-fit: contain;
          }
        }
      }
      .site-state-grid {
        display: grid;
        grid-template-columns: 1fr 1fr;
        gap: 8px;
        margin: 10px 0 8px;
        .site-state {
          background: var(--surface-2);
          border: 1px solid var(--line);
          border-radius: 8px;
          padding: 7px 9px;
          display: grid;
          gap: 3px;
          .state-label {
            font-size: 12px;
            color: var(--muted);
          }
        }
      }
      .site-actions {
        display: flex;
        gap: 6px;
        border-top: 1px solid var(--line);
        padding-top: 9px;
        flex-wrap: wrap;
        .btn {
          flex: 1;
          justify-content: center;
        }
      }
    }
  }
  .state-good {
    color: var(--green);
  }
  .state-warn {
    color: var(--amber);
  }
  .state-bad {
    color: var(--red);
  }
  .connection-actions {
    display: flex;
    justify-content: flex-end;
    margin-top: 12px;
  }
}
</style>
