<template>
  <section
    class="plugin-workspace"
    :class="{ 'plugin-workspace--modal-only': !mode }"
  >
    <PluginDetailModal
      v-if="activeDetail"
      :detail="activeDetail"
      :logo-url="activeDetailLogo"
      :download-state="downloads.get(activeDetail.id)"
      :pending="pendingPlugins.has(activeDetail.id)"
      :locked="pluginLocked(activeDetail.id)"
      :update-ignored="activeDetailUpdateIgnored"
      @close="closeDetail"
      @open-plugin="openInstalledPlugin(activeDetail.id)"
      @install-local="installLocal(activeDetail)"
      @install-remote="installRemote(activeDetail)"
      @pause-download="
        controlDownload(activeDetail.id, pluginApi.pauseDownload)
      "
      @cancel-download="
        controlDownload(activeDetail.id, pluginApi.cancelDownload)
      "
      @toggle-enabled="toggleEnabled(activeDetail)"
      @toggle-backup-permission="toggleBackupPermission(activeDetail)"
      @request-uninstall="requestUninstall(activeDetail.id)"
      @toggle-ignore-update="emit('toggle-ignore-update', $event)"
    />

    <BaseModal
      v-if="mode && showSourceSettings"
      class="plugin-confirm-modal"
      @close="showSourceSettings = false"
    >
      <template #header>
        <div class="plugin-confirm-header">
          <h2 class="plugin-confirm-title">插件仓库设置</h2>
          <button
            class="plugin-icon-btn"
            type="button"
            aria-label="关闭仓库设置"
            @click="showSourceSettings = false"
          >
            <X :size="18" aria-hidden="true" />
          </button>
        </div>
      </template>
      <div class="plugin-confirm-body">
        <p class="plugin-confirm-desc">
          管理插件源地址。默认官方源为内置只读项，不可删除；可添加更多远程 JSON
          地址{{ isDev ? "或本地目录" : "" }}。
        </p>

        <div class="plugin-source-list">
          <div
            v-for="src in pluginSources"
            :key="src.id"
            class="plugin-source-row"
            :class="{ 'is-active': activeSourceId === src.id }"
          >
            <div class="plugin-source-meta">
              <span class="plugin-source-name">{{ src.name }}</span>
              <span class="plugin-source-url">{{ src.url }}</span>
            </div>
            <div class="plugin-source-actions">
              <button
                class="plugin-btn"
                type="button"
                @click="selectPluginSource(src.id)"
              >
                <span>{{
                  activeSourceId === src.id ? "当前源" : "设为当前"
                }}</span>
              </button>
              <button
                v-if="!src.builtin"
                class="plugin-icon-btn"
                type="button"
                title="删除自定义源"
                aria-label="删除自定义源"
                @click="removePluginSource(src.id)"
              >
                <Trash2 :size="15" />
              </button>
            </div>
          </div>
        </div>

        <div class="plugin-config-bar">
          <input
            v-model.trim="newSourceName"
            class="plugin-input"
            type="text"
            placeholder="源名称（如：内网镜像）"
          />
          <input
            v-model.trim="newSourceUrl"
            class="plugin-input"
            type="text"
            :placeholder="
              isDev
                ? '远程 catalog.json URL 或本地目录路径'
                : '远程 catalog.json URL'
            "
          />
          <button
            v-if="isDev"
            class="plugin-btn"
            type="button"
            :disabled="configPending"
            @click="pickNewSourceDir"
          >
            <FolderOpen :size="15" />
            <span>浏览</span>
          </button>
          <button
            class="plugin-btn is-primary"
            type="button"
            @click="addPluginSource"
          >
            <Plus :size="15" />
            <span>添加</span>
          </button>
        </div>
      </div>
      <div class="plugin-confirm-footer">
        <button
          class="plugin-btn"
          type="button"
          @click="showSourceSettings = false"
        >
          <span>关闭</span>
        </button>
        <button
          class="plugin-btn is-primary"
          type="button"
          :disabled="configPending"
          @click="saveSourcesConfig"
        >
          <span>保存设置</span>
        </button>
      </div>
    </BaseModal>

    <PluginUninstallModal
      v-if="pendingUninstallPlugin"
      :plugin-name="pendingUninstallPlugin.name"
      :pending="pluginLocked(pendingUninstallPlugin.id)"
      @close="confirmUninstallId = ''"
      @confirm="uninstallPlugin(pendingUninstallPlugin.id)"
    />

    <header v-if="mode" class="plugin-head">
      <div class="plugin-head-left">
        <button class="plugin-back-btn" type="button" @click="$emit('back')">
          <ArrowLeft :size="15" aria-hidden="true" />
          <span class="plugin-back-label">工具中心</span>
        </button>
        <span class="plugin-head-divider" aria-hidden="true" />
        <nav class="plugin-mode-tabs" aria-label="插件中心视图">
          <button
            class="plugin-mode-tab"
            :class="{ 'is-active': mode === 'catalog' }"
            type="button"
            @click="$emit('switch-mode', 'catalog')"
          >
            <Store :size="15" aria-hidden="true" />
            <span class="plugin-tab-label">插件仓库</span>
            <span v-if="catalogEntries.length" class="plugin-tab-badge">
              <span class="plugin-tab-badge__text">{{
                catalogEntries.length
              }}</span>
            </span>
          </button>
          <button
            class="plugin-mode-tab"
            :class="{ 'is-active': mode !== 'catalog' }"
            type="button"
            @click="$emit('switch-mode', 'manage')"
          >
            <SlidersHorizontal :size="15" aria-hidden="true" />
            <span class="plugin-tab-label">已安装</span>
            <span class="plugin-tab-badge">
              <span class="plugin-tab-badge__text">{{ installed.length }}</span>
            </span>
          </button>
        </nav>
      </div>

      <div class="plugin-head-actions">
        <button
          v-if="mode === 'catalog'"
          class="plugin-icon-btn"
          type="button"
          title="刷新插件仓库"
          aria-label="刷新插件仓库"
          :disabled="catalogLoading"
          @click="loadCatalog(catalogSource)"
        >
          <RefreshCw :size="15" :class="{ 'is-spinning': catalogLoading }" />
        </button>

        <button class="plugin-btn" type="button" @click="$emit('import-zip')">
          <FolderArchive :size="15" />
          <span>导入 ZIP</span>
        </button>

        <button
          v-if="mode === 'catalog'"
          class="plugin-btn"
          type="button"
          title="仓库设置"
          aria-label="仓库设置"
          @click="openSourceSettings"
        >
          <Settings :size="15" />
          <span>设置</span>
        </button>
      </div>
    </header>

    <div
      v-if="isDev && mode === 'catalog' && showCatalogConfig"
      class="plugin-config-bar"
    >
      <span class="plugin-config-label">本地仓库目录</span>
      <input
        v-model.trim="localCatalogDir"
        class="plugin-input"
        type="text"
        placeholder="例如：D:\MyselfObject\monkey-thief-plugin-catalog"
      />
      <button
        class="plugin-btn"
        type="button"
        :disabled="configPending"
        @click="pickLocalCatalogDir"
      >
        <FolderOpen :size="15" />
        <span>浏览</span>
      </button>
      <button
        class="plugin-btn is-primary"
        type="button"
        :disabled="configPending"
        @click="saveConfig"
      >
        <span>保存</span>
      </button>
      <button
        class="plugin-icon-btn"
        type="button"
        aria-label="收起目录配置"
        @click="showCatalogConfig = false"
      >
        <X :size="15" />
      </button>
    </div>

    <div v-if="mode && showToolbar" class="plugin-toolbar">
      <div class="plugin-search-box">
        <Search :size="15" class="plugin-search-icon" aria-hidden="true" />
        <input
          v-model.trim="activeQuery"
          class="plugin-search-input"
          type="text"
          :placeholder="
            mode === 'catalog'
              ? '搜索插件名称、ID、标签或描述'
              : '搜索已安装插件名称、ID、标签或描述'
          "
        />
        <button
          v-if="activeQuery"
          class="plugin-search-clear"
          type="button"
          aria-label="清空搜索"
          @click="activeQuery = ''"
        >
          <X :size="14" />
        </button>
      </div>

      <div class="plugin-toolbar-right">
        <span v-if="activeDownloadCount > 0" class="plugin-download-pill">
          <Download :size="13" aria-hidden="true" />
          <span>{{ activeDownloadCount }} 项下载中</span>
        </span>
        <span
          v-else-if="mode !== 'catalog' && installed.length"
          class="plugin-summary-text"
        >
          已启用 {{ enabledCount }} / {{ installed.length }}
        </span>

        <div class="plugin-filter-pills">
          <button
            v-for="tab in activeFilterOptions"
            :key="tab.value"
            class="plugin-filter-pill"
            :class="{ 'is-active': activeFilter === tab.value }"
            type="button"
            @click="activeFilter = tab.value"
          >
            <span>{{ tab.label }}</span>
            <span class="plugin-filter-count">{{ tab.count }}</span>
          </button>
        </div>
      </div>
    </div>

    <p v-if="mode === 'catalog' && catalogError" class="plugin-error-banner">
      {{ catalogError }}
    </p>
    <p
      v-else-if="mode === 'catalog' && catalogNotice"
      class="plugin-notice-banner"
      role="status"
    >
      {{ catalogNotice }}
    </p>

    <div v-if="mode" class="plugin-content-wrap">
      <div
        v-if="mode === 'catalog' && catalogLoading && catalogEntries.length"
        class="plugin-loading-mask"
        role="status"
        aria-live="polite"
      >
        <RefreshCw :size="18" class="is-spinning" />
        <span>正在刷新插件仓库……</span>
      </div>

      <template v-if="mode === 'catalog'">
        <div
          v-if="catalogLoading && !catalogEntries.length"
          class="plugin-empty"
        >
          <RefreshCw :size="22" class="is-spinning" />
          <p class="plugin-empty-title">正在读取插件仓库……</p>
        </div>
        <div v-else-if="!catalogEntries.length" class="plugin-empty">
          <Store :size="28" class="plugin-empty-icon" aria-hidden="true" />
          <p class="plugin-empty-title">插件仓库为空</p>
          <p class="plugin-empty-desc">
            {{
              catalogSource === "remote"
                ? isDev
                  ? "暂无包含 ZIP 安装包的已发布插件，也可以配置本地插件仓库或直接导入 ZIP。"
                  : "暂无包含 ZIP 安装包的已发布插件，也可以直接导入 ZIP。"
                : "可在上方「仓库目录」中设置本地插件仓库目录，或切换到「远程仓库」。"
            }}
          </p>
          <div
            v-if="isDev || catalogSource !== 'remote'"
            class="plugin-empty-actions"
          >
            <button
              v-if="isDev"
              class="plugin-btn"
              type="button"
              @click="showCatalogConfig = true"
            >
              <FolderOpen :size="15" />
              <span>配置本地目录</span>
            </button>
            <button
              v-if="catalogSource !== 'remote'"
              class="plugin-btn is-primary"
              type="button"
              @click="loadCatalog('remote')"
            >
              <span>切换远程仓库</span>
            </button>
          </div>
        </div>
        <div v-else-if="!filteredCatalogEntries.length" class="plugin-empty">
          <Search :size="26" class="plugin-empty-icon" aria-hidden="true" />
          <p class="plugin-empty-title">没有匹配的插件</p>
          <p class="plugin-empty-desc">请尝试调整搜索关键词或切换状态筛选。</p>
          <button class="plugin-btn" type="button" @click="resetCatalogFilters">
            <span>重置筛选</span>
          </button>
        </div>
        <div v-else class="plugin-grid">
          <PluginCard
            v-for="item in filteredCatalogEntries"
            :key="item.id"
            :item="item"
            mode="catalog"
            :logo-url="getPluginLogoUrl(item)"
            :catalog-source="catalogSource"
            :installed-enabled="Boolean(installedById.get(item.id)?.enabled)"
            :has-update="hasUpdate(item)"
            :download-state="downloads.get(item.id)"
            :pending="pendingPlugins.has(item.id)"
            :locked="pluginLocked(item.id)"
            @open-detail="openDetail(item.id)"
            @open-plugin="$emit('open-plugin', item.id)"
            @install-local="installLocal(item)"
            @install-remote="installRemote(item)"
            @pause-download="controlDownload(item.id, pluginApi.pauseDownload)"
            @cancel-download="
              controlDownload(item.id, pluginApi.cancelDownload)
            "
            @request-uninstall="requestUninstall(item.id)"
          />
        </div>
      </template>

      <template v-else>
        <div v-if="!installed.length" class="plugin-empty">
          <Blocks :size="28" class="plugin-empty-icon" aria-hidden="true" />
          <p class="plugin-empty-title">暂未安装任何插件</p>
          <p class="plugin-empty-desc">
            可前往「插件仓库」挑选安装，或点击右上角「导入 ZIP」安装本地插件包。
          </p>
          <div class="plugin-empty-actions">
            <button
              class="plugin-btn is-primary"
              type="button"
              @click="$emit('switch-mode', 'catalog')"
            >
              <Store :size="15" />
              <span>浏览插件仓库</span>
            </button>
            <button
              class="plugin-btn"
              type="button"
              @click="$emit('import-zip')"
            >
              <FolderArchive :size="15" />
              <span>导入 ZIP</span>
            </button>
          </div>
        </div>
        <div v-else-if="!filteredInstalled.length" class="plugin-empty">
          <Search :size="26" class="plugin-empty-icon" aria-hidden="true" />
          <p class="plugin-empty-title">没有匹配的已安装插件</p>
          <p class="plugin-empty-desc">
            请尝试调整搜索关键词或切换启用状态筛选。
          </p>
          <button class="plugin-btn" type="button" @click="resetManageFilters">
            <span>重置筛选</span>
          </button>
        </div>
        <div v-else class="plugin-grid">
          <PluginCard
            v-for="item in filteredInstalled"
            :key="item.id"
            :item="item"
            mode="manage"
            :logo-url="getPluginLogoUrl(item)"
            :download-state="downloads.get(item.id)"
            :pending="pendingPlugins.has(item.id)"
            :locked="pluginLocked(item.id)"
            @open-detail="openDetail(item.id)"
            @open-plugin="$emit('open-plugin', item.id)"
            @install-remote="installRemote(item)"
            @pause-download="controlDownload(item.id, pluginApi.pauseDownload)"
            @cancel-download="
              controlDownload(item.id, pluginApi.cancelDownload)
            "
            @toggle-enabled="toggleEnabled(item)"
            @request-uninstall="requestUninstall(item.id)"
          />
        </div>
      </template>
    </div>
  </section>
</template>

<script setup>
import { computed, onMounted, onUnmounted, reactive, ref, watch } from "vue"
import {
  ArrowLeft,
  Blocks,
  Download,
  FolderArchive,
  FolderOpen,
  Plus,
  RefreshCw,
  Search,
  Settings,
  SlidersHorizontal,
  Store,
  Trash2,
  X
} from "lucide-vue-next"
import { pluginApi, systemApi } from "@/api"
import BaseModal from "@/components/BaseModal.vue"
import { getPluginLogoUrl } from "@/features/tools/constant"
import { compareVersions, isNewerVersion } from "@/features/tools/version"
import { createMessage } from "@/utils/message"
import PluginCard from "./PluginCard.vue"
import PluginDetailModal from "./PluginDetailModal.vue"
import PluginUninstallModal from "./PluginUninstallModal.vue"

const props = defineProps({
  // 空模式对应工具中心，仅提供插件详情和操作弹窗。
  mode: { type: String, default: "catalog" },
  installed: { type: Array, default: () => [] },
  config: { type: Object, default: () => ({}) },
  initialCatalog: { type: Array, default: () => [] },
  ignoredUpdates: { type: Object, default: () => ({}) }
})

const emit = defineEmits([
  "back",
  "changed",
  "open-plugin",
  "switch-mode",
  "import-zip",
  "catalog-change",
  "toggle-ignore-update"
])

const isDev = import.meta.env.DEV
const selectedPluginId = ref("")
// 本地目录仅用于本地开发调试，生产构建中不读取、不展示。
const localCatalogDir = ref(isDev ? props.config?.localCatalogDir || "" : "")
// 目录配置默认折叠，避免未配置本地仓库时占用首屏空间。
const showCatalogConfig = ref(false)
const catalogQuery = ref("")
const catalogFilter = ref("all")
const manageQuery = ref("")
const manageFilter = ref("all")
const catalogSource = ref(
  isDev && props.config?.localCatalogDir ? "local" : "remote"
)
const catalogPlugins = ref([...props.initialCatalog])
const catalogLoading = ref(false)
const catalogError = ref("")
const catalogNotice = ref("")
const configPending = ref(false)
const pendingPlugins = reactive(new Set())
const downloads = reactive(new Map())
const downloadRevisions = new Map()
const confirmUninstallId = ref("")
const showSourceSettings = ref(false)
const newSourceName = ref("")
const newSourceUrl = ref("")
const SOURCE_STORAGE_KEY = "mt.plugin.catalog.sources.v1"
const DEFAULT_OFFICIAL_SOURCE = {
  id: "official-cloudflare",
  name: "官方仓库",
  url: props.config?.remoteCatalogUrl || "默认官方源（内置不可删除）",
  kind: "remote",
  builtin: true
}

function loadSavedSources() {
  const list = [DEFAULT_OFFICIAL_SOURCE]
  try {
    const raw = globalThis.localStorage?.getItem(SOURCE_STORAGE_KEY)
    const parsed = raw ? JSON.parse(raw) : []
    if (Array.isArray(parsed)) {
      for (const item of parsed) {
        if (!item?.url || item.id === DEFAULT_OFFICIAL_SOURCE.id) continue
        if (!isDev && item.kind === "local") continue
        list.push({
          id: String(item.id || `custom-${Date.now()}`),
          name: String(item.name || "自定义源"),
          url: String(item.url),
          kind: item.kind === "local" ? "local" : "remote",
          builtin: false
        })
      }
    }
  } catch {
    // 忽略本地存储读取异常，回退到默认官方源
  }
  if (isDev && props.config?.localCatalogDir) {
    const exists = list.some(
      (s) => s.kind === "local" && s.url === props.config.localCatalogDir
    )
    if (!exists) {
      list.push({
        id: "local-catalog",
        name: "本地插件仓库",
        url: props.config.localCatalogDir,
        kind: "local",
        builtin: false
      })
    }
  }
  return list
}

const pluginSources = ref(loadSavedSources())
const activeSourceId = ref(
  isDev && props.config?.localCatalogDir
    ? pluginSources.value.find((s) => s.kind === "local")?.id ||
        DEFAULT_OFFICIAL_SOURCE.id
    : DEFAULT_OFFICIAL_SOURCE.id
)
const activeSource = computed(
  () =>
    pluginSources.value.find((s) => s.id === activeSourceId.value) ||
    DEFAULT_OFFICIAL_SOURCE
)

function persistSources() {
  try {
    const customOnly = pluginSources.value.filter((s) => !s.builtin)
    globalThis.localStorage?.setItem(
      SOURCE_STORAGE_KEY,
      JSON.stringify(customOnly)
    )
  } catch {
    // 忽略存储写入异常
  }
}

function openSourceSettings() {
  pluginSources.value = loadSavedSources()
  if (!pluginSources.value.some((s) => s.id === activeSourceId.value)) {
    activeSourceId.value = DEFAULT_OFFICIAL_SOURCE.id
  }
  showSourceSettings.value = true
}

function selectPluginSource(id) {
  if (!pluginSources.value.some((s) => s.id === id)) return
  activeSourceId.value = id
}

async function pickNewSourceDir() {
  if (!isDev) return
  try {
    const dir = await systemApi.selectDirectory({
      title: "选择本地插件仓库目录",
      defaultPath: localCatalogDir.value || undefined
    })
    if (dir) {
      newSourceUrl.value = dir
      if (!newSourceName.value) newSourceName.value = "本地插件仓库"
    }
  } catch (error) {
    createMessage.error(error?.message || "选择目录失败")
  }
}

function addPluginSource() {
  const url = newSourceUrl.value.trim()
  if (!url) {
    createMessage.error(
      isDev
        ? "请输入远程 catalog.json 地址或本地目录路径"
        : "请输入远程 catalog.json 地址"
    )
    return
  }
  const isRemote = /^https?:\/\//i.test(url)
  if (!isRemote && !isDev) {
    createMessage.error("请输入 http(s) 开头的远程 catalog.json 地址")
    return
  }
  const kind = isRemote ? "remote" : "local"
  const name =
    newSourceName.value.trim() || (isRemote ? "远程插件源" : "本地插件源")
  if (pluginSources.value.some((s) => s.url === url)) {
    createMessage.error("该插件地址已存在")
    return
  }
  pluginSources.value.push({
    id: `${kind}-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
    name,
    url,
    kind,
    builtin: false
  })
  newSourceName.value = ""
  newSourceUrl.value = ""
  persistSources()
}

function removePluginSource(id) {
  const target = pluginSources.value.find((s) => s.id === id)
  if (!target || target.builtin) return
  pluginSources.value = pluginSources.value.filter((s) => s.id !== id)
  if (activeSourceId.value === id) {
    activeSourceId.value = DEFAULT_OFFICIAL_SOURCE.id
  }
  persistSources()
}

async function saveSourcesConfig() {
  if (configPending.value) return
  configPending.value = true
  try {
    persistSources()
    const current = activeSource.value
    const useLocal = isDev && current.kind === "local"
    const nextLocalDir = useLocal ? current.url : ""
    localCatalogDir.value = nextLocalDir
    const res = await pluginApi.saveConfig({
      localCatalogDir: nextLocalDir
    })
    emit("changed", res)
    showSourceSettings.value = false
    createMessage.success(`已切换到插件源：${current.name}`)
    await loadCatalog(useLocal ? "local" : "remote")
  } catch (error) {
    createMessage.error(error?.message || "保存仓库设置失败")
  } finally {
    configPending.value = false
  }
}
let catalogRequest = 0
let unsubscribeProgress
let unmounted = false

const installedById = computed(
  () => new Map(props.installed.map((item) => [item.id, item]))
)
const enabledCount = computed(
  () => props.installed.filter((item) => item.enabled).length
)
const activeDownloadCount = computed(() => downloads.size)

const activeQuery = computed({
  get: () =>
    props.mode === "catalog" ? catalogQuery.value : manageQuery.value,
  set: (value) => {
    if (props.mode === "catalog") catalogQuery.value = value
    else manageQuery.value = value
  }
})

const activeFilter = computed({
  get: () =>
    props.mode === "catalog" ? catalogFilter.value : manageFilter.value,
  set: (value) => {
    if (props.mode === "catalog") catalogFilter.value = value
    else manageFilter.value = value
  }
})

const showToolbar = computed(() =>
  props.mode === "catalog"
    ? catalogEntries.value.length > 0 || Boolean(catalogQuery.value)
    : props.installed.length > 0 || Boolean(manageQuery.value)
)

const catalogEntries = computed(() => {
  const hiddenIds = new Set(
    catalogPlugins.value
      .filter(
        (item) =>
          item && (item.hiddenInTools || item.builtin || item.kind === "asset")
      )
      .map((item) => item.id)
  )
  const entries = new Map(
    catalogPlugins.value
      .filter((item) => item && !hiddenIds.has(item.id))
      .map((item) => [item.id, item])
  )
  for (const [id, download] of downloads) {
    if (entries.has(id) || hiddenIds.has(id)) continue
    const installed = installedById.value.get(id)
    if (
      installed &&
      (installed.hiddenInTools ||
        installed.builtin ||
        installed.kind === "asset")
    ) {
      continue
    }
    entries.set(id, {
      id,
      name: installed?.name || id,
      version: download.version || installed?.version,
      description: installed?.description,
      tags: installed?.tags,
      downloadOnly: true
    })
  }
  return Array.from(entries.values(), (entry) => {
    const installed = installedById.value.get(entry.id)
    return {
      ...entry,
      installed: Boolean(installed),
      installedVersion: installed?.version
    }
  })
})

function hasUpdate(item) {
  return Boolean(
    item?.installed &&
    item?.version &&
    item?.installedVersion &&
    isNewerVersion(item.version, item.installedVersion)
  )
}

function matchesQuery(item, rawQuery) {
  const query = rawQuery.trim().toLowerCase()
  if (!query) return true
  const tags = Array.isArray(item.tags) ? item.tags.join(" ") : ""
  const text = `${item.name || ""} ${item.id || ""} ${item.description || ""} ${tags}`
  return text.toLowerCase().includes(query)
}

const catalogFilterOptions = computed(() => {
  const list = catalogEntries.value
  return [
    { label: "全部", value: "all", count: list.length },
    {
      label: "未安装",
      value: "uninstalled",
      count: list.filter((item) => !item.installed).length
    },
    {
      label: "已安装",
      value: "installed",
      count: list.filter((item) => item.installed).length
    },
    {
      label: "可更新",
      value: "update",
      count: list.filter((item) => hasUpdate(item)).length
    }
  ]
})

const manageFilterOptions = computed(() => {
  const list = props.installed
  return [
    { label: "全部", value: "all", count: list.length },
    {
      label: "已启用",
      value: "enabled",
      count: list.filter((item) => item.enabled).length
    },
    {
      label: "已禁用",
      value: "disabled",
      count: list.filter((item) => !item.enabled).length
    }
  ]
})

const activeFilterOptions = computed(() =>
  props.mode === "catalog"
    ? catalogFilterOptions.value
    : manageFilterOptions.value
)

const filteredCatalogEntries = computed(() =>
  catalogEntries.value.filter((item) => {
    if (!matchesQuery(item, catalogQuery.value)) return false
    if (catalogFilter.value === "installed") return item.installed
    if (catalogFilter.value === "uninstalled") return !item.installed
    if (catalogFilter.value === "update") return hasUpdate(item)
    return true
  })
)

const filteredInstalled = computed(() =>
  props.installed.filter((item) => {
    if (!matchesQuery(item, manageQuery.value)) return false
    if (manageFilter.value === "enabled") return item.enabled
    if (manageFilter.value === "disabled") return !item.enabled
    return true
  })
)

function resetCatalogFilters() {
  catalogQuery.value = ""
  catalogFilter.value = "all"
}

function resetManageFilters() {
  manageQuery.value = ""
  manageFilter.value = "all"
}

const activeDetail = computed(() => {
  const id = selectedPluginId.value
  if (!id) return null
  const installedItem = installedById.value.get(id)
  const catalogItem = catalogEntries.value.find((item) => item.id === id)
  if (!installedItem && !catalogItem) return null

  return {
    id,
    name: installedItem?.name || catalogItem?.name || id,
    description: installedItem?.description || catalogItem?.description || "",
    version: installedItem?.version || catalogItem?.version || "0.0.0",
    iconUrl: installedItem?.iconUrl || catalogItem?.iconUrl || "",
    tags: installedItem?.tags || catalogItem?.tags || [],
    catalogVersion: catalogItem?.version || "",
    installedVersion: installedItem?.version || "",
    apiVersion: installedItem?.apiVersion || catalogItem?.apiVersion || 1,
    minAppVersion:
      installedItem?.minAppVersion || catalogItem?.minAppVersion || "",
    permissions: installedItem?.permissions || catalogItem?.permissions || [],
    backupRequested: Boolean(
      installedItem?.backupRequested || installedItem?.backup
    ),
    backupGranted: Boolean(installedItem?.backupGranted),
    backupEnabled: Boolean(installedItem?.backupEnabled),
    releaseTag: catalogItem?.releaseTag || "",
    changelog: catalogItem?.changelog || "",
    changelogHistory: Array.isArray(catalogItem?.changelogHistory)
      ? catalogItem.changelogHistory
      : [],
    downloadUrl: catalogItem?.downloadUrl || "",
    sha256: catalogItem?.sha256 || "",
    size: catalogItem?.size,
    localReady: Boolean(catalogItem?.localReady),
    canInstallLocal: Boolean(
      isDev &&
      catalogItem &&
      !catalogItem.downloadOnly &&
      catalogSource.value === "local"
    ),
    installed: Boolean(installedItem),
    enabled: Boolean(installedItem?.enabled),
    source: installedItem?.source || (catalogItem ? catalogSource.value : ""),
    installedAt: installedItem?.installedAt || 0
  }
})

const activeDetailLogo = computed(() =>
  activeDetail.value ? getPluginLogoUrl(activeDetail.value) : ""
)

const activeDetailUpdateIgnored = computed(() => {
  const detail = activeDetail.value
  const ignored = detail ? props.ignoredUpdates[detail.id] : ""
  return Boolean(
    ignored &&
    detail?.catalogVersion &&
    compareVersions(detail.catalogVersion, ignored) <= 0
  )
})

const pendingUninstallPlugin = computed(() => {
  const id = confirmUninstallId.value
  if (!id) return null
  return (
    installedById.value.get(id) ||
    catalogEntries.value.find((item) => item.id === id) || { id, name: id }
  )
})

watch(
  () => props.mode,
  (next, previous) => {
    closeDetail()
    showSourceSettings.value = false
    if (next === "catalog" && (!previous || !catalogPlugins.value.length)) {
      loadCatalog(isDev && localCatalogDir.value ? "local" : "remote")
    }
  }
)

watch(
  () => props.config?.localCatalogDir,
  (next) => {
    if (!isDev) return
    if (typeof next === "string" && next !== localCatalogDir.value) {
      localCatalogDir.value = next
    }
  }
)

watch(
  () => props.initialCatalog,
  (next) => {
    if (!catalogPlugins.value.length && Array.isArray(next) && next.length) {
      catalogPlugins.value = [...next]
    }
  }
)

function openDetail(pluginId) {
  selectedPluginId.value = pluginId
  confirmUninstallId.value = ""
  if (!catalogPlugins.value.length && !catalogLoading.value) {
    loadCatalog(isDev && localCatalogDir.value ? "local" : "remote")
  }
}

// 工具中心操作与插件仓库共享状态及下载互斥检查。
defineExpose({ openDetail, disablePlugin, requestUninstall })

function disablePlugin(pluginId) {
  const item = installedById.value.get(pluginId)
  if (item?.enabled) return toggleEnabled(item)
}

function requestUninstall(pluginId) {
  if (!installedById.value.has(pluginId) || pluginLocked(pluginId)) return
  confirmUninstallId.value = pluginId
}

function closeDetail() {
  selectedPluginId.value = ""
  confirmUninstallId.value = ""
}

function openInstalledPlugin(pluginId) {
  closeDetail()
  emit("open-plugin", pluginId)
}

function handleDetailKeydown(event) {
  if (event.key !== "Escape") return
  if (confirmUninstallId.value) {
    confirmUninstallId.value = ""
    return
  }
  if (activeDetail.value) closeDetail()
}

async function pickLocalCatalogDir() {
  if (!isDev) return
  try {
    const dir = await systemApi.selectDirectory({
      title: "选择 monkey-thief-plugin-catalog 目录",
      defaultPath: localCatalogDir.value || undefined
    })
    if (dir) {
      localCatalogDir.value = dir
      await saveConfig()
    }
  } catch (error) {
    createMessage.error(error?.message || "选择目录失败")
  }
}

async function saveConfig() {
  if (!isDev || configPending.value) return
  configPending.value = true
  try {
    const res = await pluginApi.saveConfig({
      localCatalogDir: localCatalogDir.value
    })
    emit("changed", res)
    createMessage.success("插件仓库配置已保存")
    showCatalogConfig.value = false
    if (localCatalogDir.value) await loadCatalog("local")
  } catch (error) {
    createMessage.error(error?.message || "保存配置失败")
  } finally {
    configPending.value = false
  }
}

async function loadCatalog(source = "auto") {
  const requestId = ++catalogRequest
  catalogLoading.value = true
  catalogError.value = ""
  catalogNotice.value = ""
  const actualSource = !isDev && source === "local" ? "remote" : source
  try {
    const res = await pluginApi.catalog({
      source: actualSource,
      localCatalogDir: isDev ? localCatalogDir.value || undefined : undefined
    })
    if (requestId !== catalogRequest) return
    catalogSource.value = res.source || source
    catalogPlugins.value = res.plugins || []
    catalogNotice.value = res.notice || ""
    emit("catalog-change", catalogPlugins.value)
  } catch (error) {
    if (requestId !== catalogRequest) return
    catalogPlugins.value = []
    catalogError.value = errorMessage(error, "加载插件仓库失败")
  } finally {
    if (requestId === catalogRequest) catalogLoading.value = false
  }
}

function errorMessage(error, fallback) {
  return (typeof error === "string" ? error : error?.message) || fallback
}

function pluginLocked(id) {
  return (
    pendingPlugins.has(id) ||
    [
      "downloading",
      "pausing",
      "cancelling",
      "verifying",
      "installing"
    ].includes(downloads.get(id)?.status)
  )
}

function applyDownloadState(state) {
  if (!state?.pluginId) return
  if (state.status === "completed" || state.status === "cancelled") {
    downloads.delete(state.pluginId)
  } else {
    downloads.set(state.pluginId, state)
  }
}

function handleDownloadProgress(state) {
  if (!state?.pluginId) return
  const id = state.pluginId
  const name =
    installedById.value.get(id)?.name ||
    catalogPlugins.value.find((item) => item.id === id)?.name ||
    id
  downloadRevisions.set(id, (downloadRevisions.get(id) || 0) + 1)
  applyDownloadState(state)
  if (state.status === "completed") {
    createMessage.success(`已安装插件「${name}」`)
  }
}

async function installLocal(item) {
  if (!isDev || pluginLocked(item.id)) return
  pendingPlugins.add(item.id)
  try {
    const res = await pluginApi.installLocal({
      pluginId: item.id,
      localCatalogDir: localCatalogDir.value || undefined
    })
    emit("changed", res)
    createMessage.success(`已安装插件「${item.name}」`)
    await loadCatalog("local")
  } catch (error) {
    createMessage.error(error?.message || "本地安装失败")
  } finally {
    pendingPlugins.delete(item.id)
  }
}

async function installRemote(item) {
  if (pluginLocked(item.id)) return
  const previous = downloads.get(item.id)
  // 用断点记录中的地址和版本恢复，避免目录更新后续传到不同的包。
  const downloadUrl = previous?.downloadUrl || item.downloadUrl
  if (!downloadUrl) return
  pendingPlugins.add(item.id)
  const revision = downloadRevisions.get(item.id)
  try {
    const res = await pluginApi.installRemote({
      pluginId: item.id,
      version: previous
        ? previous.version
        : item.catalogVersion || item.version,
      downloadUrl,
      sha256: previous ? previous.sha256 : item.sha256,
      totalBytes: previous ? previous.totalBytes : item.size
    })
    if (revision === downloadRevisions.get(item.id)) {
      applyDownloadState(res?.download)
    }
  } catch (error) {
    createMessage.error(errorMessage(error, "启动远程下载失败"))
  } finally {
    pendingPlugins.delete(item.id)
  }
}

async function controlDownload(pluginId, action) {
  if (pendingPlugins.has(pluginId)) return
  pendingPlugins.add(pluginId)
  const revision = downloadRevisions.get(pluginId)
  try {
    const res = await action({ pluginId })
    if (revision === downloadRevisions.get(pluginId)) {
      applyDownloadState(res?.download)
    }
  } catch (error) {
    createMessage.error(errorMessage(error, "下载操作失败"))
  } finally {
    pendingPlugins.delete(pluginId)
  }
}

async function toggleEnabled(item) {
  if (pluginLocked(item.id)) return
  pendingPlugins.add(item.id)
  try {
    const res = await pluginApi.setEnabled({
      pluginId: item.id,
      enabled: !item.enabled
    })
    emit("changed", res)
    createMessage.success(item.enabled ? "插件已禁用" : "插件已启用")
  } catch (error) {
    createMessage.error(error?.message || "切换插件状态失败")
  } finally {
    pendingPlugins.delete(item.id)
  }
}

async function toggleBackupPermission(item) {
  if (pluginLocked(item.id) || !item.backupRequested) return
  pendingPlugins.add(item.id)
  try {
    const res = await pluginApi.setBackupPermission({
      pluginId: item.id,
      granted: !item.backupGranted
    })
    emit("changed", res)
    createMessage.success(
      item.backupGranted ? "已撤销插件备份权限" : "已授予插件备份权限"
    )
  } catch (error) {
    createMessage.error(error?.message || "更新插件备份权限失败")
  } finally {
    pendingPlugins.delete(item.id)
  }
}

async function uninstallPlugin(pluginId) {
  if (pluginLocked(pluginId)) return
  pendingPlugins.add(pluginId)
  try {
    const res = await pluginApi.uninstall({ pluginId })
    emit("changed", res)
    confirmUninstallId.value = ""
    createMessage.success("插件已删除")
    if ((props.mode || selectedPluginId.value) && catalogPlugins.value.length) {
      await loadCatalog(catalogSource.value)
    }
    if (
      selectedPluginId.value === pluginId &&
      !catalogPlugins.value.some((item) => item.id === pluginId)
    ) {
      selectedPluginId.value = ""
    }
  } catch (error) {
    createMessage.error(error?.message || "删除插件失败")
  } finally {
    pendingPlugins.delete(pluginId)
  }
}

async function observeDownloads() {
  try {
    const stop = await pluginApi.onDownloadProgress(handleDownloadProgress)
    if (unmounted) {
      stop()
      return
    }
    unsubscribeProgress = stop
    const revisions = new Map(downloadRevisions)
    const response = await pluginApi.downloadStates()
    if (unmounted) return
    for (const [id, state] of Object.entries(response.downloads || {})) {
      if (revisions.get(id) === downloadRevisions.get(id)) {
        applyDownloadState(state)
      }
    }
  } catch (error) {
    if (!unmounted && globalThis.__TAURI_INTERNALS__) {
      createMessage.error(errorMessage(error, "读取插件下载状态失败"))
    }
  }
}

onMounted(() => {
  window.addEventListener("keydown", handleDetailKeydown)
  observeDownloads()
  if (props.mode === "catalog") {
    loadCatalog(isDev && localCatalogDir.value ? "local" : "remote")
  }
})

onUnmounted(() => {
  window.removeEventListener("keydown", handleDetailKeydown)
  unmounted = true
  unsubscribeProgress?.()
})
</script>

<style scoped lang="less">
.plugin-workspace {
  // 工具中心模式不占据列表布局空间，仅渲染固定定位的弹窗。
  &.plugin-workspace--modal-only {
    display: contents;
  }

  .plugin-source-list {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin: 12px 0;
  }

  .plugin-source-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 10px 12px;
    border: 1px solid var(--color-line);
    border-radius: 10px;
    background: var(--color-panel-soft);

    &.is-active {
      border-color: var(--color-primary);
      background: var(--color-panel);
    }
  }

  .plugin-source-meta {
    display: flex;
    min-width: 0;
    flex-direction: column;
    gap: 2px;
  }

  .plugin-source-name {
    color: var(--color-text);
    font-size: var(--font-size-sm);
  }

  .plugin-source-url {
    overflow: hidden;
    color: var(--color-text-muted);
    font-size: var(--font-size-xs);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .plugin-source-actions {
    display: flex;
    flex: none;
    align-items: center;
    gap: 6px;
  }

  display: flex;
  min-height: 0;
  flex: 1;
  flex-direction: column;
  gap: 14px;
  overflow: hidden;

  .plugin-head {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding-bottom: 12px;
    border-bottom: 1px solid var(--color-line);

    .plugin-head-left {
      display: flex;
      min-width: 0;
      align-items: center;
      gap: 12px;

      .plugin-back-btn {
        display: inline-flex;
        flex: none;
        height: 34px;
        align-items: center;
        gap: 6px;
        padding: 0 10px;
        border: 1px solid transparent;
        border-radius: 8px;
        background: transparent;
        color: var(--color-text-muted);
        cursor: pointer;
        font-size: var(--font-size-sm);
        line-height: 1;
        white-space: nowrap;
        transition:
          border-color 0.15s ease,
          background-color 0.15s ease,
          color 0.15s ease;

        &:hover {
          border-color: var(--color-line);
          background: var(--color-panel-soft);
          color: var(--color-text);
        }

        // 中文字形在行盒内偏上，轻微下移让文字与左侧箭头图标视觉居中对齐。
        .plugin-back-label {
          position: relative;
          top: 1px;
          display: inline-flex;
          align-items: center;
          line-height: 1;
        }
      }

      .plugin-head-divider {
        width: 1px;
        height: 18px;
        background: var(--color-line-strong);
      }

      .plugin-mode-tabs {
        display: inline-flex;
        align-items: center;
        gap: 4px;
        padding: 3px;
        border: 1px solid var(--color-line);
        border-radius: 10px;
        background: var(--color-panel-soft);

        .plugin-mode-tab {
          display: inline-flex;
          height: 30px;
          align-items: center;
          justify-content: center;
          gap: 6px;
          padding: 0 12px;
          border: 1px solid transparent;
          border-radius: 7px;
          background: transparent;
          color: var(--color-text-muted);
          cursor: pointer;
          font-size: var(--font-size-sm);
          line-height: 1;
          white-space: nowrap;
          transition:
            border-color 0.15s ease,
            background-color 0.15s ease,
            color 0.15s ease;

          &:hover:not(.is-active) {
            color: var(--color-text);
          }

          > svg {
            display: block;
            flex: none;
          }

          // 中文字形在行盒内偏上，轻微下移让文字与图标视觉居中对齐。
          .plugin-tab-label {
            position: relative;
            top: 1px;
            display: inline-flex;
            align-items: center;
            line-height: 1;
          }

          .plugin-tab-badge {
            display: inline-flex;
            height: 18px;
            align-items: center;
            justify-content: center;
            padding: 0 6px;
            border-radius: 999px;
            background: var(--color-panel);
            color: var(--color-text-soft);
            font-size: var(--font-size-xs);
            line-height: 1;

            // 数字字形在行盒内偏上，轻微下移让计数在胶囊内视觉居中。
            .plugin-tab-badge__text {
              position: relative;
              top: 1px;
              display: inline-flex;
              align-items: center;
              line-height: 1;
            }
          }

          &.is-active {
            border-color: var(--color-line);
            background: var(--color-panel);
            color: var(--color-primary);

            .plugin-tab-badge {
              background: var(--color-primary-soft);
              color: var(--color-primary);
            }
          }
        }
      }
    }

    .plugin-head-actions {
      display: flex;
      flex: none;
      align-items: center;
      gap: 8px;

      .plugin-source-pills {
        display: inline-flex;
        align-items: center;
        gap: 3px;
        padding: 3px;
        border: 1px solid var(--color-line);
        border-radius: 9px;
        background: var(--color-panel-soft);

        .plugin-source-pill {
          height: 28px;
          padding: 0 10px;
          border: 1px solid transparent;
          border-radius: 6px;
          background: transparent;
          color: var(--color-text-muted);
          cursor: pointer;
          font-size: var(--font-size-xs);
          white-space: nowrap;

          &.is-active {
            border-color: var(--color-line);
            background: var(--color-panel);
            color: var(--color-primary);
          }

          &:disabled {
            cursor: not-allowed;
            opacity: 0.45;
          }
        }
      }
    }
  }

  .plugin-config-bar {
    display: flex;
    flex: none;
    align-items: center;
    gap: 8px;
    padding: 10px 14px;
    border: 1px solid var(--color-line);
    border-radius: 10px;
    background: var(--color-panel-soft);

    .plugin-config-label {
      flex: none;
      color: var(--color-text-muted);
      font-size: var(--font-size-sm);
      white-space: nowrap;
    }

    .plugin-input {
      min-width: 0;
      flex: 1;
      height: 34px;
      padding: 0 12px;
      border: 1px solid var(--color-line-strong);
      border-radius: 8px;
      background: var(--color-panel);
      color: var(--color-text);
      font: inherit;
      font-size: var(--font-size-sm);
      outline: none;

      &:focus {
        border-color: var(--color-primary);
      }
    }
  }

  .plugin-toolbar {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: space-between;
    gap: 12px;

    .plugin-search-box {
      display: flex;
      min-width: 0;
      flex: 1;
      max-width: 380px;
      height: 36px;
      align-items: center;
      gap: 8px;
      padding: 0 10px 0 12px;
      border: 1px solid var(--color-line-strong);
      border-radius: 9px;
      background: var(--color-panel);
      transition: border-color 0.15s ease;

      &:focus-within {
        border-color: var(--color-primary);
      }

      .plugin-search-icon {
        flex: none;
        color: var(--color-text-soft);
      }

      .plugin-search-input {
        min-width: 0;
        flex: 1;
        border: 0;
        background: transparent;
        color: var(--color-text);
        font: inherit;
        font-size: var(--font-size-sm);
        outline: none;
      }

      .plugin-search-clear {
        display: inline-flex;
        width: 22px;
        height: 22px;
        flex: none;
        align-items: center;
        justify-content: center;
        padding: 0;
        border: 0;
        border-radius: 5px;
        background: transparent;
        color: var(--color-text-soft);
        cursor: pointer;

        &:hover {
          background: var(--color-panel-soft);
          color: var(--color-text);
        }
      }
    }

    .plugin-toolbar-right {
      display: flex;
      flex: none;
      align-items: center;
      gap: 10px;

      .plugin-download-pill {
        display: inline-flex;
        align-items: center;
        gap: 5px;
        padding: 4px 10px;
        border: 1px solid var(--color-info-line);
        border-radius: 999px;
        background: var(--color-primary-soft);
        color: var(--color-primary);
        font-size: var(--font-size-xs);
        white-space: nowrap;
      }

      .plugin-summary-text {
        color: var(--color-text-muted);
        font-size: var(--font-size-xs);
        white-space: nowrap;
      }

      .plugin-filter-pills {
        display: inline-flex;
        flex: none;
        align-items: center;
        gap: 3px;
        padding: 3px;
        border: 1px solid var(--color-line);
        border-radius: 9px;
        background: var(--color-panel-soft);

        .plugin-filter-pill {
          display: inline-flex;
          height: 28px;
          align-items: center;
          justify-content: center;
          gap: 5px;
          padding: 0 10px;
          border: 1px solid transparent;
          border-radius: 6px;
          background: transparent;
          color: var(--color-text-muted);
          cursor: pointer;
          font-size: var(--font-size-xs);
          white-space: nowrap;

          .plugin-filter-count {
            padding: 0 6px;
            border-radius: 999px;
            background: var(--color-panel);
            color: var(--color-text-soft);
            font-size: var(--font-size-xs);
          }

          &.is-active {
            border-color: var(--color-line);
            background: var(--color-panel);
            color: var(--color-primary);

            .plugin-filter-count {
              background: var(--color-primary-soft);
              color: var(--color-primary);
            }
          }
        }
      }
    }
  }

  .plugin-error-banner {
    margin: 0;
    padding: 10px 14px;
    border: 1px solid var(--color-danger-line);
    border-radius: 10px;
    background: var(--color-danger-soft);
    color: var(--color-danger);
    font-size: var(--font-size-sm);
  }

  .plugin-notice-banner {
    margin: 0;
    padding: 9px 14px;
    border: 1px solid var(--color-info-line);
    border-radius: 10px;
    background: var(--color-primary-soft);
    color: var(--color-primary);
    font-size: var(--font-size-xs);
  }

  .plugin-content-wrap {
    position: relative;
    display: flex;
    min-height: 0;
    flex: 1;
    flex-direction: column;

    .plugin-loading-mask {
      position: absolute;
      inset: 0;
      z-index: 10;
      display: flex;
      align-items: center;
      justify-content: center;
      gap: 8px;
      border-radius: 12px;
      background: color-mix(in srgb, var(--color-page) 78%, transparent);
      color: var(--color-text-muted);
      font-size: var(--font-size-sm);
      backdrop-filter: blur(3px);
    }

    .plugin-grid {
      display: grid;
      min-height: 0;
      flex: 1;
      grid-template-columns: repeat(auto-fill, minmax(360px, 1fr));
      align-content: start;
      gap: 14px;
      overflow: auto;
      padding: 2px 4px 12px 2px;
    }

    .plugin-empty {
      display: flex;
      min-height: 260px;
      flex: 1;
      flex-direction: column;
      align-items: center;
      justify-content: center;
      gap: 10px;
      padding: 24px;
      border: 1px dashed var(--color-line-strong);
      border-radius: 12px;
      background: var(--color-panel);
      color: var(--color-text-muted);
      text-align: center;

      .plugin-empty-icon {
        color: var(--color-text-soft);
      }

      .plugin-empty-title {
        margin: 0;
        color: var(--color-text);
        font-size: var(--font-size-base);
      }

      .plugin-empty-desc {
        max-width: 420px;
        margin: 0;
        font-size: var(--font-size-sm);
        line-height: 1.6;
      }

      .plugin-empty-actions {
        display: flex;
        align-items: center;
        gap: 8px;
        margin-top: 4px;
      }
    }
  }

  .plugin-btn {
    display: inline-flex;
    flex: none;
    height: 34px;
    align-items: center;
    justify-content: center;
    gap: 6px;
    padding: 0 12px;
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

    &:hover:not(:disabled) {
      border-color: var(--color-primary);
      background: var(--color-primary-soft);
      color: var(--color-primary);
    }

    &.is-primary {
      border-color: var(--color-primary-solid);
      background: var(--color-primary-solid);
      color: #ffffff;

      &:hover:not(:disabled) {
        opacity: 0.9;
      }
    }

    &.is-danger-solid {
      border-color: var(--color-danger);
      background: var(--color-danger);
      color: #ffffff;

      &:hover:not(:disabled) {
        opacity: 0.92;
      }
    }

    &.is-active-toggle {
      border-color: var(--color-primary);
      background: var(--color-primary-soft);
      color: var(--color-primary);
    }

    &:disabled {
      cursor: not-allowed;
      opacity: 0.5;
    }
  }

  .plugin-icon-btn {
    display: inline-flex;
    width: 34px;
    height: 34px;
    flex: none;
    align-items: center;
    justify-content: center;
    padding: 0;
    border: 1px solid var(--color-line-strong);
    border-radius: 8px;
    background: var(--color-panel);
    color: var(--color-text-muted);
    cursor: pointer;
    transition:
      border-color 0.15s ease,
      background-color 0.15s ease,
      color 0.15s ease;

    &:hover:not(:disabled) {
      border-color: var(--color-primary);
      background: var(--color-primary-soft);
      color: var(--color-primary);
    }

    &:disabled {
      cursor: not-allowed;
      opacity: 0.5;
    }
  }

  .is-spinning {
    animation: plugin-spin 0.9s linear infinite;
  }

  .plugin-confirm-modal {
    :deep(.base-modal__panel) {
      width: min(440px, calc(100vw - 48px));
    }

    :deep(.base-modal__header) {
      padding: 16px 20px 12px;
      border-bottom: 1px solid var(--color-line);
    }

    :deep(.base-modal__content) {
      padding: 0;
    }

    .plugin-confirm-header {
      display: flex;
      width: 100%;
      align-items: center;
      justify-content: space-between;
      gap: 12px;

      .plugin-confirm-title {
        margin: 0;
        color: var(--color-text);
        font-size: var(--font-size-lg);
      }
    }

    .plugin-confirm-body {
      padding: 18px 20px;

      .plugin-confirm-desc {
        margin: 0;
        color: var(--color-text-muted);
        font-size: var(--font-size-sm);
        line-height: 1.65;
      }
    }

    .plugin-confirm-footer {
      display: flex;
      align-items: center;
      justify-content: flex-end;
      gap: 8px;
      padding: 12px 20px 16px;
      border-top: 1px solid var(--color-line);
      background: var(--color-panel);
    }
  }
}

@keyframes plugin-spin {
  from {
    transform: rotate(0deg);
  }
  to {
    transform: rotate(360deg);
  }
}
</style>
