<template>
  <section :class="['tools-view', `tools-view--${themeMode}`]">
    <PluginWorkspace
      v-if="!activeTool && pluginViewMode"
      ref="pluginWorkspaceRef"
      :mode="pluginViewMode"
      :installed="pluginRegistry.installed"
      :config="pluginRegistry.config"
      :initial-catalog="catalogPlugins"
      :ignored-updates="ignoredUpdates"
      @back="pluginViewMode = ''"
      @switch-mode="pluginViewMode = $event"
      @changed="applyPluginRegistry"
      @catalog-change="catalogPlugins = $event"
      @toggle-ignore-update="toggleIgnoreUpdate"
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
            <SlidersHorizontal :size="15" aria-hidden="true" />
            <span>管理插件</span>
            <span
              v-if="pluginRegistry.installed.length"
              class="tools-view-plugin-badge"
            >
              {{ pluginRegistry.installed.length }}
            </span>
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
          @contextmenu.prevent="openToolContextMenu($event, tool)"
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
              <span
                v-if="tool.hasUpdate || tool.meta"
                class="tools-view-tool-meta-group"
              >
                <span
                  v-if="tool.hasUpdate"
                  class="tools-view-tool-update"
                  role="button"
                  tabindex="0"
                  title="点击查看更新详情或忽略提示"
                  @click.stop="openPluginWorkspace('detail', tool.id)"
                  @keydown.enter.stop.prevent="
                    openPluginWorkspace('detail', tool.id)
                  "
                >
                  <span class="tools-view-tool-update-dot" aria-hidden="true" />
                  <span>可更新</span>
                </span>
                <span v-if="tool.meta" class="tools-view-tool-meta">{{
                  tool.meta
                }}</span>
              </span>
            </span>
            <span class="tools-view-tool-desc">{{ tool.summary }}</span>
          </span>
        </button>
      </div>
    </section>

    <section v-else class="tools-view-detail-page">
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
          v-if="standalone"
          class="tools-view-open-main"
          type="button"
          @click="$emit('show-main', activeTool)"
        >
          <PanelsTopLeft :size="15" />
          打开主面板
        </button>
        <button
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
        :assistant-catalog="assistantCatalog"
      />
      <QuickNotes
        v-else-if="activeTool === 'quick-notes'"
        ref="notesRef"
        :providers="providers"
        :codex-accounts="codexAccounts"
        :runtime-models="runtimeModels"
        :note-request="noteRequest"
      />
      <MultiProtocolGateway
        v-else-if="activeTool === 'multi-protocol-gateway'"
        ref="gatewayRef"
        :providers="providers"
        :codex-accounts="codexAccounts"
        :service-providers="serviceProviders"
        @status-change="gatewayStatus = $event"
      />
    </section>

    <PluginUninstallModal
      v-if="pendingUninstallTool"
      :plugin-name="pendingUninstallTool.label"
      :pending="toolActionPending === pendingUninstallTool.id"
      @close="pendingUninstallTool = null"
      @confirm="confirmUninstallPluginTool"
    />

    <Teleport to="body">
      <div
        v-if="toolMenu"
        ref="toolMenuRef"
        class="tool-context-menu"
        role="menu"
        :aria-label="`${toolMenu.tool.label} 操作菜单`"
        :style="{ left: `${toolMenu.x}px`, top: `${toolMenu.y}px` }"
        @contextmenu.prevent
      >
        <button
          class="tool-context-menu__item"
          type="button"
          role="menuitem"
          @click="runToolMenuAction('open')"
        >
          <Play :size="14" aria-hidden="true" />
          <span>打开</span>
        </button>
        <template v-if="toolMenu.tool.isPlugin">
          <button
            class="tool-context-menu__item"
            type="button"
            role="menuitem"
            @click="runToolMenuAction('detail')"
          >
            <Info :size="14" aria-hidden="true" />
            <span>插件详情</span>
          </button>
          <button
            class="tool-context-menu__item"
            type="button"
            role="menuitem"
            @click="runToolMenuAction('disable')"
          >
            <PowerOff :size="14" aria-hidden="true" />
            <span>禁用插件</span>
          </button>
          <div class="tool-context-menu__divider" role="separator" />
          <button
            class="tool-context-menu__item is-danger"
            type="button"
            role="menuitem"
            @click="runToolMenuAction('uninstall')"
          >
            <Trash2 :size="14" aria-hidden="true" />
            <span>删除插件</span>
          </button>
        </template>
      </div>
    </Teleport>
  </section>
</template>

<script setup>
import {
  computed,
  defineAsyncComponent,
  nextTick,
  onBeforeUnmount,
  onMounted,
  ref,
  watch
} from "vue"
import {
  ArrowLeft,
  Blocks,
  SlidersHorizontal,
  LoaderCircle,
  Moon,
  PanelsTopLeft,
  Play,
  Info,
  PowerOff,
  RefreshCw,
  Search,
  ListFilter,
  MoreHorizontal,
  Sun,
  Square,
  Trash2
} from "lucide-vue-next"
import { pluginApi, systemApi } from "@/api"
import { createMessage } from "@/utils/message"
import { getToolItems } from "@/features/tools/constant"
import { compareVersions, isNewerVersion } from "@/features/tools/version"
import PluginHost from "@/features/tools/components/PluginHost.vue"
import PluginUninstallModal from "@/features/tools/components/PluginUninstallModal.vue"
import PluginWorkspace from "@/features/tools/components/PluginWorkspace.vue"

// 速记工作区按需加载，助手仅复用轻量速记入口。
const QuickNotes = defineAsyncComponent(
  () => import("@/features/quick-notes/index.vue")
)
const notesRef = ref(null)

const MultiProtocolGateway = defineAsyncComponent(
  () => import("@/features/tools/multiProtocolGateway/index.vue")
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
  assistantCatalog: { type: Object, default: null },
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
const gatewayRef = ref(null)
// 使用手册由 MCP 模块管理，工具栏只负责打开。
const gatewayStatus = ref({ enabled: false, loading: false, busy: false })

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

const pluginHostRef = ref(null)
const pluginWorkspaceRef = ref(null)
const pluginViewMode = ref("")
const importingPlugin = ref(false)
const toolMenu = ref(null)
const toolMenuRef = ref(null)
const toolActionPending = ref("")
const pendingUninstallTool = ref(null)
const isDev = import.meta.env.DEV
const IGNORED_UPDATES_STORAGE_KEY = "mt.plugin.ignored-updates.v1"

function loadIgnoredUpdates() {
  try {
    const raw = globalThis.localStorage?.getItem(IGNORED_UPDATES_STORAGE_KEY)
    const parsed = raw ? JSON.parse(raw) : null
    return parsed && typeof parsed === "object" && !Array.isArray(parsed)
      ? parsed
      : {}
  } catch {
    return {}
  }
}

const catalogPlugins = ref([])
const ignoredUpdates = ref(loadIgnoredUpdates())
const pluginRegistry = ref({
  config: { catalogUrl: "", localCatalogDir: "" },
  installed: []
})

const catalogById = computed(
  () => new Map(catalogPlugins.value.map((item) => [item.id, item]))
)

const installedById = computed(
  () =>
    new Map(
      (pluginRegistry.value.installed || []).map((item) => [item.id, item])
    )
)

function isUpdateIgnored(pluginId, version) {
  const ignored = ignoredUpdates.value[pluginId]
  return Boolean(ignored && version && compareVersions(version, ignored) <= 0)
}

// 按插件记录被忽略的目标版本号，后续发布更高版本时会重新提示。
function toggleIgnoreUpdate({ pluginId, version }) {
  if (!pluginId || !version) return
  const next = { ...ignoredUpdates.value }
  if (isUpdateIgnored(pluginId, version)) {
    delete next[pluginId]
    createMessage.success(`已恢复 v${version} 的更新提示`)
  } else {
    next[pluginId] = version
    createMessage.success(`已忽略 v${version} 的更新提示`)
  }
  ignoredUpdates.value = next
  try {
    globalThis.localStorage?.setItem(
      IGNORED_UPDATES_STORAGE_KEY,
      JSON.stringify(next)
    )
  } catch {
    // 忽略本地存储写入异常
  }
}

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
  }).map((tool) => {
    if (!tool.isPlugin) return tool
    const installedItem = installedById.value.get(tool.id)
    const catalogItem = catalogById.value.get(tool.id)
    const hasUpdate = Boolean(
      catalogItem?.version &&
      installedItem?.version &&
      isNewerVersion(catalogItem.version, installedItem.version) &&
      !isUpdateIgnored(tool.id, catalogItem.version)
    )
    return { ...tool, hasUpdate }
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

async function loadCatalogSummary() {
  if (!pluginRegistry.value.installed.length) return
  const localDir = isDev
    ? pluginRegistry.value.config?.localCatalogDir || ""
    : ""
  try {
    const res = await pluginApi.catalog({
      source: localDir ? "local" : "remote",
      localCatalogDir: localDir || undefined
    })
    catalogPlugins.value = Array.isArray(res?.plugins) ? res.plugins : []
  } catch {
    // 后台检测插件更新失败时保持静默，不影响工具中心正常使用
  }
}

async function loadPlugins() {
  try {
    applyPluginRegistry(await pluginApi.list())
    loadCatalogSummary()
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
  closeToolMenu()
  pluginViewMode.value = ""
  activeTool.value = toolId
}

function clampToolMenu() {
  const el = toolMenuRef.value
  const menu = toolMenu.value
  if (!el || !menu) return
  const pad = 8
  const maxX = Math.max(pad, window.innerWidth - el.offsetWidth - pad)
  const maxY = Math.max(pad, window.innerHeight - el.offsetHeight - pad)
  toolMenu.value = {
    ...menu,
    x: Math.min(Math.max(pad, menu.x), maxX),
    y: Math.min(Math.max(pad, menu.y), maxY)
  }
}

function openToolContextMenu(event, tool) {
  const anchor = event.currentTarget?.getBoundingClientRect?.()
  const keyboardOpen = event.clientX === 0 && event.clientY === 0
  toolMenu.value = {
    x: keyboardOpen && anchor ? anchor.left + 24 : event.clientX,
    y: keyboardOpen && anchor ? anchor.top + 24 : event.clientY,
    tool
  }
  nextTick(() => {
    clampToolMenu()
    toolMenuRef.value?.querySelector("button")?.focus({ preventScroll: true })
  })
}

function closeToolMenu() {
  if (toolMenu.value) toolMenu.value = null
}

function handleDocumentClick(event) {
  if (!toolMenu.value) return
  if (toolMenuRef.value?.contains(event.target)) return
  closeToolMenu()
}

function handleDocumentContextMenu(event) {
  if (!toolMenu.value) return
  if (toolMenuRef.value?.contains(event.target)) return
  if (
    event.target instanceof Element &&
    event.target.closest(".tools-view-tool")
  ) {
    return
  }
  closeToolMenu()
}

function handleDocumentKeydown(event) {
  if (event.key === "Escape" && toolMenu.value) closeToolMenu()
}

// 复用插件工作区既有详情弹窗，避免在工具列表重复实现。
async function openPluginWorkspace(action, pluginId) {
  activeTool.value = ""
  pluginViewMode.value = "manage"
  await nextTick()
  const workspace = pluginWorkspaceRef.value
  if (!workspace) return
  if (action === "detail") workspace.openDetail?.(pluginId)
}

async function disablePluginTool(tool) {
  if (toolActionPending.value) return
  toolActionPending.value = tool.id
  try {
    const res = await pluginApi.setEnabled({
      pluginId: tool.id,
      enabled: false
    })
    applyPluginRegistry(res)
    createMessage.success(`插件「${tool.label}」已禁用`)
  } catch (error) {
    createMessage.error(error?.message || "禁用插件失败")
  } finally {
    toolActionPending.value = ""
  }
}

async function confirmUninstallPluginTool() {
  const tool = pendingUninstallTool.value
  if (!tool || toolActionPending.value) return
  toolActionPending.value = tool.id
  try {
    const res = await pluginApi.uninstall({ pluginId: tool.id })
    applyPluginRegistry(res)
    if (activeTool.value === tool.id) activeTool.value = ""
    pendingUninstallTool.value = null
    createMessage.success(`插件「${tool.label}」已删除`)
  } catch (error) {
    createMessage.error(error?.message || "删除插件失败")
  } finally {
    toolActionPending.value = ""
  }
}

function runToolMenuAction(action) {
  const tool = toolMenu.value?.tool
  closeToolMenu()
  if (!tool) return
  if (action === "open") openTool(tool.id)
  else if (action === "detail") openPluginWorkspace("detail", tool.id)
  else if (action === "uninstall") pendingUninstallTool.value = tool
  else if (action === "disable") disablePluginTool(tool)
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
  window.removeEventListener("click", handleDocumentClick)
  window.removeEventListener("contextmenu", handleDocumentContextMenu)
  window.removeEventListener("keydown", handleDocumentKeydown)
  window.removeEventListener("resize", closeToolMenu)
  window.removeEventListener("blur", closeToolMenu)
  window.removeEventListener("scroll", closeToolMenu, true)
  emit("detail-change", false)
})
// 独立窗口等工具视图挂载完成后再显示，避免初始化时闪出工具列表。
onMounted(() => {
  unsubscribePlugins = pluginApi.onChanged(applyPluginRegistry)
  loadPlugins()
  window.addEventListener("click", handleDocumentClick)
  window.addEventListener("contextmenu", handleDocumentContextMenu)
  window.addEventListener("keydown", handleDocumentKeydown)
  window.addEventListener("resize", closeToolMenu)
  window.addEventListener("blur", closeToolMenu)
  window.addEventListener("scroll", closeToolMenu, true)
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
  // 与下方卡片列表右内边距保持一致，避免按钮右沿相对卡片突出。
  padding-right: 4px;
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
  justify-content: center;
  gap: 7px;
  height: 36px;
  padding: 0 14px;
  border: 1px solid var(--color-line-strong);
  border-radius: 8px;
  background: var(--color-panel);
  color: var(--color-text);
  cursor: pointer;
  font-size: var(--font-size-sm);
  line-height: 1;
  white-space: nowrap;
  transition:
    border-color 0.15s ease,
    background-color 0.15s ease,
    color 0.15s ease;

  svg {
    display: block;
    flex: none;
  }

  &:hover {
    border-color: var(--color-primary);
    background: var(--color-primary-soft);
    color: var(--color-primary);
  }
}

.tools-view-plugin-badge {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-width: 18px;
  height: 18px;
  padding: 0 6px;
  border-radius: 999px;
  background: var(--color-primary-soft);
  color: var(--color-primary);
  font-size: var(--font-size-xs);
  line-height: 1;
  font-variant-numeric: tabular-nums;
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
  // 悬浮时卡片上移 2px 并带外扩阴影，滚动容器需预留空间避免被上沿/两侧裁切；
  // 用负外边距抵消内边距，卡片与头部间距及列宽保持原样。
  margin: -14px -4px 0 -2px;
  padding: 14px 8px 14px 2px;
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
  width: 48px;
  height: 48px;
  flex: 0 0 48px;
  align-items: center;
  justify-content: center;
  border-radius: 12px;
  background: var(--tool-bg);
  color: var(--tool-color);
  overflow: hidden;
  margin-top: 1px;
  transition: transform 0.2s ease;

  img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }
}

.tools-view-tool:hover .tools-view-tool-icon {
  transform: scale(1.04);
}

.tools-view-tool-main {
  display: flex;
  min-width: 0;
  flex: 1;
  flex-direction: column;
  gap: 6px;
}

.tools-view-tool-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
}

.tools-view-tool-name {
  min-width: 0;
  overflow: hidden;
  color: var(--color-text);
  font-size: 16px;
  line-height: 1.3;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.tools-view-tool-meta-group {
  display: inline-flex;
  flex: none;
  align-items: center;
  gap: 6px;
}

.tools-view-tool-update {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 3px 8px 0;
  border: 1px solid var(--color-primary);
  border-radius: 6px;
  background: var(--color-primary-soft);
  color: var(--color-primary);
  font-size: 11px;
  line-height: 1.4;
  cursor: pointer;
  transition:
    background-color 0.15s ease,
    color 0.15s ease;

  &:hover {
    background: var(--color-primary-solid);
    color: #ffffff;

    .tools-view-tool-update-dot {
      background: #ffffff;
    }
  }

  .tools-view-tool-update-dot {
    width: 6px;
    height: 6px;
    flex: none;
    border-radius: 50%;
    background: var(--color-primary);
    transform: translateY(-1.5px);
  }
}

.tools-view-tool-meta {
  flex: none;
  display: inline-flex;
  align-items: center;
  // 上下内边距总量保持 4px；文字下移到视觉居中位置。
  padding: 4px 9px 0;
  border-radius: 6px;
  background: var(--tool-bg);
  color: var(--tool-color);
  font-size: 11.5px;
  line-height: 1.4;
}

.tools-view-tool-desc {
  display: -webkit-box;
  margin: 0;
  overflow: hidden;
  color: var(--color-text-muted);
  font-size: 13px;
  line-height: 1.5;
  -webkit-box-orient: vertical;
  -webkit-line-clamp: 2;
}

.tools-view-detail-page {
  .tools-view-detail-head {
    box-sizing: border-box;
    display: flex;
    flex: none;
    height: 44px;
    // 头部含 1px 下边框；底部留白 6px 时内容区 37px，可完整容纳 34px 按钮，
    // 避免按钮居中后上溢被页面 overflow:hidden 裁掉顶部边框与圆角。
    padding-bottom: 6px;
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
      // 15px 在 0.8 的 WebView 缩放下正好落到整数设备像素（12px），
      // 避免中文字形因分数度量在行盒内偏上。
      font-size: 15px;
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

        // 中文字形在行盒内略偏上，下移 1px 与左侧箭头图标视觉居中对齐。
        > span {
          position: relative;
          top: 1px;
        }
      }

      .tools-view-header-divider {
        width: 1px;
        height: 18px;
        flex: none;
        background: var(--color-line);
      }

      .tools-view-detail-name {
        // 与返回按钮文字同处一条视觉中线。
        position: relative;
        top: 1px;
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

.tool-context-menu {
  position: fixed;
  z-index: 90;
  display: flex;
  min-width: 172px;
  max-width: 240px;
  flex-direction: column;
  gap: 2px;
  padding: 5px;
  border: 1px solid var(--color-line);
  border-radius: 10px;
  background: var(--color-panel);
  box-shadow: var(--shadow-panel);
  font-size: var(--font-size-sm);
  line-height: 1;

  &__item {
    display: flex;
    width: 100%;
    height: 32px;
    align-items: center;
    gap: 8px;
    padding: 0 9px;
    border: 0;
    border-radius: 6px;
    background: transparent;
    color: var(--color-text);
    cursor: pointer;
    font-size: var(--font-size-sm);
    line-height: 1;
    text-align: left;
    white-space: nowrap;
    transition:
      background-color 0.12s ease,
      color 0.12s ease;

    svg {
      display: block;
      flex: none;
      color: var(--color-text-muted);
    }

    &:hover,
    &:focus-visible {
      background: var(--color-primary-soft);
      color: var(--color-primary);
      outline: none;

      svg {
        color: currentColor;
      }
    }

    &.is-danger {
      color: var(--color-danger);

      svg {
        color: currentColor;
      }

      &:hover,
      &:focus-visible {
        background: var(--color-danger-soft);
        color: var(--color-danger);
      }
    }
  }

  &__divider {
    height: 1px;
    margin: 3px 4px;
    background: var(--color-line);
  }
}
</style>
