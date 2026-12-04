<template>
  <section class="input-share" aria-label="键鼠共享">
    <p v-if="!status && !failure" class="connection-note" role="status">
      正在读取设备状态…
    </p>
    <p v-else-if="status?.supported === false" class="connection-note">
      键鼠共享适用于 Windows。
    </p>
    <div v-else-if="status" class="sharing-body">
      <div class="desktop-layout" :data-edge="status.edge || edge">
        <div
          class="desktop local-desktop"
          :data-active="status.mode !== 'controlling'"
        >
          <Monitor :size="26" aria-hidden="true" />
          <span class="desktop-role">{{
            status.mode === "receiving" ? "正在接收键鼠" : "本机"
          }}</span>
          <span class="desktop-name">{{ status.localName || "本机" }}</span>
        </div>
        <div
          class="desktop connected-desktop"
          :data-online="selectedPeer?.online"
          :data-active="status.mode === 'controlling'"
        >
          <Monitor :size="26" aria-hidden="true" />
          <span class="desktop-role">{{
            status.mode === "controlling"
              ? "正在接收键鼠"
              : selectedPeer?.online
                ? "在线设备"
                : "对端"
          }}</span>
          <span class="desktop-name">{{
            selectedPeer?.name || "选择已配对设备"
          }}</span>
        </div>
      </div>

      <div class="sharing-controls">
        <div class="connection-state" role="status">
          <span
            class="state-dot"
            :data-connected="connected"
            aria-hidden="true"
          />
          <span>{{ stateText }}</span>
        </div>
        <div
          v-if="!status.running || !status.peers.length"
          class="pairing-empty"
        >
          <p>
            {{
              status.running
                ? "请先在设备快传中配对两台电脑。"
                : "请先启动设备快传服务。"
            }}
          </p>
          <el-button @click="$emit('open-lan-share')">打开设备快传</el-button>
        </div>
        <template v-else>
          <div class="connection-fields">
            <label class="connection-field">
              <span>配对设备</span>
              <el-select
                v-model="peerId"
                :disabled="busy || connected"
                aria-label="配对设备"
              >
                <el-option
                  v-for="peer in status.peers"
                  :key="peer.id"
                  :label="peer.online ? peer.name : `${peer.name}（离线）`"
                  :value="peer.id"
                />
              </el-select>
            </label>
            <label class="connection-field">
              <span>从本机哪侧切换</span>
              <el-select
                v-model="edge"
                :disabled="busy || connected"
                aria-label="切换方向"
              >
                <el-option
                  v-for="item in edges"
                  :key="item.value"
                  :label="item.label"
                  :value="item.value"
                />
              </el-select>
            </label>
          </div>
          <div class="sharing-options">
            <el-checkbox v-model="remember" :disabled="busy || connected">
              记住设备并自动连接
            </el-checkbox>
            <el-checkbox v-model="clipboard" :disabled="busy || connected">
              自动同步剪贴板文本
            </el-checkbox>
          </div>
          <div class="connection-actions">
            <el-button
              v-if="connected || status.automatic"
              type="danger"
              plain
              :loading="busy === 'stop'"
              @click="dispatch('stop')"
            >
              结束共享
            </el-button>
            <template v-if="!connected">
              <el-button
                :disabled="!canConnect"
                :loading="busy === 'allow'"
                @click="dispatch('allow')"
              >
                允许控制
              </el-button>
              <el-button
                type="primary"
                :disabled="!canConnect"
                :loading="busy === 'start'"
                @click="dispatch('start')"
              >
                {{
                  status.paused && status.automatic ? "恢复连接" : "连接并共享"
                }}
              </el-button>
            </template>
          </div>
        </template>
      </div>
      <div class="sharing-help">
        <p>
          被控电脑点「允许控制」，控制电脑再点「连接并共享」。记住设备后，设备快传服务运行时会自动连接。
        </p>
        <p>
          光标推向选定边缘即可切过去，从对端对应边缘移回。控制端按
          <kbd>Ctrl</kbd> + <kbd>Alt</kbd> + <kbd>Esc</kbd> 可暂停共享。
        </p>
        <p>两端开启剪贴板同步后，在任一台电脑复制文本，另一台可直接粘贴。</p>
      </div>
    </div>
    <p
      v-if="failure || status?.error"
      class="feedback"
      data-tone="error"
      role="alert"
    >
      {{ failure || status.error }}
    </p>
  </section>
</template>

<script setup>
import { computed, onBeforeUnmount, onMounted, ref } from "vue"
import { Monitor } from "lucide-vue-next"
import { lanShareApi } from "@/api"

defineEmits(["open-lan-share"])

const edges = [
  { label: "右侧", value: "right" },
  { label: "左侧", value: "left" },
  { label: "上方", value: "top" },
  { label: "下方", value: "bottom" }
]
const status = ref(null)
const peerId = ref("")
const edge = ref("right")
const clipboard = ref(false)
const remember = ref(true)
const busy = ref("")
const failure = ref("")
let timer
let refreshing = false
let closed = false

const selectedPeer = computed(() =>
  status.value?.peers?.find(
    (peer) => peer.id === (status.value.peerId || peerId.value)
  )
)
const connected = computed(() => Boolean(status.value?.peerId))
const canConnect = computed(() =>
  Boolean(
    selectedPeer.value &&
    (remember.value || selectedPeer.value.online) &&
    !busy.value
  )
)
const stateText = computed(() => {
  const state = status.value
  const direction = edges.find(
    (item) => item.value === (state.edge || edge.value)
  ).label
  if (state.mode === "idle") {
    if (state.paused && state.automatic) return "自动连接已暂停"
    if (state.automatic?.role === "source") return "正在等待自动连接"
    if (state.automatic?.role === "receiver") return "已授权 · 等待对端连接"
  }
  return {
    idle: "等待连接",
    allowed: `等待对方连接，剩余 ${state.expiresIn} 秒`,
    connecting: "正在连接对端",
    ready: `已连接 · 从本机屏幕${direction}切换`,
    controlling: "正在控制对端",
    connected: "已连接 · 等待对方切入",
    receiving: "对端正在控制本机"
  }[state.mode]
})

// 定期刷新连接状态，同时维持本工具页面的控制授权。
async function refresh() {
  if (refreshing || closed) return
  refreshing = true
  try {
    const result = await lanShareApi.inputShare({ action: "status" })
    if (closed) return
    const first = status.value === null
    status.value = result.data
    const peers = status.value.peers || []
    if (first && status.value.automatic) {
      const saved = status.value.automatic
      peerId.value = saved.peerId
      edge.value = saved.edge
      clipboard.value = saved.clipboard
    }
    if (!peers.some((peer) => peer.id === peerId.value)) {
      peerId.value = peers.find((peer) => peer.online)?.id || peers[0]?.id || ""
    }
  } catch (error) {
    failure.value = String(error?.message || error)
  } finally {
    refreshing = false
  }
}

// 连接与授权设置沿用快传接口。
async function dispatch(action) {
  if (busy.value && action !== "stop") return
  busy.value = action
  failure.value = ""
  try {
    await lanShareApi.inputShare({
      action,
      peerId: peerId.value,
      edge: edge.value,
      clipboard: clipboard.value,
      remember: remember.value
    })
  } catch (error) {
    failure.value = String(error?.message || error)
  } finally {
    busy.value = ""
    await refresh()
  }
}

onMounted(() => {
  async function poll() {
    await refresh()
    if (!closed) timer = setTimeout(poll, connected.value ? 150 : 750)
  }
  void poll()
})
onBeforeUnmount(() => {
  closed = true
  clearTimeout(timer)
})
</script>

<style scoped lang="less">
.input-share {
  min-height: 0;
  overflow: auto;
  padding: clamp(14px, 3vw, 32px);
  color: var(--el-text-color-primary);

  .sharing-body {
    max-width: 820px;
    margin-inline: auto;

    .desktop-layout {
      display: flex;
      align-items: stretch;
      justify-content: center;
      gap: 10px;
      padding: clamp(18px, 4vw, 36px);
      border: 1px solid var(--el-border-color-light);
      border-radius: 12px 12px 0 0;
      background: var(--el-fill-color-light);

      .desktop {
        display: grid;
        justify-items: center;
        align-content: center;
        min-width: 0;
        width: min(240px, 48%);
        min-height: 116px;
        padding: 12px;
        border: 1px solid var(--el-border-color);
        border-bottom-width: 4px;
        border-radius: 8px;
        background: var(--el-bg-color);
        text-align: center;

        .desktop-role {
          margin-top: 5px;
          color: var(--el-text-color-secondary);
          font-size: 12px;
        }

        .desktop-name {
          max-width: 100%;
          overflow-wrap: anywhere;
        }
      }

      .desktop[data-active="true"] {
        background: var(--el-color-primary-light-9);
        color: var(--el-color-primary);
        border-color: var(--el-color-primary);
      }

      .connected-desktop[data-online="true"][data-active="false"] {
        border-color: var(--el-color-success);
      }

      &[data-edge="left"] {
        flex-direction: row-reverse;
      }

      &[data-edge="top"],
      &[data-edge="bottom"] {
        flex-direction: column;
        align-items: center;

        .desktop {
          width: min(240px, 100%);
        }
      }

      &[data-edge="top"] {
        flex-direction: column-reverse;
      }
    }

    .sharing-controls {
      display: grid;
      gap: 14px;
      padding: clamp(14px, 3vw, 24px);
      border: 1px solid var(--el-border-color-light);
      border-top: 0;
      border-radius: 0 0 12px 12px;
      background: var(--el-bg-color);

      .connection-state {
        display: flex;
        align-items: center;
        gap: 6px;

        .state-dot {
          width: 7px;
          height: 7px;
          border-radius: 50%;
          background: var(--el-text-color-placeholder);

          &[data-connected="true"] {
            background: var(--el-color-success);
          }
        }
      }

      .connection-fields {
        display: grid;
        grid-template-columns: repeat(auto-fit, minmax(min(100%, 180px), 1fr));
        gap: 12px;

        .connection-field {
          display: grid;
          gap: 5px;
          color: var(--el-text-color-secondary);
          font-size: 13px;
        }
      }

      .connection-actions {
        display: flex;
        flex-wrap: wrap;
        gap: 8px;

        :deep(.el-button) {
          margin: 0;
        }
      }

      .sharing-options {
        display: flex;
        flex-wrap: wrap;
        column-gap: 16px;

        :deep(.el-checkbox) {
          margin: 0;
        }
      }

      .pairing-empty {
        .el-button {
          margin-top: 7px;
        }
      }
    }

    .sharing-help {
      display: grid;
      gap: 4px;
      margin-top: 12px;
      color: var(--el-text-color-secondary);
      font-size: 13px;
    }
  }

  .feedback {
    margin: 12px auto 0;
    max-width: 820px;

    &[data-tone="error"] {
      color: var(--el-color-danger);
    }
  }
}
</style>
