<template>
  <section :class="['tools-view', `tools-view--${themeMode}`]">
    <section v-if="!activeTool" class="tools-view-list-page">
      <header class="tools-view-list-head">
        <h1 class="tools-view-title">工具中心</h1>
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
        'tools-view-notes': activeTool === 'quick-notes',
        'tools-view-mcp': activeTool === 'web-mcp',
        'tools-view-simo': activeTool === 'browser-guide',
        'tools-view-input-share': activeTool === 'input-share'
      }"
    >
      <header class="tools-view-detail-head">
        <button
          v-if="!standalone"
          class="tools-view-back"
          type="button"
          :title="activeTool === 'browser-guide' ? '返回工具中心' : undefined"
          :aria-label="
            activeTool === 'browser-guide' ? '返回工具中心' : undefined
          "
          @click="closeTool"
        >
          <ArrowLeft :size="15" />
          <span v-if="activeTool !== 'browser-guide'">工具列表</span>
        </button>
        <div
          v-if="
            activeTool === 'port-monitor' ||
            activeTool === 'quick-notes' ||
            (activeTool === 'input-share' && !standalone) ||
            (activeTool === 'web-mcp' && !standalone)
          "
          class="tools-view-header-divider"
        />
        <div v-if="activeTool === 'git'" class="tools-view-git-badge">
          <GitBranchIcon :size="20" class="tools-view-git-badge-icon" />
        </div>
        <div
          v-else-if="
            activeTool === 'image-workbench' ||
            activeTool === 'image-link-extractor' ||
            activeTool === 'coordinate-overlay'
          "
          class="tools-view-image-badge"
        >
          <ScanLine
            v-if="activeTool === 'coordinate-overlay'"
            :size="20"
            class="tools-view-image-badge-icon"
          />
          <ImageIcon v-else :size="20" class="tools-view-image-badge-icon" />
        </div>
        <div
          v-else-if="activeTool === 'multi-protocol-gateway'"
          class="tools-view-gateway-badge"
        >
          <Layers :size="20" class="tools-view-gateway-badge-icon" />
        </div>
        <nav
          v-if="activeTool === 'browser-guide'"
          class="tools-view-simo-title"
          aria-label="工具导航"
        >
          <button
            v-if="!standalone"
            class="simo-breadcrumb"
            type="button"
            @click="closeTool"
          >
            工具中心
          </button>
          <span
            v-if="!standalone"
            class="simo-breadcrumb-divider"
            aria-hidden="true"
            >/</span
          >
          <img
            class="simo-header-avatar"
            :src="activeToolMeta.iconUrl"
            alt=""
            width="24"
            height="24"
          />
          <span class="simo-header-name">SIMO</span>
          <span
            class="simo-header-status"
            :class="{ active: browserStatus.enabled }"
            :title="browserStatus.description"
            role="status"
          >
            <span class="simo-status-dot" />{{ browserStatus.label }}
          </span>
        </nav>
        <div v-else class="tools-view-detail-title">
          <span data-emphasis class="tools-view-detail-name">{{
            activeToolMeta?.label || "工具"
          }}</span>
          <span
            v-if="activeTool !== 'quick-notes'"
            class="tools-view-detail-summary"
            >{{ activeToolMeta?.summary || "" }}</span
          >
        </div>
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
        <div v-if="activeTool === 'quick-notes'" class="tools-notes-actions">
          <button
            class="tools-notes-icon"
            type="button"
            aria-label="搜索便签"
            @click="notesRef?.focusSearch()"
          >
            <Search :size="18" />
          </button>
          <button
            class="tools-notes-icon"
            type="button"
            aria-label="便签筛选"
            @click="notesRef?.toggleFilters()"
          >
            <ListFilter :size="18" />
          </button>
          <button
            class="tools-notes-icon"
            type="button"
            aria-label="刷新便签"
            @click="notesRef?.refresh()"
          >
            <RefreshCw :size="18" />
          </button>
          <button
            class="tools-notes-icon"
            type="button"
            aria-label="管理便签目录"
            @click="notesRef?.openOrganizer()"
          >
            <MoreHorizontal :size="18" />
          </button>
        </div>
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

      <GitToolView
        v-if="activeTool === 'git'"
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
      <StringDiff v-else-if="activeTool === 'string-diff'" />
      <ImageLinkExtractor v-else-if="activeTool === 'image-link-extractor'" />
      <CoordinateOverlayTool v-else-if="activeTool === 'coordinate-overlay'" />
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
  BookOpen,
  Database,
  GitBranchIcon,
  Image as ImageIcon,
  Layers,
  LoaderCircle,
  Moon,
  PanelsTopLeft,
  Play,
  RefreshCw,
  ScanLine,
  Search,
  ListFilter,
  MoreHorizontal,
  Sun,
  Square
} from "lucide-vue-next"
import { getToolItems } from "@/features/tools/constant"
import WebMcpGuide from "@/features/tools/web-mcp/components/WebMcpGuide.vue"
import GitToolView from "@/features/gitTool/index.vue"
import LanShareView from "@/features/lanShare/index.vue"
import CodexPetManager from "@/features/tools/codexPetManager/index.vue"
import CoordinateOverlayTool from "@/features/tools/coordinateOverlay/index.vue"
import ImageLinkExtractor from "@/features/tools/imageLinkExtractor/index.vue"
import PortMonitor from "@/features/tools/portMonitor/index.vue"
import StringDiff from "@/features/tools/stringDiff/index.vue"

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
  refreshing: false,
  label: "正在检查",
  description: ""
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

const toolItems = computed(() => getToolItems(props))

const activeToolMeta = computed(
  () => toolItems.value.find((tool) => tool.id === activeTool.value) || null
)
const noteRequest = ref(null)

function openTool(toolId) {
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
onBeforeUnmount(() => emit("detail-change", false))
// 独立窗口等工具视图挂载完成后再显示，避免初始化时闪出工具列表。
onMounted(() => {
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
  margin-bottom: 24px;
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

  .tools-view-image-badge {
    background: #3b82f6;
  }

  .tools-view-gateway-badge {
    background: rgba(167, 139, 250, 0.16);

    .tools-view-gateway-badge-icon {
      color: #a78bfa;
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
  gap: 10px;

  .tools-view-detail-head {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding-bottom: 8px;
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

    .tools-view-header-divider {
      width: 1px;
      height: 22px;
      background: var(--color-line);
      margin: 0 4px 0 2px;
      flex-shrink: 0;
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

  .tools-view-back {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    height: 32px;
    padding: 0 10px;
    border: 1px solid var(--color-line);
    border-radius: 7px;
    background: var(--color-panel);
    color: var(--color-primary);
    cursor: pointer;
    font-size: var(--font-size-base);
  }

  .tools-view-back:hover {
    border-color: var(--color-line-strong);
    background: var(--color-panel-soft);
  }

  .tools-view-detail-title {
    display: flex;
    min-width: 0;
    flex: 1;
    flex-direction: column;
    gap: 2px;
  }

  .tools-view-detail-name {
    color: var(--color-text);
    font-size: var(--font-size-lg);
  }

  .tools-view-detail-summary {
    overflow: hidden;
    color: var(--color-text-muted);
    font-size: var(--font-size-base);
    text-overflow: ellipsis;
    white-space: nowrap;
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

  .tools-view-git-badge {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 36px;
    height: 36px;
    flex: 0 0 36px;
    background: #2563eb;
    border-radius: 9px;
    transform: rotate(45deg);
    margin: 0 8px 0 4px;

    .tools-view-git-badge-icon {
      transform: rotate(-45deg);
      color: #ffffff;
      stroke-width: 2.2;
    }
  }

  .tools-view-image-badge {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 38px;
    height: 38px;
    flex: 0 0 38px;
    background: #2563eb;
    border-radius: 10px;
    margin: 0 6px 0 2px;

    .tools-view-image-badge-icon {
      color: #ffffff;
      stroke-width: 2.1;
    }
  }

  .tools-view-gateway-badge {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 38px;
    height: 38px;
    flex: 0 0 38px;
    background: rgba(124, 58, 237, 0.1);
    border-radius: 10px;
    margin: 0 6px 0 2px;

    .tools-view-gateway-badge-icon {
      color: #7c3aed;
      stroke-width: 2.1;
    }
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
    padding: 5px 8px;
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
      gap: 3px;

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
        text-overflow: ellipsis;
        white-space: nowrap;
      }

      .tools-view-git-status-value {
        color: #2563eb;
        font-size: 16px;
        font-weight: 700;
        line-height: 1.2;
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

.tools-view-detail-page.tools-view-mcp {
  gap: 8px;

  .tools-view-detail-head {
    padding: 0 2px;
    border-bottom: 0;

    .tools-view-back {
      flex: none;
      border-color: transparent;
      background: transparent;
      color: var(--color-text);

      &:hover {
        background: var(--color-panel-soft);
      }
    }

    .tools-view-detail-title {
      line-height: 1.3;
    }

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
  gap: 0;

  .tools-view-detail-head {
    min-height: 58px;
    gap: 10px;
    padding: 10px 22px;
    background: var(--color-panel);

    .tools-view-back {
      width: 32px;
      height: 32px;
      flex: 0 0 32px;
      padding: 0;
      color: var(--color-text-muted);
    }

    .tools-view-simo-title {
      display: flex;
      min-width: 0;
      flex: 1;
      align-items: center;
      gap: 9px;

      .simo-breadcrumb {
        flex: none;
        padding: 0;
        border: 0;
        background: transparent;
        color: var(--color-text-soft);
        font: inherit;
        font-size: 13px;
        cursor: pointer;

        &:hover {
          color: var(--color-text);
        }
      }

      .simo-breadcrumb-divider {
        color: var(--color-line-strong);
        font-size: 14px;
      }

      .simo-header-avatar {
        flex: none;
        object-fit: contain;
      }

      .simo-header-name {
        color: var(--color-text);
        font-size: 15px;
      }

      .simo-header-status {
        display: inline-flex;
        flex: none;
        align-items: center;
        gap: 6px;
        padding: 2px 8px;
        border: 1px solid var(--color-line);
        border-radius: 20px;
        background: var(--color-panel-soft);
        color: var(--color-text-muted);
        font-size: 12px;
        line-height: 1.6;

        .simo-status-dot {
          width: 5px;
          height: 5px;
          border-radius: 50%;
          background: currentColor;
        }

        &.active {
          border-color: var(--color-success-line);
          background: var(--color-success-soft);
          color: var(--color-success);
        }
      }
    }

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
    padding-inline: 14px;

    .tools-view-simo-title {
      gap: 6px;

      .simo-breadcrumb,
      .simo-breadcrumb-divider {
        display: none;
      }
    }

    .tools-view-open-main {
      width: 32px;
      height: 32px;
      padding: 0;
      gap: 0;
      font-size: 0;
    }
  }
}

.tools-view-detail-page.tools-view-input-share {
  .tools-view-detail-head {
    padding-block: 5px 12px;

    .tools-view-detail-title {
      gap: 3px;

      .tools-view-detail-name {
        font-size: 17px;
        line-height: 1.14;
      }

      .tools-view-detail-summary {
        font-size: 12px;
      }
    }
  }
}

.tools-view-detail-page.tools-view-notes {
  gap: 16px;
  overflow: clip;
  .tools-view-detail-head {
    position: sticky;
    top: 0;
    z-index: 2;
    min-height: 44px;
    padding: 4px 12px 8px;
    border-bottom: 0;
    background: var(--color-panel);
    .tools-view-detail-name {
      font-size: var(--font-size-base);
    }
    .tools-view-detail-summary {
      font-size: 13px;
    }
    .tools-notes-actions {
      display: flex;
      align-items: center;
      gap: 10px;
      margin-left: auto;
      .tools-notes-icon {
        display: inline-flex;
        align-items: center;
        justify-content: center;
        width: 37px;
        height: 37px;
        border: 1px solid var(--color-line);
        border-radius: 10px;
        color: var(--color-text-muted);
        background: var(--color-panel);
        cursor: pointer;
        &:hover {
          color: var(--color-primary);
          border-color: var(--color-primary);
        }
      }
    }
  }
}
</style>
