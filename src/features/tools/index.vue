<template>
  <section :class="['tools-view', `tools-view--${themeMode}`]">
    <PluginWorkspace
      v-if="!activeTool && pluginViewMode"
      :mode="pluginViewMode"
      :installed="pluginRegistry.installed"
      :config="pluginRegistry.config"
      @back="pluginViewMode = ''"
      @switch-mode="pluginViewMode = $event"
      @changed="applyPluginRegistry"
      @open-plugin="openTool"
      @import-zip="importPluginZip"
    />

    <section v-else-if="!activeTool" class="tools-view-list-page">
      <header class="tools-view-list-head">
        <h1 class="tools-view-title">工具中心</h1>
        <div class="tools-view-plugin-actions">
          <button
            class="tools-view-plugin-btn"
            type="button"
            @click="pluginViewMode = 'catalog'"
          >
            <Store :size="15" aria-hidden="true" />
            <span>插件仓库</span>
          </button>
          <button
            class="tools-view-plugin-btn"
            type="button"
            @click="pluginViewMode = 'manage'"
          >
            <SlidersHorizontal :size="15" aria-hidden="true" />
            <span>管理插件</span>
            <span
              v-if="pluginRegistry.installed.length"
              class="tools-view-plugin-badge"
            >
              {{ pluginRegistry.installed.length }}
            </span>
          </button>
          <button
            class="tools-view-plugin-btn"
            type="button"
            :disabled="importingPlugin"
            @click="importPluginZip"
          >
            <FolderArchive :size="15" aria-hidden="true" />
            <span>导入插件</span>
          </button>
        </div>
      </header>

      <div class="tools-view-list">
        <button
          v-for="tool in toolItems"
          :key="tool.id"
          class="tools-view-tool"
          :class="`tools-view-tool--${tool.theme}`"
          type="button"
          @click="openTool(tool.id)"
        >
          <span class="tools-view-tool-icon">
            <img
              v-if="tool.iconUrl"
              :src="tool.iconUrl"
              alt=""
              width="28"
              height="28"
            />
            <component v-else :is="tool.icon" :size="24" :stroke-width="2.1" />
          </span>
          <span class="tools-view-tool-main">
            <span class="tools-view-tool-head">
              <span data-emphasis class="tools-view-tool-name">{{
                tool.label
              }}</span>
              <span class="tools-view-tool-meta">{{ tool.meta }}</span>
            </span>
            <span class="tools-view-tool-desc">{{ tool.summary }}</span>
          </span>
        </button>
      </div>
    </section>

    <section
      v-else
      class="tools-view-detail-page"
      :class="{
        'tools-view-mcp': activeTool === 'web-mcp',
        'tools-view-simo': activeTool === 'browser-guide',
        'tools-view-zhishu': activeTool === 'zhishu'
      }"
    >
      <header class="tools-view-detail-head">
        <nav class="tools-view-detail-nav" aria-label="工具导航">
          <template v-if="!standalone">
            <button class="tools-view-back" type="button" @click="closeTool">
              <ArrowLeft :size="15" aria-hidden="true" />
              <span>工具列表</span>
            </button>
            <span class="tools-view-header-divider" aria-hidden="true" />
          </template>
          <span
            data-emphasis
            class="tools-view-detail-name"
            aria-current="page"
          >
            {{ activeToolMeta?.label || "工具" }}
          </span>
        </nav>
        <div v-if="activeTool === 'git'" class="tools-view-git-status">
          <template v-for="(item, index) in gitToolStatus" :key="item.label">
            <div class="tools-view-git-status-item">
              <div class="tools-view-git-status-item-head">
                <component
                  :is="getGitStatusIcon(item.label)"
                  :size="14"
                  class="tools-view-git-status-icon"
                />
                <span class="tools-view-git-status-label">{{
                  item.label
                }}</span>
              </div>
              <span data-emphasis class="tools-view-git-status-value">{{
                item.value
              }}</span>
            </div>
            <div
              v-if="index < gitToolStatus.length - 1"
              class="tools-view-git-status-divider"
            />
          </template>
        </div>
        <div
          v-if="activeTool === 'port-monitor'"
          class="port-monitor-header-actions"
        >
          <label class="port-auto-refresh-toggle">
            <input
              v-model="portAutoRefresh"
              type="checkbox"
              class="port-toggle-input"
            />
            <span class="port-toggle-slider" />
            <span class="port-toggle-text">自动刷新</span>
          </label>
          <button
            class="tools-view-icon-btn tools-view-icon-btn--square"
            type="button"
            title="刷新端口列表"
            aria-label="刷新端口列表"
            :disabled="portMonitorRef?.loading || portMonitorRef?.terminating"
            @click="portMonitorRef?.loadPorts?.()"
          >
            <RefreshCw
              :size="16"
              :class="{ spinning: portMonitorRef?.loading }"
            />
          </button>
        </div>
        <div
          v-if="activeTool === 'image-workbench'"
          class="image-workbench-header-actions"
        >
          <div
            class="image-generation-modes"
            role="group"
            aria-label="生图调用模式"
          >
            <button
              v-for="mode in imageGenerationModes"
              :key="mode.value"
              class="image-generation-mode"
              :class="{ active: imageGenerationMode === mode.value }"
              type="button"
              :aria-pressed="imageGenerationMode === mode.value"
              @click="imageGenerationMode = mode.value"
            >
              {{ mode.label }}
            </button>
          </div>
          <button
            class="tools-view-icon-btn"
            type="button"
            title="刷新工作台"
            aria-label="刷新工作台"
            :disabled="
              imageWorkbenchRef?.refreshing || imageWorkbenchRef?.loadingTasks
            "
            @click="imageWorkbenchRef?.refreshAll?.()"
          >
            <RefreshCw
              :size="16"
              :class="{
                spinning:
                  imageWorkbenchRef?.refreshing ||
                  imageWorkbenchRef?.loadingTasks
              }"
            />
          </button>
        </div>
        <div
          v-if="activeTool === 'multi-protocol-gateway'"
          class="tools-view-gateway-actions"
        >
          <span
            class="tools-view-gateway-status-pill"
            :class="{ active: isGatewayActive }"
          >
            <span class="status-dot"></span>
            {{ isGatewayActive ? "服务运行中" : "服务未开启" }}
          </span>
          <button
            class="tools-view-icon-btn"
            type="button"
            title="刷新网关状态"
            aria-label="刷新网关状态"
            :disabled="gatewayRef?.busy || isGatewayLoading"
            @click="refreshGateway"
          >
            <RefreshCw :size="15" :class="{ spinning: isGatewayLoading }" />
          </button>
        </div>
        <div
          v-if="activeTool === 'browser-guide'"
          class="tools-view-simo-actions"
        >
          <button
            class="tools-view-icon-btn tools-view-icon-btn--square"
            type="button"
            title="刷新配置与会话"
            aria-label="刷新配置与会话"
            :disabled="
              browserStatus.refreshing || Boolean(browserStatus.working)
            "
            @click="browserGuideRef?.refreshAll()"
          >
            <RefreshCw
              :size="16"
              :class="{ spinning: browserStatus.refreshing }"
            />
          </button>
          <button
            v-if="browserStatus.available"
            class="simo-service-button"
            :class="{ start: !browserStatus.enabled }"
            type="button"
            :disabled="!browserStatus.loaded || Boolean(browserStatus.working)"
            @click="browserGuideRef?.toggleService()"
          >
            <LoaderCircle
              v-if="browserStatus.working === 'service'"
              :size="14"
              class="spinning"
              aria-hidden="true"
            />
            <Square
              v-else-if="browserStatus.enabled"
              :size="12"
              aria-hidden="true"
            />
            <Play v-else :size="13" aria-hidden="true" />
            {{ browserStatus.enabled ? "停止服务" : "启动服务" }}
          </button>
        </div>
        <template v-if="activeTool === 'quick-notes'">
          <button
            class="tools-view-theme"
            type="button"
            title="搜索便签"
            aria-label="搜索便签"
            @click="notesRef?.focusSearch()"
          >
            <Search :size="17" aria-hidden="true" />
          </button>
          <button
            class="tools-view-theme"
            type="button"
            title="便签筛选"
            aria-label="便签筛选"
            @click="notesRef?.toggleFilters()"
          >
            <ListFilter :size="17" aria-hidden="true" />
          </button>
          <button
            class="tools-view-theme"
            type="button"
            title="刷新便签"
            aria-label="刷新便签"
            @click="notesRef?.refresh()"
          >
            <RefreshCw :size="17" aria-hidden="true" />
          </button>
          <button
            class="tools-view-theme"
            type="button"
            title="管理便签目录"
            aria-label="管理便签目录"
            @click="notesRef?.openOrganizer()"
          >
            <MoreHorizontal :size="17" aria-hidden="true" />
          </button>
        </template>
        <button
          v-if="activePlugin"
          class="tools-view-icon-btn tools-view-icon-btn--square"
          type="button"
          title="重新加载插件"
          aria-label="重新加载插件"
          @click="pluginHostRef?.reload?.()"
        >
          <RefreshCw :size="16" />
        </button>
        <button
          v-if="activeTool === 'web-mcp'"
          class="tools-view-theme tools-view-mcp-manual"
          type="button"
          aria-haspopup="dialog"
          @click="webMcpGuide.open()"
        >
          <BookOpen :size="16" aria-hidden="true" />
          使用手册
        </button>
        <button
          v-if="standalone"
          class="tools-view-open-main"
          type="button"
          @click="$emit('show-main', activeTool)"
        >
          <PanelsTopLeft :size="15" />
          打开主面板
        </button>
        <button
          v-if="activeTool === 'input-share'"
          class="tools-view-theme"
          type="button"
          title="刷新设备状态"
          aria-label="刷新设备状态"
          @click="inputShareRef?.refresh()"
        >
          <RefreshCw :size="17" aria-hidden="true" />
        </button>
        <button
          v-else-if="activeTool !== 'git'"
          class="tools-view-theme"
          type="button"
          :title="themeMode === 'dark' ? '切换为亮色模式' : '切换为暗色模式'"
          :aria-label="
            themeMode === 'dark' ? '切换为亮色模式' : '切换为暗色模式'
          "
          @click="$emit('toggle-theme')"
        >
          <Sun v-if="themeMode === 'dark'" :size="17" :stroke-width="1.9" />
          <Moon v-else :size="17" :stroke-width="1.9" />
        </button>
      </header>

      <PluginHost
        v-if="activePlugin"
        ref="pluginHostRef"
        :plugin="activePlugin"
        :theme-mode="themeMode"
      />
      <GitToolView
        v-else-if="activeTool === 'git'"
        :repos="repos"
        @add-repo="$emit('add-repo')"
        @status-change="gitToolStatus = $event"
      />
      <LanShareView v-else-if="activeTool === 'lan-share'" />
      <InputShare
        v-else-if="activeTool === 'input-share'"
        ref="inputShareRef"
      />
      <QuickNotes
        v-else-if="activeTool === 'quick-notes'"
        ref="notesRef"
        :providers="providers"
        :codex-accounts="codexAccounts"
        :runtime-models="runtimeModels"
        :note-request="noteRequest"
      />
      <NetworkQualityView v-else-if="activeTool === 'network-quality'" />
      <TrafficMonitor v-else-if="activeTool === 'traffic-monitor'" />
      <Zhishu v-else-if="activeTool === 'zhishu'" />
      <MultiProtocolGateway
        v-else-if="activeTool === 'multi-protocol-gateway'"
        ref="gatewayRef"
        :providers="providers"
        :codex-accounts="codexAccounts"
        :service-providers="serviceProviders"
        @status-change="gatewayStatus = $event"
      />
      <WebMcp v-else-if="activeTool === 'web-mcp'" />
      <BrowserGuide
        v-else-if="activeTool === 'browser-guide'"
        ref="browserGuideRef"
        @status-change="browserStatus = $event"
      />
      <CodexPetManager v-else-if="activeTool === 'codex-pets'" />
      <PortMonitor
        v-else-if="activeTool === 'port-monitor'"
        ref="portMonitorRef"
        v-model:auto-refresh="portAutoRefresh"
      />
      <ImageWorkbench
        v-else-if="activeTool === 'image-workbench'"
        ref="imageWorkbenchRef"
        v-model:generation-mode="imageGenerationMode"
      />
      <JsonAgentTool
        v-else-if="activeTool === 'json-agent'"
        :providers="providers"
        :runtime-models="runtimeModels"
        :runtime-profiles="runtimeProfiles"
      />

      <WebMcpGuide v-if="activeTool === 'web-mcp'" ref="webMcpGuide" />
    </section>
  </section>
</template>

<script setup>
import {
  computed,
  defineAsyncComponent,
  onBeforeUnmount,
  onMounted,
  ref,
  watch
} from "vue"
import {
  Archive,
  ArrowLeft,
  Blocks,
  BookOpen,
  FolderArchive,
  SlidersHorizontal,
  Store,
  Database,
  GitBranchIcon,
  LoaderCircle,
  Moon,
  PanelsTopLeft,
  Play,
  RefreshCw,
  Search,
  ListFilter,
  MoreHorizontal,
  Sun,
  Square
} from "lucide-vue-next"
import { pluginApi, systemApi } from "@/api"
import { createMessage } from "@/utils/message"
import { getToolItems } from "@/features/tools/constant"
import PluginHost from "@/features/tools/components/PluginHost.vue"
import PluginWorkspace from "@/features/tools/components/PluginWorkspace.vue"
import WebMcpGuide from "@/features/tools/web-mcp/components/WebMcpGuide.vue"
import GitToolView from "@/features/gitTool/index.vue"
import LanShareView from "@/features/lanShare/index.vue"
import CodexPetManager from "@/features/tools/codexPetManager/index.vue"
import PortMonitor from "@/features/tools/portMonitor/index.vue"

const Zhishu = defineAsyncComponent(
  () => import("@/features/tools/zhishu/index.vue")
)
const JsonAgentTool = defineAsyncComponent(
  () => import("@/features/tools/jsonAgent/index.vue")
)
// 速记工作区按需加载，助手仅复用轻量速记入口。
const QuickNotes = defineAsyncComponent(
  () => import("@/features/quick-notes/index.vue")
)
const notesRef = ref(null)

// 网络诊断包含多组明细表，进入工具后再加载页面代码。
const NetworkQualityView = defineAsyncComponent(
  () => import("@/features/networkQuality/index.vue")
)
const TrafficMonitor = defineAsyncComponent(
  () => import("@/features/tools/trafficMonitor/index.vue")
)
const MultiProtocolGateway = defineAsyncComponent(
  () => import("@/features/tools/multiProtocolGateway/index.vue")
)
// MCP 连接面板只在进入对应工具时加载。
const WebMcp = defineAsyncComponent(
  () => import("@/features/tools/web-mcp/index.vue")
)
const BrowserGuide = defineAsyncComponent(
  () => import("@/features/tools/browser-guide/index.vue")
)
const InputShare = defineAsyncComponent(
  () => import("@/features/tools/input-share/index.vue")
)

// 图片工作台按需加载，进入工具后再读取任务和官方账号。
const ImageWorkbench = defineAsyncComponent(
  () => import("@/features/tools/imageWorkbench/index.vue")
)

const props = defineProps({
  standalone: {
    type: Boolean,
    default: false
  },
  toolRequest: {
    type: Object,
    default: null
  },
  cliTargets: {
    type: Array,
    default: () => []
  },
  repos: {
    type: Array,
    default: () => []
  },
  providers: {
    type: Array,
    default: () => []
  },
  serviceProviders: { type: Object, default: () => ({}) },
  codexAccounts: {
    type: Array,
    default: () => []
  },
  runtimeModels: {
    type: Array,
    default: () => []
  },
  runtimeProfiles: {
    type: Array,
    default: () => []
  },
  themeMode: {
    type: String,
    default: "light"
  }
})

const emit = defineEmits([
  "add-repo",
  "detail-change",
  "toggle-theme",
  "tool-request-handled",
  "show-main",
  "ready"
])

const activeTool = ref("")
const gitToolStatus = ref([])
const imageWorkbenchRef = ref(null)
const portMonitorRef = ref(null)
const portAutoRefresh = ref(false)
const gatewayRef = ref(null)
// 使用手册由 MCP 模块管理，工具栏只负责打开。
const webMcpGuide = ref(null)
const gatewayStatus = ref({ enabled: false, loading: false, busy: false })
const browserGuideRef = ref(null)
const inputShareRef = ref(null)
const browserStatus = ref({
  available: false,
  enabled: false,
  loaded: false,
  working: "",
  refreshing: false
})

const isGatewayActive = computed(() => {
  return Boolean(
    gatewayStatus.value?.enabled ?? gatewayRef.value?.gateway?.enabled
  )
})

const isGatewayLoading = computed(() => {
  return Boolean(gatewayStatus.value?.loading ?? gatewayRef.value?.loading)
})

function refreshGateway() {
  gatewayRef.value?.load?.()
}

function getGitStatusIcon(label) {
  if (label === "当前分支" || label === "本地分支") return GitBranchIcon
  if (label === "Stash") return Database
  if (label === "归档") return Archive
  return GitBranchIcon
}
// 头部和工作台共享模式，历史任务回填时也同步切换。
const imageGenerationMode = ref("web")
const imageGenerationModes = [
  { value: "web", label: "Web（网页额度）" },
  { value: "codex", label: "Codex（API额度）" }
]

const pluginHostRef = ref(null)
const pluginViewMode = ref("")
const importingPlugin = ref(false)
const pluginRegistry = ref({
  config: { catalogUrl: "", localCatalogDir: "" },
  installed: []
})

const enabledPlugins = computed(() =>
  (pluginRegistry.value.installed || []).filter((item) => item.enabled)
)

const activePlugin = computed(
  () =>
    enabledPlugins.value.find((item) => item.id === activeTool.value) || null
)

const toolItems = computed(() =>
  getToolItems({
    cliTargets: props.cliTargets,
    repos: props.repos,
    plugins: pluginRegistry.value.installed
  })
)

const activeToolMeta = computed(
  () => toolItems.value.find((tool) => tool.id === activeTool.value) || null
)

function applyPluginRegistry(next) {
  if (!next || typeof next !== "object") return
  pluginRegistry.value = {
    config: next.config || { catalogUrl: "", localCatalogDir: "" },
    installed: Array.isArray(next.installed) ? next.installed : []
  }
}

async function loadPlugins() {
  try {
    applyPluginRegistry(await pluginApi.list())
  } catch {
    // 浏览器预览环境无 Tauri 后端时保持空列表
  }
}

async function importPluginZip() {
  try {
    const zipPath = await systemApi.selectFile({
      title: "选择 Monkey Thief 插件 ZIP 包",
      filters: [{ name: "ZIP 插件包", extensions: ["zip"] }]
    })
    if (!zipPath) return
    importingPlugin.value = true
    applyPluginRegistry(await pluginApi.installZip({ zipPath }))
    createMessage.success("插件已导入并安装")
  } catch (error) {
    createMessage.error(error?.message || "导入插件失败")
  } finally {
    importingPlugin.value = false
  }
}

const noteRequest = ref(null)

function openTool(toolId) {
  pluginViewMode.value = ""
  if (toolId === "image-workbench") imageGenerationMode.value = "web"
  activeTool.value = toolId
}

function closeTool() {
  activeTool.value = ""
  noteRequest.value = null
  gatewayStatus.value = { enabled: false, loading: false, busy: false }
}

// 工具详情独占工作区，退出详情或组件卸载时恢复全局侧栏。
watch(activeTool, (toolId) => emit("detail-change", Boolean(toolId)), {
  immediate: true
})

// 跨窗口入口只消费一次，关闭详情后不会因应用状态刷新重新打开。
let appliedToolRequest = null
watch(
  () => [props.toolRequest, toolItems.value],
  () => {
    const request = props.toolRequest
    if (!request || request === appliedToolRequest) return
    if (!toolItems.value.some((tool) => tool.id === request.toolId)) return
    appliedToolRequest = request
    openTool(request.toolId)
    noteRequest.value = request.noteRequest || null
    emit("tool-request-handled")
  },
  { immediate: true }
)
let unsubscribePlugins = null
onBeforeUnmount(() => {
  unsubscribePlugins?.()
  emit("detail-change", false)
})
// 独立窗口等工具视图挂载完成后再显示，避免初始化时闪出工具列表。
onMounted(() => {
  unsubscribePlugins = pluginApi.onChanged(applyPluginRegistry)
  loadPlugins()
  if (props.standalone) emit("ready")
})
</script>

<style scoped lang="less">
.tools-view {
  display: flex;
  min-height: 0;
  height: 100%;
  flex-direction: column;
  overflow: hidden;
}

.tools-view-list-page,
.tools-view-detail-page {
  display: flex;
  min-height: 0;
  flex: 1;
  flex-direction: column;
  overflow: hidden;
}

.tools-view-list-page {
  display: flex;
  min-height: 0;
  flex: 1;
  flex-direction: column;
  overflow: hidden;
  padding: 4px 4px 16px 2px;
}

.tools-view-list-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  margin-bottom: 24px;
}

.tools-view-plugin-actions {
  display: flex;
  flex: none;
  align-items: center;
  gap: 8px;
}

.tools-view-plugin-btn {
  display: inline-flex;
  align-items: center;
  gap: 7px;
  height: 36px;
  padding: 0 14px;
  border: 1px solid var(--color-line-strong);
  border-radius: 8px;
  background: var(--color-panel);
  color: var(--color-text);
  cursor: pointer;
  font-size: var(--font-size-sm);
  white-space: nowrap;
  transition:
    border-color 0.15s ease,
    background-color 0.15s ease,
    color 0.15s ease;

  &:hover {
    border-color: var(--color-primary);
    background: var(--color-primary-soft);
    color: var(--color-primary);
  }
}

.tools-view-plugin-badge {
  padding: 0 6px;
  border-radius: 999px;
  background: var(--color-primary-soft);
  color: var(--color-primary);
  font-size: var(--font-size-xs);
  line-height: 18px;
}

.tools-view-title {
  margin: 0;
  color: var(--color-text);
  font-size: 28px;
  font-weight: 700;
  letter-spacing: -0.01em;
  line-height: 1.2;
}

.tools-view-list {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 16px 20px;
  overflow-y: auto;
  padding-right: 4px;
  padding-bottom: 8px;
}

.tools-view-tool {
  position: relative;
  display: flex;
  align-items: flex-start;
  gap: 18px;
  min-height: 112px;
  padding: 22px 24px;
  border: 1px solid var(--color-line);
  border-radius: 14px;
  background: var(--color-panel);
  color: var(--color-text);
  cursor: pointer;
  text-align: left;
  box-shadow: 0 1px 3px rgba(0, 0, 0, 0.02);
  transition:
    border-color 0.2s ease,
    background-color 0.2s ease,
    box-shadow 0.2s ease,
    transform 0.2s cubic-bezier(0.34, 1.56, 0.64, 1);

  &:hover {
    border-color: var(--color-line-strong);
    background: var(--color-panel);
    box-shadow:
      0 10px 24px -4px rgba(34, 56, 83, 0.08),
      0 4px 6px -2px rgba(34, 56, 83, 0.03);
    transform: translateY(-2px);
  }

  &:active {
    transform: translateY(0);
    box-shadow: 0 4px 12px rgba(34, 56, 83, 0.05);
  }

  // Theme color variants (light mode)
  &--sky {
    --tool-color: #0284c7;
    --tool-bg: #e8f4fd;
  }

  &--purple {
    --tool-color: #4f46e5;
    --tool-bg: #eeedfd;
  }

  &--green {
    --tool-color: #0d9468;
    --tool-bg: #e6f8f1;
  }

  &--orange {
    --tool-color: #e66a15;
    --tool-bg: #fff0e5;
  }

  &--blue {
    --tool-color: #1d5bd8;
    --tool-bg: #e6f0fc;
  }

  &--rose {
    --tool-color: #dc2626;
    --tool-bg: #feebee;
  }

  &--violet {
    --tool-color: #6d28d9;
    --tool-bg: #eeeafd;
  }
}

:root[data-theme="dark"],
.tools-view--dark {
  .tools-view-tool {
    background: var(--color-panel);
    border-color: var(--color-line);

    &:hover {
      border-color: var(--color-line-strong);
      background: var(--color-panel-soft);
      box-shadow: 0 12px 28px rgba(0, 0, 0, 0.45);
    }

    &--sky {
      --tool-color: #38bdf8;
      --tool-bg: rgba(56, 189, 248, 0.16);
    }

    &--purple {
      --tool-color: #818cf8;
      --tool-bg: rgba(99, 102, 241, 0.16);
    }

    &--green {
      --tool-color: #34d399;
      --tool-bg: rgba(52, 211, 153, 0.16);
    }

    &--orange {
      --tool-color: #fb923c;
      --tool-bg: rgba(251, 146, 60, 0.16);
    }

    &--blue {
      --tool-color: #60a5fa;
      --tool-bg: rgba(96, 165, 250, 0.16);
    }

    &--rose {
      --tool-color: #fb7185;
      --tool-bg: rgba(251, 113, 133, 0.16);
    }

    &--violet {
      --tool-color: #a78bfa;
      --tool-bg: rgba(167, 139, 250, 0.16);
    }
  }

  .tools-view-git-status {
    background: var(--color-panel);
    border-color: var(--color-line);

    .tools-view-git-status-icon {
      color: #60a5fa;
    }

    .tools-view-git-status-value {
      color: #60a5fa;
    }
  }

  .tools-view-gateway-status-pill {
    background: var(--color-panel);
    border-color: var(--color-line);

    &.active {
      background: rgba(16, 185, 129, 0.12);
      border-color: rgba(16, 185, 129, 0.25);
    }
  }

  .image-generation-modes {
    background: var(--color-panel);
    border-color: var(--color-line);

    .image-generation-mode {
      color: var(--color-text-muted);

      &.active {
        color: #ffffff;
        background: #2563eb;
      }

      &:hover:not(.active) {
        color: var(--color-text);
      }
    }
  }

  .port-auto-refresh-toggle {
    .port-toggle-slider {
      background: #334155;
    }

    .port-toggle-input:checked + .port-toggle-slider {
      background: #2563eb;
    }
  }
}

.tools-view-tool-icon {
  display: inline-flex;
  width: 52px;
  height: 52px;
  flex: 0 0 52px;
  align-items: center;
  justify-content: center;
  border-radius: 12px;
  background: var(--tool-bg);
  color: var(--tool-color);
  margin-top: 1px;
  transition: transform 0.2s ease;
}

.tools-view-tool:hover .tools-view-tool-icon {
  transform: scale(1.05);
}

.tools-view-tool-main {
  display: flex;
  min-width: 0;
  flex: 1;
  flex-direction: column;
  gap: 8px;
}

.tools-view-tool-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
}

.tools-view-tool-name {
  color: var(--color-text);
  font-size: 17px;
  font-weight: 700;
  line-height: 1.3;
}

.tools-view-tool-meta {
  flex: none;
  display: inline-flex;
  align-items: center;
  padding: 3px 12px;
  border-radius: 9999px;
  background: var(--tool-bg);
  color: var(--tool-color);
  font-size: 12px;
  font-weight: 500;
  line-height: 1.4;
  letter-spacing: 0.01em;
}

.tools-view-tool-desc {
  margin: 0;
  color: var(--color-text-muted);
  font-size: 13.5px;
  line-height: 1.55;
  letter-spacing: 0.01em;
}

@media (max-width: 860px) {
  .tools-view-list {
    grid-template-columns: 1fr;
  }
}

.tools-view-detail-page {
  .tools-view-detail-head {
    box-sizing: border-box;
    display: flex;
    flex: none;
    height: 44px;
    padding-bottom: 12px;
    padding-inline: 12px;
    margin-bottom: 12px;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    border-bottom: 1px solid var(--color-line);

    .tools-view-open-main {
      display: inline-flex;
      flex: none;
      align-items: center;
      gap: 7px;
      height: 34px;
      padding: 0 12px;
      border: 1px solid var(--color-line);
      border-radius: 8px;
      background: var(--color-panel);
      color: var(--color-primary);
      font: inherit;
      cursor: pointer;

      &:hover {
        border-color: var(--color-primary);
        background: var(--color-primary-soft);
      }

      &:focus-visible {
        outline: 2px solid var(--color-primary);
        outline-offset: 2px;
      }
    }

    .tools-view-detail-nav {
      display: flex;
      min-width: 0;
      flex: 1;
      align-items: center;
      gap: 12px;
      font-size: var(--font-size-base);
      line-height: 20px;

      .tools-view-back {
        display: inline-flex;
        flex: none;
        align-items: center;
        gap: 6px;
        padding: 0;
        border: 0;
        background: transparent;
        color: var(--color-text);
        font: inherit;
        white-space: nowrap;
        cursor: pointer;

        &:hover {
          color: var(--color-primary);
        }
      }

      .tools-view-header-divider {
        width: 1px;
        height: 18px;
        flex: none;
        background: var(--color-line);
      }

      .tools-view-detail-name {
        min-width: 0;
        overflow: hidden;
        color: var(--color-text);
        text-overflow: ellipsis;
        white-space: nowrap;
      }
    }

    .tools-view-icon-btn {
      display: grid;
      width: 34px;
      height: 34px;
      flex: 0 0 34px;
      place-items: center;
      border: 1px solid var(--color-line);
      border-radius: 50%;
      background: var(--color-panel);
      color: var(--color-text-muted);
      cursor: pointer;
      transition: all 0.2s ease;

      &:hover:not(:disabled) {
        border-color: var(--color-primary);
        background: var(--color-primary-soft);
        color: var(--color-primary);
      }

      &:disabled {
        opacity: 0.45;
        cursor: not-allowed;
      }

      &--square {
        border-radius: 8px;
      }
    }

    .port-monitor-header-actions {
      display: flex;
      align-items: center;
      gap: 14px;

      .port-auto-refresh-toggle {
        display: inline-flex;
        align-items: center;
        gap: 8px;
        cursor: pointer;
        user-select: none;

        .port-toggle-input {
          position: absolute;
          opacity: 0;
          width: 0;
          height: 0;
          pointer-events: none;
        }

        .port-toggle-slider {
          position: relative;
          display: inline-block;
          width: 36px;
          height: 20px;
          border-radius: 9999px;
          background: #e2e8f0;
          transition: background-color 0.2s ease;

          &::before {
            content: "";
            position: absolute;
            left: 2px;
            top: 2px;
            width: 16px;
            height: 16px;
            border-radius: 50%;
            background: #ffffff;
            box-shadow: 0 1px 3px rgba(0, 0, 0, 0.2);
            transition: transform 0.2s ease;
          }
        }

        .port-toggle-input:checked + .port-toggle-slider {
          background: #2563eb;

          &::before {
            transform: translateX(16px);
          }
        }

        .port-toggle-text {
          font-size: 13px;
          font-weight: 500;
          color: var(--color-text);
        }
      }
    }

    .image-workbench-header-actions {
      display: flex;
      align-items: center;
      gap: 8px;
    }

    .image-generation-modes {
      display: flex;
      flex: none;
      align-items: center;
      gap: 4px;
      padding: 3px;
      border: 1px solid #bfdbfe;
      border-radius: 9999px;
      background: #ffffff;

      .image-generation-mode {
        height: 28px;
        padding: 0 16px;
        border: 0;
        border-radius: 9999px;
        color: #4b5563;
        background: transparent;
        cursor: pointer;
        white-space: nowrap;
        font-size: 13px;
        font-weight: 500;
        transition: all 0.2s ease;

        &.active {
          color: #ffffff;
          background: #2563eb;
          box-shadow: 0 1px 3px rgba(37, 99, 235, 0.25);
        }

        &:hover:not(.active) {
          color: #1e293b;
        }
      }
    }
  }

  .tools-view-theme {
    display: grid;
    width: 34px;
    height: 34px;
    flex: 0 0 34px;
    padding: 0;
    place-items: center;
    border: 1px solid var(--color-line);
    border-radius: 7px;
    background: var(--color-panel);
    color: var(--color-text-muted);
    cursor: pointer;
    line-height: 1;
  }

  .tools-view-theme:hover {
    border-color: var(--color-line-strong);
    background: var(--color-primary-soft);
    color: var(--color-primary);
  }

  .tools-view-theme :deep(svg) {
    display: block;
  }

  .tools-view-gateway-actions {
    display: flex;
    align-items: center;
    gap: 10px;

    .tools-view-gateway-status-pill {
      display: inline-flex;
      align-items: center;
      gap: 6px;
      padding: 5px 12px;
      border-radius: 999px;
      border: 1px solid var(--color-line);
      background: var(--color-panel);
      color: var(--color-text-muted);
      font-size: 12px;
      white-space: nowrap;

      &.active {
        color: #10b981;
        background: rgba(16, 185, 129, 0.08);
        border-color: rgba(16, 185, 129, 0.2);

        .status-dot {
          background: #10b981;
        }
      }

      .status-dot {
        width: 6px;
        height: 6px;
        border-radius: 50%;
        background: var(--color-text-muted);
      }
    }
  }

  .tools-view-git-status {
    display: flex;
    align-items: center;
    flex: none;
    padding: 2px 8px;
    border: 1px solid var(--color-line);
    border-radius: 9px;
    background: var(--color-panel);
    box-shadow: 0 1px 3px rgba(0, 0, 0, 0.03);

    .tools-view-git-status-item {
      display: flex;
      flex-direction: column;
      align-items: center;
      justify-content: center;
      padding: 0 14px;
      gap: 2px;

      .tools-view-git-status-item-head {
        display: flex;
        align-items: center;
        gap: 5px;
      }

      .tools-view-git-status-icon {
        color: #2563eb;
      }

      .tools-view-git-status-label {
        overflow: hidden;
        color: var(--color-text-muted);
        font-size: 12px;
        line-height: 1.2;
        text-overflow: ellipsis;
        white-space: nowrap;
      }

      .tools-view-git-status-value {
        color: #2563eb;
        font-size: 16px;
        font-weight: 700;
        line-height: 1;
      }
    }

    .tools-view-git-status-divider {
      width: 1px;
      height: 26px;
      background: var(--color-line);
      flex-shrink: 0;
    }
  }

  .spinning {
    animation: tools-spin 0.8s linear infinite;
  }
}

@keyframes tools-spin {
  to {
    transform: rotate(360deg);
  }
}

.tools-view-detail-page.tools-view-zhishu {
  --workspace-control-height: 32px;

  .tools-view-detail-head {
    margin-bottom: 0;
    padding-bottom: 0;

    .tools-view-detail-nav {
      font-size: calc(var(--font-size-base) + 3px);
    }

    .tools-view-theme,
    .tools-view-open-main {
      height: var(--workspace-control-height);
    }

    .tools-view-theme {
      width: var(--workspace-control-height);
      flex-basis: var(--workspace-control-height);
    }

    .tools-view-open-main {
      justify-content: center;
      line-height: 1;
    }
  }
}

.tools-view-detail-page.tools-view-mcp {
  .tools-view-detail-head {
    border-bottom: 0;

    .tools-view-mcp-manual {
      display: inline-flex;
      width: auto;
      flex: none;
      align-items: center;
      gap: 6px;
      padding: 0 9px;
      font: inherit;
      font-size: var(--font-size-sm);
      white-space: nowrap;
    }
  }
}

.tools-view-detail-page.tools-view-simo {
  .tools-view-detail-head {
    gap: 10px;
    background: var(--color-panel);

    .tools-view-simo-actions {
      display: flex;
      flex: none;
      align-items: center;
      gap: 8px;

      .simo-service-button {
        display: inline-flex;
        align-items: center;
        justify-content: center;
        gap: 6px;
        min-width: 88px;
        height: 32px;
        padding: 0 11px;
        border: 1px solid var(--color-line);
        border-radius: 8px;
        background: var(--color-panel);
        color: var(--color-text-muted);
        font: inherit;
        font-size: 12px;
        cursor: pointer;
        transition:
          background 0.15s,
          border-color 0.15s,
          color 0.15s;

        &:hover:not(:disabled) {
          border-color: var(--color-danger-line);
          background: var(--color-danger-soft);
          color: var(--color-danger);
        }

        &.start {
          border-color: var(--color-primary-solid);
          background: var(--color-primary-solid);
          color: #fff;

          &:hover:not(:disabled) {
            filter: brightness(1.08);
          }
        }

        &:disabled {
          opacity: 0.5;
          cursor: default;
        }
      }
    }

    .tools-view-icon-btn,
    .tools-view-theme {
      width: 32px;
      height: 32px;
      flex-basis: 32px;
      border-radius: 8px;
    }
  }
}

@media (max-width: 650px) {
  .tools-view-detail-page.tools-view-simo .tools-view-detail-head {
    gap: 7px;

    .tools-view-open-main {
      width: 32px;
      height: 32px;
      padding: 0;
      gap: 0;
      font-size: 0;
    }
  }
}
</style>
