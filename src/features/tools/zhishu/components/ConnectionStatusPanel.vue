<template>
  <section class="content connection-status" aria-label="网页 AI 连接状态">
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
            <span class="model-avatar" aria-hidden="true">{{
              model.name[0]
            }}</span>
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
            <span>浏览器通道</span>
            <div :class="connected ? 'state-good' : 'state-bad'">
              {{ connected ? "Chrome 已连接" : "扩展未连接" }}
            </div>
          </div>
          <div class="site-state">
            <span>网站账号</span>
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
import { models, statusLabel } from "../models"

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
