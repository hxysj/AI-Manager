<template>
  <main class="mcp-panel">
    <p v-if="error" class="mcp-error" role="alert">{{ error }}</p>
    <div v-if="state" class="mcp-connections">
      <section v-for="item in providers" :key="item.id" class="mcp-provider">
        <header class="mcp-provider-head">
          <div class="mcp-provider-title">
            <h2 class="mcp-name">{{ item.name }}</h2>
            <span class="mcp-mode">{{ item.mode }}</span>
          </div>
          <span class="mcp-status" :class="state[item.id].lifecycle">
            {{ statusLabels[state[item.id].lifecycle] }}
          </span>
        </header>
        <p class="mcp-hint">{{ item.hint }}</p>
        <p v-if="state[item.id].error" class="mcp-error" role="alert">
          {{ state[item.id].error }}
        </p>
        <p v-if="state[item.id].activityError" class="mcp-error" role="alert">
          有调用的活动记录写入失败。
        </p>

        <form
          v-if="item.id === 'chatgpt'"
          class="mcp-form"
          @submit.prevent="save"
        >
          <label class="mcp-field">
            <span>Tunnel ID</span>
            <input
              v-model.trim="tunnelId"
              class="mcp-input"
              required
              autocomplete="off"
              :disabled="busy || active(item.id)"
            />
          </label>
          <label class="mcp-field">
            <span>Runtime API Key</span>
            <input
              v-model="apiKey"
              class="mcp-input"
              type="password"
              autocomplete="off"
              :placeholder="
                state.chatgptConfig.hasApiKey
                  ? '已保存，同一 Tunnel ID 可留空'
                  : ''
              "
              :disabled="busy || active(item.id)"
            />
          </label>
          <button
            class="mcp-button"
            type="submit"
            :disabled="busy || active(item.id)"
          >
            保存
          </button>
        </form>

        <div
          v-if="item.id === 'gemini' && state.gemini.mcpUrl"
          class="mcp-endpoint"
        >
          <code class="mcp-address">{{ state.gemini.mcpUrl }}</code>
          <button
            class="mcp-button"
            type="button"
            :disabled="busy"
            @click="copyUrl"
          >
            复制地址
          </button>
        </div>
        <div v-if="item.id === 'gemini' && pairingCode" class="mcp-endpoint">
          <code class="mcp-address" aria-label="一次性授权码">{{
            pairingCode
          }}</code>
          <button class="mcp-button" type="button" @click="copyCode">
            复制授权码
          </button>
        </div>

        <div class="mcp-actions">
          <button
            class="mcp-button"
            :class="{ primary: !active(item.id) }"
            type="button"
            :disabled="
              busy ||
              (item.id === 'chatgpt' &&
                !active(item.id) &&
                (!state.chatgptConfig.hasApiKey ||
                  tunnelId !== state.chatgptConfig.tunnelId ||
                  apiKey !== ''))
            "
            @click="changeConnection(item.id)"
          >
            {{
              state[item.id].lifecycle === "downloading"
                ? "取消下载"
                : active(item.id)
                  ? "停止连接"
                  : "启动连接"
            }}
          </button>
          <button
            v-if="item.id === 'gemini' && state.gemini.mcpUrl"
            class="mcp-button"
            type="button"
            :disabled="busy"
            @click="generateCode"
          >
            生成一次性授权码
          </button>
        </div>
        <div class="mcp-activity">
          <span v-if="item.id === 'gemini'"
            >最近授权 {{ formatDateTime(state.gemini.lastAuthorizedAt) }}</span
          >
          <span
            >最近工具调用
            {{ formatDateTime(state[item.id].lastToolCallAt) }}</span
          >
        </div>
      </section>
    </div>
    <section v-if="state" class="mcp-workspace">
      <header class="mcp-section-head">
        <h2>项目授权</h2>
        <button
          class="mcp-button"
          type="button"
          :disabled="busy"
          @click="registerProject"
        >
          注册目录
        </button>
      </header>
      <p class="mcp-hint">
        先注册本地项目，再为连接保存只读授权。子目录留空时授权整个项目。
      </p>
      <label v-if="projects.length" class="mcp-field">
        <span>项目</span>
        <select
          v-model="projectId"
          class="mcp-input"
          :disabled="busy"
          @change="syncGrant"
        >
          <option
            v-for="project in projects"
            :key="project.id"
            :value="project.id"
          >
            {{ project.name }}
          </option>
        </select>
      </label>
      <p v-else class="mcp-hint">尚未注册项目。</p>
      <template v-if="selectedProject">
        <p class="mcp-project-path">{{ selectedProject.root }}</p>
        <div class="mcp-grant-state">
          <span v-for="item in providers" :key="item.id">
            {{ item.name }} ·
            {{
              selectedProject[item.id] === null
                ? "未授权"
                : selectedProject[item.id] || "整个项目"
            }}
          </span>
        </div>
        <form class="mcp-grant-form" @submit.prevent="saveGrant(grantRoot)">
          <label class="mcp-field">
            <span>连接</span>
            <select
              v-model="grantProvider"
              class="mcp-input"
              @change="syncGrant"
            >
              <option v-for="item in providers" :key="item.id" :value="item.id">
                {{ item.name }}
              </option>
            </select>
          </label>
          <label class="mcp-field">
            <span>授权子目录</span>
            <input
              v-model.trim="grantRoot"
              class="mcp-input"
              placeholder="例如 docs/specs"
              maxlength="1024"
            />
          </label>
          <button
            class="mcp-button"
            type="submit"
            :disabled="
              busy ||
              (grantProvider === 'chatgpt' && !state.chatgptConfig.tunnelId)
            "
          >
            保存授权
          </button>
          <button
            class="mcp-button"
            type="button"
            :disabled="busy || selectedProject[grantProvider] === null"
            @click="saveGrant(null)"
          >
            撤销授权
          </button>
        </form>
        <p
          v-if="grantProvider === 'chatgpt' && !state.chatgptConfig.tunnelId"
          class="mcp-hint"
        >
          先在上方保存 ChatGPT 的 Tunnel ID 与 Runtime API Key。
        </p>
        <button
          class="mcp-button"
          type="button"
          :disabled="busy"
          @click="unregisterProject"
        >
          注销项目
        </button>
      </template>
    </section>

    <section v-if="state" class="mcp-workspace">
      <header class="mcp-section-head">
        <h2>活动记录</h2>
        <button
          class="mcp-button"
          type="button"
          :disabled="busy || loadingActivity"
          @click="loadActivity()"
        >
          刷新记录
        </button>
      </header>
      <p v-if="!activity.length" class="mcp-hint">
        {{ loadingActivity ? "正在读取记录…" : "暂无工具调用记录。" }}
      </p>
      <div v-else class="mcp-records">
        <table class="mcp-record-table">
          <thead>
            <tr>
              <th
                v-for="column in activityColumns"
                :key="column"
                class="mcp-record-cell"
                scope="col"
              >
                {{ column }}
              </th>
            </tr>
          </thead>
          <tbody>
            <tr v-for="entry in activity" :key="entry.id">
              <td class="mcp-record-cell">
                {{ formatDateTime(entry.startedAt) }}
              </td>
              <td class="mcp-record-cell">
                {{ entry.provider === "chatgpt" ? "ChatGPT" : "Gemini" }}
              </td>
              <td class="mcp-record-cell">
                <code>{{ entry.tool }}</code>
              </td>
              <td class="mcp-record-cell">{{ entry.projectName || "—" }}</td>
              <td class="mcp-record-cell">
                {{ activityLabels[entry.outcome] }} · {{ entry.durationMs }} ms
                <small v-if="entry.summary" class="mcp-record-summary">{{
                  entry.summary
                }}</small>
              </td>
            </tr>
          </tbody>
        </table>
      </div>
      <button
        v-if="nextActivity"
        class="mcp-button"
        type="button"
        :disabled="loadingActivity"
        @click="loadActivity(nextActivity)"
      >
        加载更早记录
      </button>
    </section>
    <p v-else-if="!error" class="mcp-hint">正在读取连接状态…</p>
  </main>
</template>

<script setup>
import { computed, onBeforeUnmount, onMounted, ref } from "vue"
import { request } from "@/api/request"
import { systemApi } from "@/api"
import { formatDateTime } from "@/utils/formatters"
import { createMessage } from "@/utils/message"

const providers = [
  {
    id: "chatgpt",
    name: "ChatGPT",
    mode: "Secure Tunnel",
    hint: "在 ChatGPT 中选择 Tunnel ID。本机 tunnel-client 用 Runtime API Key 连接 OpenAI，并用本次启动生成的本地凭据访问 MCP。"
  },
  {
    id: "gemini",
    name: "Gemini",
    mode: "Cloudflare Quick Tunnel",
    hint: "在 Gemini 自定义应用中填写公网 MCP 地址。用有效期 5 分钟的本地一次性授权码同意授权，之后 Gemini 用 OAuth 访问令牌调用。"
  }
]
const statusLabels = {
  stopped: "未启动",
  downloading: "正在下载 cloudflared",
  starting: "连接中",
  running: "连接就绪",
  disconnected: "暂时不可用",
  error: "连接失败"
}
const state = ref(null)
const tunnelId = ref("")
const apiKey = ref("")
const pairingCode = ref("")
const error = ref("")
const busy = ref(false)
const projects = ref([])
const projectId = ref("")
const selectedProject = computed(() =>
  projects.value.find((project) => project.id === projectId.value)
)
const grantProvider = ref("chatgpt")
const grantRoot = ref("")
const activity = ref([])
const nextActivity = ref(null)
const loadingActivity = ref(false)
const activityColumns = ["时间", "连接", "工具", "项目", "结果"]
const activityLabels = {
  success: "成功",
  denied: "拒绝",
  invalid: "参数无效",
  failed: "失败"
}
let poll
let codeExpiry
let mounted = false
let reading = false
let epoch = 0

function active(provider) {
  return ["downloading", "starting", "running", "disconnected"].includes(
    state.value[provider].lifecycle
  )
}

function applyState(next, resetForm = false) {
  if (!state.value || resetForm)
    tunnelId.value = next.chatgptConfig.tunnelId || ""
  if (
    !next.gemini.mcpUrl ||
    state.value?.gemini.generation !== next.gemini.generation ||
    state.value?.gemini.lastAuthorizedAt !== next.gemini.lastAuthorizedAt
  ) {
    pairingCode.value = ""
  }
  state.value = next
}

// 状态轮询只更新观察结果，进行中的编辑和较新的操作结果保持有效。
async function refresh() {
  if (busy.value || reading) return
  const observed = epoch
  reading = true
  try {
    const next = await request("web-mcp:state")
    if (mounted && observed === epoch) {
      if (!state.value) error.value = ""
      applyState(next)
    }
  } catch (cause) {
    if (mounted && observed === epoch && !state.value)
      error.value = String(cause)
  } finally {
    reading = false
  }
}

async function run(action, payload, onSuccess) {
  if (busy.value) return
  ++epoch
  busy.value = true
  error.value = ""
  try {
    const result = await request(`web-mcp:${action}`, payload)
    if (mounted && onSuccess) await onSuccess(result)
    const next = await request("web-mcp:state")
    if (mounted) {
      applyState(next, action === "save-chatgpt")
      if (action === "save-chatgpt") await loadProjects()
    }
  } catch (cause) {
    if (mounted) error.value = String(cause)
  } finally {
    busy.value = false
  }
}

// 目录授权只通过桌面管理接口保存，空字符串授权整个项目，null 撤销授权。
async function loadProjects() {
  const items = await request("web-mcp:projects")
  if (!mounted) return
  projects.value = items
  if (!selectedProject.value) projectId.value = items[0]?.id || ""
  syncGrant()
}

function syncGrant() {
  grantRoot.value = selectedProject.value?.[grantProvider.value] || ""
}

async function registerProject() {
  try {
    const path = await systemApi.selectDirectory({ title: "注册 MCP 项目目录" })
    if (path && mounted) {
      await run("register-project", { path }, async (result) => {
        projectId.value = result.id
        await loadProjects()
      })
    }
  } catch (cause) {
    if (mounted) error.value = String(cause)
  }
}

function saveGrant(relativeRoot) {
  const project = selectedProject.value
  return run(
    "set-project-grant",
    {
      projectId: project.id,
      expectedRevision: project.revision,
      provider: grantProvider.value,
      tunnelId: state.value.chatgptConfig.tunnelId,
      relativeRoot
    },
    loadProjects
  )
}

function unregisterProject() {
  const project = selectedProject.value
  if (
    !window.confirm(`注销「${project.name}」并撤销两端授权？本地文件会保留。`)
  )
    return
  return run(
    "unregister-project",
    {
      projectId: project.id,
      expectedRevision: project.revision
    },
    loadProjects
  )
}

// 用最后一条记录的序号读取更早的活动，避开新记录插入时的分页位移。
async function loadActivity(before = null) {
  if (loadingActivity.value) return
  loadingActivity.value = true
  try {
    const page = await request("web-mcp:activity", { before })
    if (mounted) {
      activity.value = before ? [...activity.value, ...page.items] : page.items
      nextActivity.value = page.next
    }
  } catch (cause) {
    if (mounted) error.value = String(cause)
  } finally {
    loadingActivity.value = false
  }
}

function save() {
  const payload = {
    expectedRevision: state.value.chatgptConfig.revision,
    tunnelId: tunnelId.value,
    apiKey: apiKey.value
  }
  apiKey.value = ""
  return run("save-chatgpt", payload)
}

// 启停、领取授权码和复制地址均绑定当前连接代次。
function connection(provider) {
  return { provider, generation: state.value[provider].generation || null }
}

function changeConnection(provider) {
  if (active(provider)) return run("stop", connection(provider))
  const payload = connection(provider)
  if (provider === "chatgpt")
    payload.expectedRevision = state.value.chatgptConfig.revision
  return run("start", payload)
}

function copyUrl() {
  return run("copy-url", connection("gemini"), async (url) => {
    await navigator.clipboard.writeText(url)
    createMessage.success("MCP 地址已复制")
  })
}

function generateCode() {
  return run("pairing-code", connection("gemini"), (code) => {
    window.clearTimeout(codeExpiry)
    pairingCode.value = code
    codeExpiry = window.setTimeout(() => {
      pairingCode.value = ""
    }, 300000)
  })
}

async function copyCode() {
  try {
    await navigator.clipboard.writeText(pairingCode.value)
    createMessage.success("授权码已复制")
  } catch (cause) {
    error.value = String(cause)
  }
}

onMounted(() => {
  mounted = true
  refresh()
  loadProjects().catch((cause) => {
    if (mounted) error.value = String(cause)
  })
  loadActivity()
  poll = window.setInterval(refresh, 2500)
})

onBeforeUnmount(() => {
  mounted = false
  window.clearInterval(poll)
  window.clearTimeout(codeExpiry)
})
</script>

<style scoped lang="less">
.mcp-panel {
  min-height: 0;
  overflow-y: auto;
  padding: 12px 14px 24px;
  color: var(--color-text);

  .mcp-connections {
    overflow: hidden;
    background: var(--color-panel);
    border: 1px solid var(--color-line);
    border-radius: 12px;

    .mcp-provider {
      border-inline-start: 3px solid var(--color-primary);
      padding: 20px 24px;

      & + .mcp-provider {
        border-top: 1px solid var(--color-line);
        border-inline-start-color: #0d9468;
      }

      .mcp-provider-head,
      .mcp-actions,
      .mcp-activity,
      .mcp-form,
      .mcp-endpoint {
        display: flex;
        align-items: center;
        gap: 12px;
      }

      .mcp-provider-head {
        justify-content: space-between;

        .mcp-provider-title {
          display: flex;
          align-items: baseline;
          gap: 12px;

          .mcp-name {
            margin: 0;
            font-size: 18px;
          }
        }

        .mcp-status {
          border: 1px solid var(--color-line);
          border-radius: 20px;
          padding: 3px 10px;
          white-space: nowrap;

          &.running {
            color: var(--color-primary);
            background: var(--color-primary-soft);
          }

          &.error,
          &.disconnected {
            color: #dc5959;
          }
        }
      }

      .mcp-form {
        align-items: end;
        margin: 16px 0;
      }

      .mcp-endpoint {
        margin: 12px 0;
        padding: 6px 8px 6px 12px;
        border-radius: 7px;
        border: 1px solid var(--color-line);
        background: var(--color-panel-soft);

        .mcp-address {
          flex: 1;
          min-width: 0;
          overflow-wrap: anywhere;
          user-select: all;
        }
      }

      .mcp-activity {
        margin-top: 12px;
      }
    }
  }

  .mcp-mode,
  .mcp-hint,
  .mcp-activity {
    color: var(--color-text-muted);
  }

  .mcp-error {
    color: #dc5959;
  }

  .mcp-field {
    display: flex;
    flex: 1;
    min-width: 0;
    flex-direction: column;
    gap: 5px;

    .mcp-input {
      min-width: 0;
      height: 34px;
      padding: 0 10px;
      border: 1px solid var(--color-line);
      border-radius: 6px;
      background: var(--color-panel-soft);
      color: var(--color-text);
      font: inherit;
    }
  }

  .mcp-button {
    flex: none;
    height: 34px;
    padding: 0 12px;
    border: 1px solid var(--color-line);
    border-radius: 6px;
    background: var(--color-panel);
    color: var(--color-text);
    font: inherit;
    cursor: pointer;

    &.primary {
      border-color: var(--color-primary);
      color: var(--color-primary);
      background: var(--color-primary-soft);
    }

    &:disabled {
      opacity: 0.5;
      cursor: not-allowed;
    }
  }

  .mcp-workspace {
    margin-top: 14px;
    padding: 18px 24px;
    border: 1px solid var(--color-line);
    border-radius: 12px;
    background: var(--color-panel);

    .mcp-section-head,
    .mcp-grant-form,
    .mcp-grant-state {
      display: flex;
      align-items: center;
      gap: 12px;
    }

    .mcp-section-head {
      justify-content: space-between;
    }

    .mcp-grant-form {
      align-items: end;
      margin: 12px 0;
    }

    .mcp-project-path {
      color: var(--color-text-muted);
      overflow-wrap: anywhere;
    }

    .mcp-records {
      overflow-x: auto;

      .mcp-record-table {
        width: 100%;
        border-collapse: collapse;
        text-align: left;

        .mcp-record-cell {
          padding: 8px;
          border-bottom: 1px solid var(--color-line);

          .mcp-record-summary {
            display: block;
            color: var(--color-text-muted);
          }
        }
      }
    }
  }
}
</style>
