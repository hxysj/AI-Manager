<template>
  <section class="connection-status" aria-label="网页 AI 连接状态">
    <div class="connection-frame">
      <section
        class="bridge-overview workspace-panel"
        aria-labelledby="zhishu-bridge-title"
      >
        <div class="bridge-head">
          <div class="bridge-title">
            <h2 id="zhishu-bridge-title" class="section-title">
              Chrome 浏览器
            </h2>
            <span
              class="workspace-pill workspace-connection-state"
              :data-connection-state="connected ? 'ready' : 'disconnected'"
            >
              {{ connected ? "桥接已连接" : "扩展未连接" }}
            </span>
          </div>
          <div class="bridge-actions">
            <select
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
            <button
              v-if="!connected"
              class="workspace-btn small primary"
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
        <dl class="bridge-stats">
          <div class="bridge-stat">
            <dt class="stat-label">接入网站</dt>
            <dd class="stat-value">{{ models.length }}</dd>
          </div>
          <div class="bridge-stat">
            <dt class="stat-label">登录可用</dt>
            <dd class="stat-value stat-ready">{{ onlineModelCount }}</dd>
          </div>
          <div class="bridge-stat">
            <dt class="stat-label">需要处理</dt>
            <dd class="stat-value stat-pending">
              {{ models.length - onlineModelCount }}
            </dd>
          </div>
        </dl>
      </section>
      <p v-if="notice" class="workspace-notice connection-notice" role="status">
        {{ notice }}
      </p>
      <section
        class="site-panel workspace-panel"
        aria-labelledby="zhishu-site-title"
      >
        <header class="site-toolbar">
          <h2 id="zhishu-site-title" class="section-title">网站连接</h2>
          <button
            type="button"
            class="workspace-btn small primary"
            :disabled="!connected || opening || !connectionProviders.length"
            @click="$emit('open-selected', connectionProviders)"
          >
            <ExternalLink :size="14" aria-hidden="true" />
            <span>打开所选网页（{{ connectionProviders.length }}）</span>
          </button>
        </header>
        <ul class="site-list">
          <li v-for="model in models" :key="model.id" class="site-row">
            <label class="connection-choice">
              <input
                v-model="connectionProviders"
                class="site-checkbox"
                type="checkbox"
                :value="model.id"
                :disabled="opening"
                :aria-label="`选择 ${model.name}`"
              />
              <img class="model-logo" :src="modelLogos[model.id]" alt="" />
              <span class="site-name">
                {{ model.name }}
                <small class="site-domain">{{ model.site }}</small>
              </span>
            </label>
            <DeepSeekModeSwitches
              v-if="
                model.id === 'deepseek' && modelStatus(model.id) === 'ready'
              "
              :modes="deepSeekModes"
              :disabled="working || opening || updatingDeepSeekModes"
              @toggle="$emit('toggle-deep-seek-mode', $event)"
            />
            <div class="site-controls">
              <span class="site-login">
                <span
                  class="workspace-pill workspace-connection-state"
                  :data-connection-state="modelStatus(model.id)"
                >
                  {{ statusLabel(modelStatus(model.id)) }}
                </span>
              </span>
              <div class="site-actions">
                <button
                  type="button"
                  class="workspace-btn small"
                  :aria-label="`打开 ${model.name} 网站`"
                  :disabled="!connected || opening"
                  @click="$emit('open-model', model.id)"
                >
                  打开网站
                </button>
                <button
                  type="button"
                  class="workspace-btn small"
                  :aria-label="`检测 ${model.name} 状态`"
                  :disabled="!connected || refreshing || opening"
                  @click="$emit('check-model', model.id)"
                >
                  检测状态
                </button>
              </div>
            </div>
          </li>
        </ul>
      </section>
    </div>
  </section>
</template>

<script setup>
import { computed } from "vue"
import { ExternalLink } from "lucide-vue-next"
import chatgptLogo from "../assets/site-icons/chatgpt.png"
import claudeLogo from "../assets/site-icons/claude.svg"
import deepseekLogo from "../assets/site-icons/deepseek.svg"
import doubaoLogo from "../assets/site-icons/doubao.png"
import geminiLogo from "../assets/site-icons/gemini.png"
import grokLogo from "../assets/site-icons/grok.png"
import kimiLogo from "../assets/site-icons/kimi.ico"
import { models, statusLabel } from "../models"
import DeepSeekModeSwitches from "./DeepSeekModeSwitches.vue"

// ChatGPT、Gemini 和 Grok 使用官方发布的应用图标，其余使用官网站点图标。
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
  deepSeekModes: { type: Object, default: null },
  onlineModelCount: { type: Number, required: true },
  notice: { type: String, default: "" },
  connected: Boolean,
  working: Boolean,
  updatingDeepSeekModes: Boolean,
  linking: Boolean,
  opening: Boolean,
  refreshing: Boolean
})
defineEmits([
  "connect",
  "open-model",
  "check-model",
  "open-selected",
  "toggle-deep-seek-mode"
])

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
  background: var(--color-panel-soft);

  .connection-frame {
    display: flex;
    width: min(100%, var(--connection-content-width));
    flex-direction: column;
    gap: 12px;
    margin-inline: auto;
    padding: 14px var(--connection-gutter) 20px;

    .section-title {
      margin: 0;
      color: var(--text);
      font-size: 15px;
      line-height: 1.25;
    }

    .workspace-btn.small,
    .profile-select {
      height: var(--workspace-control-height);
      padding-block: 0;
      font-size: 13px;
      line-height: 1;
    }
    .workspace-btn.small {
      justify-content: center;
    }
    .workspace-pill {
      font-size: 12px;
    }
    .connection-notice {
      border-radius: 7px;
      font-size: 13px;
    }

    .bridge-overview {
      .bridge-head {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        justify-content: space-between;
        gap: 8px 12px;
        padding: 10px 13px;
        .bridge-title,
        .bridge-actions {
          display: flex;
          min-width: 0;
          flex-wrap: wrap;
          align-items: center;
          gap: 7px;
        }
        .bridge-actions {
          .profile-select {
            min-width: 0;
            width: 168px;
            max-width: 100%;
            padding-inline: 8px;
            border: 1px solid var(--line-strong);
            border-radius: 7px;
            background: var(--surface);
            color: var(--text);
          }
        }
      }
      .bridge-stats {
        display: flex;
        flex-wrap: wrap;
        gap: 1px;
        margin: 0;
        overflow: hidden;
        border-top: 1px solid var(--line);
        border-radius: 0 0 calc(var(--radius) - 1px) calc(var(--radius) - 1px);
        background: var(--line);
        .bridge-stat {
          display: flex;
          flex: 1 1 94px;
          align-items: center;
          justify-content: space-between;
          gap: 6px;
          padding: 7px 13px;
          background: var(--color-panel-soft);
          .stat-label {
            color: var(--text-2);
            font-size: 12px;
          }
          .stat-value {
            margin: 0;
            color: var(--text);
            font-size: 18px;
            font-variant-numeric: tabular-nums;
            &.stat-ready {
              color: var(--green);
            }
            &.stat-pending {
              color: var(--color-warning);
            }
          }
        }
      }
    }

    .site-panel {
      .site-toolbar {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        justify-content: space-between;
        gap: 7px 12px;
        padding: 9px 13px;
        border-bottom: 1px solid var(--line);
      }
      .site-list {
        margin: 0;
        padding: 0;
        overflow: hidden;
        border-radius: 0 0 calc(var(--radius) - 1px) calc(var(--radius) - 1px);
        list-style: none;
        .site-row {
          display: flex;
          min-height: 54px;
          flex-wrap: wrap;
          align-items: center;
          justify-content: space-between;
          gap: 7px 12px;
          padding: 7px 13px;
          & + .site-row {
            border-top: 1px solid var(--line);
          }
          &:has(.site-checkbox:checked) {
            background: var(--blue-soft);
          }
          .connection-choice {
            display: flex;
            min-width: 0;
            flex: 1 1 155px;
            align-items: center;
            gap: 8px;
            cursor: pointer;
            .site-checkbox {
              width: 16px;
              height: 16px;
              flex: none;
              margin: 0;
              accent-color: var(--blue);
            }
            .model-logo {
              display: block;
              width: 30px;
              height: 30px;
              flex: none;
              border-radius: 7px;
              object-fit: contain;
            }
            .site-name {
              min-width: 0;
              font-size: 14px;
              line-height: 1.3;
              overflow-wrap: anywhere;
              .site-domain {
                display: block;
                color: var(--text-2);
                font-size: 12px;
              }
            }
          }
          .site-controls,
          .site-actions {
            display: flex;
            min-width: 0;
            flex-wrap: wrap;
            align-items: center;
            gap: 7px;
          }
          .site-controls {
            .site-login {
              min-width: 112px;
            }
          }
        }
      }
    }
  }
}
</style>
