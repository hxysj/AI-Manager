<template>
  <section ref="workspace" class="traffic-workspace">
    <header class="traffic-toolbar" aria-label="流量观测工具栏">
      <div class="tool-group">
        <button
          type="button"
          title="代理服务器"
          @click="openSettings('proxies')"
        >
          <Server :size="16" aria-hidden="true" />代理服务器
        </button>
        <button type="button" title="分流规则" @click="openSettings('rules')">
          <ListTree :size="16" aria-hidden="true" />分流规则
        </button>
      </div>
      <div class="tool-group">
        <button type="button" :disabled="loading" @click="refreshFromToolbar">
          <RefreshCw :size="15" aria-hidden="true" />刷新
        </button>
        <button type="button" :aria-pressed="paused" @click="paused = !paused">
          <component
            :is="paused ? Play : Pause"
            :size="15"
            aria-hidden="true"
          />
          {{ paused ? "继续刷新" : "暂停刷新" }}
        </button>
      </div>
      <select
        v-model="connectionScope"
        class="connection-scope"
        aria-label="连接范围"
      >
        <option value="installed">已安装应用</option>
        <option value="all">全部连接</option>
      </select>
      <label class="connection-search">
        <Search :size="15" aria-hidden="true" />
        <input
          v-model.trim="query"
          placeholder="筛选应用、目标、PID"
          aria-label="筛选连接"
        />
      </label>
    </header>

    <section
      class="connection-pane"
      :style="{ flexGrow: split }"
      aria-label="连接"
    >
      <header class="pane-caption">
        <Network :size="14" aria-hidden="true" />
        连接
        <span class="pane-count">{{
          scopeReady ? filteredConnections.length : "—"
        }}</span>
      </header>
      <div class="table-scroll">
        <table class="connection-table">
          <colgroup>
            <col class="application-col" />
            <col class="target-col" />
            <col class="status-col" />
            <col class="route-col" />
            <col class="bytes-col" />
            <col class="bytes-col" />
          </colgroup>
          <thead>
            <tr>
              <th scope="col">应用程序</th>
              <th scope="col">目标</th>
              <th scope="col">时间 / 状态</th>
              <th scope="col" title="需要采集服务提供实际出口">规则 / 代理</th>
              <th scope="col" class="number-cell">发送</th>
              <th scope="col" class="number-cell">接收</th>
            </tr>
          </thead>
          <tbody>
            <tr
              v-for="connection in filteredConnections"
              :key="connection.id"
              :class="{ selected: selectedId === connection.id }"
              @click="selectedId = connection.id"
              @dblclick="showDetails(connection)"
            >
              <td :title="connection.appLabel">
                <button
                  type="button"
                  class="connection-app"
                  :aria-label="`查看 ${connection.appLabel} 到 ${connection.target} 的连接详情`"
                  @click.stop="showDetails(connection)"
                >
                  <img
                    v-if="appIcons.get(connection.appKey)"
                    :src="appIcons.get(connection.appKey)"
                    alt=""
                    decoding="async"
                  />
                  <AppWindow v-else :size="14" aria-hidden="true" />
                  <span>{{ connection.appLabel }}</span>
                </button>
              </td>
              <td class="numeric" :title="connection.target">
                {{ connection.target }}
              </td>
              <td :title="connection.stateLabel">
                <span
                  class="state-dot"
                  :class="{ active: connection.state === 'Established' }"
                />
                {{
                  connection.state === "Established" && connection.startedAt
                    ? formatClock(connection.startedAt)
                    : connection.stateLabel
                }}
              </td>
              <td class="unavailable" title="当前连接快照未提供实际出口">
                未观测
              </td>
              <td class="number-cell unavailable">—</td>
              <td class="number-cell unavailable">—</td>
            </tr>
            <tr v-if="!filteredConnections.length">
              <td colspan="6" class="empty-cell">{{ emptyMessage }}</td>
            </tr>
          </tbody>
        </table>
      </div>
    </section>

    <div
      class="pane-divider"
      role="separator"
      tabindex="0"
      aria-label="调整连接表和下方窗格高度"
      aria-orientation="horizontal"
      :aria-valuemin="28"
      :aria-valuemax="78"
      :aria-valuenow="split"
      @pointerdown="startResize"
      @pointermove="resize"
      @pointerup="dragging = false"
      @lostpointercapture="dragging = false"
      @keydown.up.prevent="setSplit(split - 4)"
      @keydown.down.prevent="setSplit(split + 4)"
    />

    <section
      class="event-pane"
      :style="{ flexGrow: 100 - split }"
      aria-label="日志、流量与统计"
    >
      <header class="event-toolbar">
        <div class="event-tabs" aria-label="切换下方窗格">
          <button
            v-for="tab in tabs"
            :key="tab.id"
            type="button"
            :class="{ current: activeTab === tab.id }"
            :aria-pressed="activeTab === tab.id"
            @click="activeTab = tab.id"
          >
            <component :is="tab.icon" :size="14" aria-hidden="true" />
            {{ tab.label }}
          </button>
        </div>
        <div v-if="activeTab === 'log'" class="event-actions">
          <label><input v-model="followLog" type="checkbox" />跟随</label>
          <button
            type="button"
            :disabled="!visibleLogs.length"
            @click="logs = []"
          >
            清空
          </button>
        </div>
      </header>
      <div v-if="activeTab === 'log'" ref="logView" class="log-scroll">
        <p v-if="!visibleLogs.length" class="empty-log">暂无连接快照事件</p>
        <div v-for="entry in visibleLogs" :key="entry.id" class="log-entry">
          <time>{{ entry.time }}</time>
          <span :class="`log-${entry.type}`">{{ entry.label }}</span>
          <span class="log-message">{{ entry.message }}</span>
        </div>
      </div>
      <div
        v-else-if="activeTab === 'traffic'"
        class="measurements traffic-measurements"
      >
        <div class="measure-head">
          <div class="measure-title">
            <span>网卡流量</span>
            <small>含虚拟网卡</small>
          </div>
          <div class="measure-values">
            <span class="measure-in">
              <i aria-hidden="true" />下载
              <span>{{ formatRate(lastRate?.received) }}</span>
            </span>
            <span class="measure-out">
              <i aria-hidden="true" />上传
              <span>{{ formatRate(lastRate?.sent) }}</span>
            </span>
          </div>
        </div>
        <figure
          v-if="rates.length"
          class="rate-graph"
          aria-label="最近网卡流量采样"
        >
          <div class="rate-axis" aria-hidden="true">
            <span>{{ formatRate(maxRate) }}</span>
            <span>{{ formatRate(maxRate / 2) }}</span>
            <span>0 B/s</span>
          </div>
          <div
            class="rate-plot"
            :style="{
              gridTemplateColumns: `repeat(${rates.length}, minmax(0, 1fr))`
            }"
          >
            <div
              v-for="sample in rates"
              :key="sample.time"
              class="rate-column"
              :title="`${formatClock(sample.time)}  下载 ${formatRate(sample.received)}  上传 ${formatRate(sample.sent)}`"
            >
              <i
                class="rate-in"
                :style="{ height: `${(sample.received / maxRate) * 100}%` }"
              />
              <i
                class="rate-out"
                :style="{ height: `${(sample.sent / maxRate) * 100}%` }"
              />
            </div>
          </div>
          <figcaption class="rate-times">
            <span v-if="rates.length > 1">{{
              formatClock(rates[0].time)
            }}</span>
            <span>{{ formatClock(rates.at(-1).time) }}</span>
          </figcaption>
        </figure>
        <div v-else class="rate-empty">
          {{
            initialized && !adapters?.length
              ? "未读取到网卡统计"
              : "等待网卡流量采样"
          }}
        </div>
      </div>
      <div v-else class="measurements">
        <dl class="traffic-summary">
          <div>
            <dt>当前 TCP 记录</dt>
            <dd>{{ scopeReady ? scopedConnections.length : "—" }}</dd>
          </div>
          <div>
            <dt>已建立</dt>
            <dd>{{ scopeReady ? activeCount : "—" }}</dd>
          </div>
          <div>
            <dt>网卡累计发送</dt>
            <dd>{{ adapterSent }}</dd>
          </div>
          <div>
            <dt>网卡累计接收</dt>
            <dd>{{ adapterReceived }}</dd>
          </div>
        </dl>
      </div>
    </section>

    <footer class="traffic-status">
      <span
        class="status-title"
        :class="{ 'status-error': error }"
        :title="error"
      >
        <i
          class="state-dot"
          :class="{ active: initialized && !paused && !error }"
        />
        {{
          error
            ? "刷新失败"
            : paused
              ? "已暂停刷新"
              : initialized
                ? "本机 TCP 快照"
                : "等待读取"
        }}
      </span>
      <span v-if="lastRead">更新 {{ formatClock(lastRead) }}</span>
      <span class="status-right">
        {{ scopeReady ? activeCount : "—" }} 条已建立
      </span>
      <template v-if="activeTab !== 'traffic'">
        <span>↓ {{ formatRate(lastRate?.received) }}</span>
        <span>↑ {{ formatRate(lastRate?.sent) }}</span>
      </template>
      <span
        class="service-status"
        title="当前可观测连接与网卡流量，应用分流需要 Windows 后台服务。"
      >
        仅观测
      </span>
    </footer>

    <TrafficSettings
      v-if="settingsMode"
      :mode="settingsMode"
      @close="settingsMode = ''"
    />
    <ElDialog
      v-model="detailsOpen"
      title="连接详情"
      width="460px"
      append-to-body
    >
      <dl v-if="detail" class="connection-details">
        <div>
          <dt>应用程序</dt>
          <dd>{{ detail.appLabel }}</dd>
        </div>
        <div>
          <dt>PID</dt>
          <dd>{{ detail.pid || "未知" }}</dd>
        </div>
        <div>
          <dt>本地端点</dt>
          <dd>{{ endpoint(detail.localAddress, detail.localPort) }}</dd>
        </div>
        <div>
          <dt>远端</dt>
          <dd>{{ detail.target }}</dd>
        </div>
        <div>
          <dt>连接状态</dt>
          <dd>{{ detail.stateLabel }}</dd>
        </div>
        <div>
          <dt>连接时间</dt>
          <dd>
            {{
              detail.startedAt
                ? new Date(detail.startedAt).toLocaleString()
                : "未知"
            }}
          </dd>
        </div>
        <div>
          <dt>请求详情</dt>
          <dd>需接入请求采集服务</dd>
        </div>
      </dl>
    </ElDialog>
  </section>
</template>

<script setup>
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue"
import { ElDialog } from "element-plus"
import "element-plus/es/components/dialog/style/css"
import {
  Activity,
  AppWindow,
  ChartNoAxesColumn,
  ListTree,
  Network,
  Pause,
  Play,
  RefreshCw,
  ScrollText,
  Search,
  Server
} from "lucide-vue-next"
import { trafficMonitorApi } from "@/api/modules/traffic-monitor"
import TrafficSettings from "./TrafficSettings.vue"

const tabs = [
  { id: "log", label: "日志", icon: ScrollText },
  { id: "traffic", label: "流量", icon: Activity },
  { id: "stats", label: "统计", icon: ChartNoAxesColumn }
]
const stateLabels = {
  Established: "已建立",
  SynSent: "正在连接",
  SynReceived: "正在连接",
  FinWait1: "正在关闭",
  FinWait2: "正在关闭",
  CloseWait: "等待关闭",
  Closing: "正在关闭",
  LastAck: "等待确认",
  TimeWait: "关闭等待",
  Closed: "已关闭",
  DeleteTcb: "已关闭"
}
const workspace = ref(null)
const logView = ref(null)
const split = ref(60)
const connectionScope = ref("installed")
const installedApps = ref(null)
const catalogError = ref(false)
const appIcons = ref(new Map())
const query = ref("")
const activeTab = ref("log")
const selectedId = ref("")
const detailsOpen = ref(false)
const detail = ref(null)
const settingsMode = ref("")
const paused = ref(false)
const loading = ref(false)
const initialized = ref(false)
const followLog = ref(true)
const error = ref("")
const connections = ref([])
const logs = ref([])
const rates = ref([])
const adapters = ref(null)
const lastRead = ref(0)
let logId = 0
let timer
let disposed = false
let dragging = false
let resizeStart = 0
let initialSplit = 0
let loadingCatalog = false
let loadingIcons = false

const scopedConnections = computed(() =>
  connections.value.filter(inConnectionScope)
)
const visibleLogs = computed(() =>
  logs.value.filter(
    (entry) => !entry.connection || inConnectionScope(entry.connection)
  )
)
const scopeReady = computed(
  () =>
    initialized.value &&
    (connectionScope.value === "all" || Boolean(installedApps.value))
)
const filteredConnections = computed(() => {
  const search = query.value.toLowerCase()
  return scopedConnections.value.filter((item) =>
    `${item.appLabel} ${item.target} ${item.pid || ""}`
      .toLowerCase()
      .includes(search)
  )
})
const activeCount = computed(
  () =>
    scopedConnections.value.filter((item) => item.state === "Established")
      .length
)
const lastRate = computed(() => {
  const sample = rates.value.at(-1)
  return sample?.time === lastRead.value ? sample : null
})
const maxRate = computed(() => {
  const peak = Math.max(
    2,
    ...rates.value.flatMap((item) => [item.sent, item.received])
  )
  const step = 10 ** Math.floor(Math.log10(peak)) / 2
  return Math.ceil(peak / step) * step
})
const adapterSent = computed(() =>
  formatBytes(adapters.value?.reduce((sum, item) => sum + item.sent, 0))
)
const adapterReceived = computed(() =>
  formatBytes(adapters.value?.reduce((sum, item) => sum + item.received, 0))
)
const emptyMessage = computed(() => {
  if (!initialized.value) return error.value || "正在读取本机连接…"
  if (connectionScope.value === "installed" && !installedApps.value) {
    return catalogError.value
      ? "无法读取已安装应用，请刷新重试"
      : "正在识别已安装应用…"
  }
  if (!query.value && connectionScope.value === "installed")
    return "暂无已安装应用的 TCP 连接"
  return query.value ? "没有匹配的连接" : "当前没有 TCP 连接"
})

function executableKey(path) {
  return (path || "")
    .replace(/^\\\\\?\\/, "")
    .replaceAll("/", "\\")
    .toLowerCase()
}

function inConnectionScope(connection) {
  if (connectionScope.value === "all") return true
  const catalog = installedApps.value
  return Boolean(
    connection.desktopProcess &&
    connection.appKey &&
    catalog &&
    (catalog.executables.has(connection.appKey) ||
      catalog.directories.some((directory) =>
        connection.appKey.startsWith(directory)
      ))
  )
}

async function loadInstalledApps() {
  if (loadingCatalog || disposed) return
  loadingCatalog = true
  catalogError.value = false
  try {
    const catalog = await trafficMonitorApi.installedApps()
    if (disposed) return
    installedApps.value = {
      executables: new Set(catalog.executables.map(executableKey)),
      directories: catalog.directories.map((path) => `${executableKey(path)}\\`)
    }
  } catch {
    if (!disposed) catalogError.value = true
  } finally {
    loadingCatalog = false
  }
}

async function loadVisibleIcons(rows) {
  if (loadingIcons || disposed) return
  const apps = new Map()
  for (const item of rows) {
    if (item.appKey && item.pid > 0 && !appIcons.value.has(item.appKey))
      apps.set(item.appKey, item.pid)
    if (apps.size === 48) break
  }
  if (!apps.size) return
  loadingIcons = true
  try {
    // 同一程序的多条连接共享一次图标读取，图标只在当前页面缓存。
    const { icons } = await trafficMonitorApi.appIcons({
      pids: [...new Set(apps.values())]
    })
    if (disposed) return
    for (const { path, png } of icons) {
      const key = executableKey(path)
      if (apps.has(key))
        appIcons.value.set(key, png ? `data:image/png;base64,${png}` : "")
    }
  } catch {
    // 进程图标不可读时使用默认图标，连接列表仍可使用。
  } finally {
    loadingIcons = false
  }
}

function refreshFromToolbar() {
  void loadInstalledApps()
  void refresh()
}

function endpoint(address, port) {
  return `${address.includes(":") ? `[${address}]` : address}:${port}`
}

function formatClock(time) {
  return new Date(time).toLocaleTimeString("zh-CN", { hour12: false })
}

function formatBytes(bytes) {
  if (bytes == null) return "—"
  if (bytes < 1024) return `${Math.round(bytes)} B`
  if (bytes < 1024 ** 2) return `${(bytes / 1024).toFixed(1)} KB`
  if (bytes < 1024 ** 3) return `${(bytes / 1024 ** 2).toFixed(1)} MB`
  return `${(bytes / 1024 ** 3).toFixed(1)} GB`
}

function formatRate(bytes) {
  return bytes == null ? "—" : `${formatBytes(bytes)}/s`
}

function logEntry(time, type, label, message, connection) {
  return {
    id: ++logId,
    time: formatClock(time),
    type,
    label,
    message,
    connection
  }
}

function updateTraffic(nextAdapters, time) {
  if (adapters.value?.length && nextAdapters?.length && lastRead.value) {
    // 只比较两轮中都有稳定递增计数的网卡。
    const previous = new Map(adapters.value.map((item) => [item.name, item]))
    const comparable = nextAdapters.filter((item) => {
      const old = previous.get(item.name)
      return old && item.sent >= old.sent && item.received >= old.received
    })
    const seconds = (time - lastRead.value) / 1000
    if (comparable.length && seconds > 0) {
      const sent = comparable.reduce(
        (sum, item) => sum + item.sent - previous.get(item.name).sent,
        0
      )
      const received = comparable.reduce(
        (sum, item) => sum + item.received - previous.get(item.name).received,
        0
      )
      rates.value = [
        ...rates.value.slice(-59),
        { time, sent: sent / seconds, received: received / seconds }
      ]
    }
  }
  adapters.value = nextAdapters
}

async function refresh() {
  if (loading.value || disposed) return
  loading.value = true
  try {
    const snapshot = await trafficMonitorApi.snapshot()
    if (disposed) return
    const time = Date.now()
    const next = snapshot.connections
      .map((row) => {
        const target = endpoint(row.remoteAddress, row.remotePort)
        return {
          ...row,
          appKey: executableKey(row.appPath),
          id: JSON.stringify([
            row.pid,
            row.localAddress,
            row.localPort,
            target,
            row.startedAt
          ]),
          target,
          appLabel:
            row.application || (row.pid ? `PID ${row.pid}` : "未知应用"),
          stateLabel: stateLabels[row.state] || row.state
        }
      })
      .sort(
        (a, b) =>
          (b.startedAt || 0) - (a.startedAt || 0) ||
          a.appLabel.localeCompare(b.appLabel)
      )
    const entries = []
    if (!initialized.value || error.value) {
      entries.push(logEntry(time, "info", "快照", "已更新 TCP 连接列表"))
    } else {
      const previous = new Set(connections.value.map((item) => item.id))
      const current = new Set(next.map((item) => item.id))
      for (const item of next) {
        if (!previous.has(item.id))
          entries.push(
            logEntry(
              time,
              "open",
              "发现",
              `${item.appLabel} → ${item.target}`,
              item
            )
          )
      }
      for (const item of connections.value) {
        if (!current.has(item.id))
          entries.push(
            logEntry(
              time,
              "end",
              "移出快照",
              `${item.appLabel} → ${item.target}`,
              item
            )
          )
      }
    }
    if (entries.length) logs.value = [...logs.value, ...entries].slice(-400)
    updateTraffic(snapshot.adapters, time)
    connections.value = next
    lastRead.value = time
    initialized.value = true
    error.value = ""
  } catch (reason) {
    if (disposed) return
    const message = String(reason?.message || reason)
    if (error.value !== message) {
      logs.value = [
        ...logs.value.slice(-399),
        logEntry(Date.now(), "error", "读取失败", message)
      ]
    }
    error.value = message
  } finally {
    loading.value = false
  }
}

function openSettings(mode) {
  settingsMode.value = mode
}

function showDetails(connection) {
  selectedId.value = connection.id
  detail.value = connection
  detailsOpen.value = true
}

function setSplit(value) {
  split.value = Math.max(28, Math.min(78, Math.round(value)))
}

function startResize(event) {
  if (event.button !== 0) return
  dragging = true
  resizeStart = event.clientY
  initialSplit = split.value
  event.currentTarget.setPointerCapture(event.pointerId)
}

function resize(event) {
  if (dragging && workspace.value?.clientHeight) {
    setSplit(
      initialSplit +
        ((event.clientY - resizeStart) / workspace.value.clientHeight) * 100
    )
  }
}

watch([visibleLogs, followLog, activeTab], async () => {
  if (!followLog.value || activeTab.value !== "log") return
  await nextTick()
  if (logView.value) logView.value.scrollTop = logView.value.scrollHeight
})

watch(filteredConnections, (rows) => void loadVisibleIcons(rows))

watch(paused, (value) => {
  if (!value) void refresh()
})

onMounted(() => {
  refreshFromToolbar()
  // 使用同一个循环刷新窗口，避免快照查询重叠。
  timer = window.setInterval(() => {
    if (!paused.value && !document.hidden) void refresh()
  }, 5000)
})

onBeforeUnmount(() => {
  disposed = true
  window.clearInterval(timer)
})
</script>

<style scoped lang="less">
.traffic-workspace {
  --traffic-toolbar: var(--color-panel-soft);
  --traffic-caption: var(--color-accent-soft);
  --traffic-line: var(--color-line-strong);
  display: flex;
  min-height: 0;
  flex: 1;
  flex-direction: column;
  margin: 0 1px 2px;
  overflow: hidden;
  border: 1px solid var(--traffic-line);
  background: var(--color-panel);
  color: var(--color-text);
  font:
    12px/1.4 "Segoe UI",
    "Microsoft YaHei UI",
    sans-serif;

  .traffic-toolbar,
  .tool-group,
  .pane-caption,
  .event-toolbar,
  .event-tabs,
  .event-actions,
  .traffic-status,
  .connection-search {
    display: flex;
    align-items: center;
  }

  .traffic-toolbar {
    min-height: 37px;
    flex: 0 0 auto;
    flex-wrap: wrap;
    gap: 5px 9px;
    padding: 3px 8px;
    border-bottom: 1px solid var(--traffic-line);
    background: var(--traffic-toolbar);

    .connection-scope {
      height: 26px;
      padding: 0 5px;
      border: 1px solid var(--traffic-line);
      border-radius: 2px;
      background: var(--color-panel);
      color: var(--color-text);
      font: inherit;
    }

    .tool-group {
      gap: 2px;
      padding-right: 9px;
      border-right: 1px solid var(--color-line);

      button {
        display: inline-flex;
        min-height: 26px;
        align-items: center;
        gap: 5px;
        padding: 2px 7px;
        color: var(--color-text);
      }

      button[aria-pressed="true"] {
        border-color: var(--traffic-line);
        background: var(--color-primary-soft);
      }
    }

    .connection-search {
      min-width: 145px;
      gap: 5px;
      margin-left: auto;
      padding: 0 7px;
      border: 1px solid var(--color-line);
      background: var(--color-panel);
      color: var(--color-text-muted);

      input {
        width: min(20vw, 210px);
        min-width: 105px;
        height: 25px;
        border: 0;
        background: transparent;
        color: var(--color-text);
        font: inherit;
      }

      &:focus-within {
        border-color: var(--color-primary);
      }
    }
  }

  button {
    border: 1px solid transparent;
    border-radius: 2px;
    background: transparent;
    color: inherit;
    font: inherit;
    cursor: pointer;

    &:hover:not(:disabled),
    &:focus-visible {
      border-color: var(--traffic-line);
      background: var(--color-primary-soft);
    }

    &:disabled {
      opacity: 0.45;
      cursor: default;
    }
  }

  .connection-pane,
  .event-pane {
    display: flex;
    min-height: 0;
    flex-basis: 0;
    flex-direction: column;
    overflow: hidden;
  }

  .connection-pane {
    .pane-caption {
      min-height: 24px;
      flex: 0 0 auto;
      gap: 6px;
      padding: 0 9px;
      border-bottom: 1px solid var(--traffic-line);
      background: var(--traffic-caption);

      .pane-count {
        margin-left: auto;
        color: var(--color-text-muted);
      }
    }

    .table-scroll {
      flex: 1;
      overflow: auto;

      .connection-table {
        width: 100%;
        min-width: 630px;
        table-layout: fixed;
        border-collapse: separate;
        border-spacing: 0;

        .application-col {
          width: 21%;
        }
        .target-col {
          width: 25%;
        }
        .status-col {
          width: 15%;
        }
        .route-col {
          width: 21%;
        }
        .bytes-col {
          width: 9%;
        }

        th,
        td {
          height: 23px;
          padding: 0 8px;
          overflow: hidden;
          text-align: left;
          text-overflow: ellipsis;
          white-space: nowrap;
        }

        th {
          position: sticky;
          z-index: 1;
          top: 0;
          border-right: 1px solid var(--color-line);
          border-bottom: 1px solid var(--traffic-line);
          background: var(--traffic-toolbar);
        }

        tr:hover td,
        .selected td {
          background: var(--color-primary-soft);
        }

        .selected td:first-child {
          box-shadow: inset 2px 0 var(--color-primary);
        }

        .connection-app {
          display: inline-flex;
          max-width: 100%;
          align-items: center;
          gap: 5px;
          padding: 0;
          text-align: left;

          svg,
          img {
            flex: none;
          }
          svg {
            color: var(--color-primary);
          }
          img {
            width: 16px;
            height: 16px;
            object-fit: contain;
          }
          span {
            overflow: hidden;
            text-overflow: ellipsis;
          }
        }

        .number-cell {
          text-align: right;
        }
        .numeric,
        .number-cell {
          font-variant-numeric: tabular-nums;
        }
        .unavailable {
          color: var(--color-text-muted);
        }
        .empty-cell {
          height: 58px;
          color: var(--color-text-muted);
        }
      }
    }
  }

  .state-dot {
    display: inline-block;
    width: 6px;
    height: 6px;
    flex: none;
    margin-right: 3px;
    border-radius: 50%;
    background: var(--color-text-soft);

    &.active {
      background: var(--color-success);
    }
  }

  .pane-divider {
    height: 6px;
    flex: 0 0 6px;
    border-top: 1px solid var(--traffic-line);
    border-bottom: 1px solid var(--traffic-line);
    background: var(--traffic-toolbar);
    cursor: row-resize;
    touch-action: none;

    &:hover,
    &:focus-visible {
      background: var(--color-primary-soft);
    }
  }

  .event-pane {
    .event-toolbar {
      height: 29px;
      flex: 0 0 29px;
      justify-content: space-between;
      padding: 0 8px 0 3px;
      border-bottom: 1px solid var(--traffic-line);
      background: var(--traffic-toolbar);

      .event-tabs {
        align-self: stretch;
        gap: 2px;

        button {
          display: inline-flex;
          align-items: center;
          gap: 5px;
          padding: 0 10px;
          border-bottom: 2px solid transparent;
        }

        .current {
          border-bottom-color: var(--color-primary);
          background: var(--color-panel);
        }
      }

      .event-actions {
        gap: 10px;
        color: var(--color-text-muted);

        label {
          display: flex;
          align-items: center;
          gap: 4px;
          cursor: pointer;
        }
        input {
          accent-color: var(--color-primary-solid);
        }
      }
    }

    .log-scroll,
    .measurements {
      flex: 1;
      overflow: auto;
      padding: 5px 9px;
    }

    .log-scroll {
      .log-entry {
        display: grid;
        grid-template-columns: 66px 69px minmax(0, 1fr);
        min-height: 21px;
        align-items: baseline;
        font-variant-numeric: tabular-nums;

        time,
        .log-info,
        .log-end {
          color: var(--color-text-muted);
        }
        .log-open {
          color: var(--color-success);
        }
        .log-error {
          color: var(--color-danger);
        }
        .log-message {
          overflow: hidden;
          text-overflow: ellipsis;
          white-space: nowrap;
        }
      }
    }

    .empty-log {
      margin: 4px 0;
      color: var(--color-text-muted);
    }
    .traffic-measurements {
      display: flex;
      flex-direction: column;
      gap: 8px;
      padding: 8px 12px 7px;

      .measure-head {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        justify-content: space-between;
        gap: 4px 16px;
        padding: 0 0 7px;
        border-bottom: 1px solid var(--color-line);

        .measure-title,
        .measure-values {
          display: flex;
          flex-wrap: wrap;
          align-items: center;
          gap: 3px 10px;
        }

        .measure-title {
          font-size: 13px;

          small {
            color: var(--color-text-muted);
            font-size: 11px;
          }
        }

        .measure-values {
          gap: 3px 16px;
          color: var(--color-text-muted);
          font-variant-numeric: tabular-nums;

          .measure-in,
          .measure-out {
            display: inline-flex;
            align-items: center;
            gap: 5px;

            i {
              width: 7px;
              height: 7px;
              border-radius: 1px;
            }

            span {
              color: var(--color-text);
            }
          }

          .measure-in i {
            background: var(--color-primary-solid);
          }
          .measure-out i {
            background: var(--color-success);
          }
        }
      }

      .rate-graph {
        display: grid;
        flex: 1;
        grid-template-columns: minmax(58px, max-content) minmax(0, 1fr);
        grid-template-rows: minmax(64px, 1fr) auto;
        gap: 4px 8px;
        margin: 0;
        color: var(--color-text-muted);
        font-variant-numeric: tabular-nums;

        .rate-axis {
          display: flex;
          flex-direction: column;
          justify-content: space-between;
          text-align: right;
          font-size: 11px;
        }

        .rate-plot {
          display: grid;
          min-width: 0;
          border-bottom: 1px solid var(--traffic-line);
          border-left: 1px solid var(--color-line);
          background-image: linear-gradient(
            var(--color-line) 1px,
            transparent 1px
          );
          background-size: 100% 50%;

          .rate-column {
            display: flex;
            min-width: 0;
            align-items: end;
            justify-content: center;

            &:hover {
              background: var(--color-primary-soft);
            }

            i {
              width: 42%;
              max-width: 22px;
              border-radius: 2px 2px 0 0;
            }

            .rate-in {
              background: var(--color-primary-solid);
            }
            .rate-out {
              background: var(--color-success);
            }
          }
        }

        .rate-times {
          display: flex;
          grid-column: 2;
          font-size: 11px;

          span:last-child {
            margin-left: auto;
          }
        }
      }

      .rate-empty {
        display: grid;
        min-height: 64px;
        flex: 1;
        place-items: center;
        color: var(--color-text-muted);
      }
    }

    .measurements {
      .traffic-summary {
        margin: 0;

        div {
          display: grid;
          grid-template-columns: 150px 1fr;
          padding: 5px 0;
          border-bottom: 1px solid var(--color-line);

          dt {
            color: var(--color-text-muted);
          }
          dd {
            margin: 0;
            font-variant-numeric: tabular-nums;
          }
        }
      }
    }
  }

  .traffic-status {
    min-height: 25px;
    flex: 0 0 auto;
    flex-wrap: wrap;
    gap: 2px 12px;
    padding: 2px 8px;
    border-top: 1px solid var(--traffic-line);
    background: var(--traffic-toolbar);
    color: var(--color-text-muted);
    font-variant-numeric: tabular-nums;

    .status-title {
      display: inline-flex;
      align-items: center;
      gap: 3px;
    }
    .status-error {
      color: var(--color-danger);
    }
    .status-right {
      margin-left: auto;
    }
    .service-status {
      padding-left: 9px;
      border-left: 1px solid var(--color-line);
    }
  }
}

.connection-details {
  margin: 0;
  div {
    display: grid;
    grid-template-columns: 90px minmax(0, 1fr);
    gap: 10px;
    padding: 7px 0;
    border-bottom: 1px solid var(--color-line);

    dt {
      color: var(--color-text-muted);
    }
    dd {
      margin: 0;
      overflow-wrap: anywhere;
    }
  }
}
</style>
