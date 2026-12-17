<template>
  <section class="plugin-workspace">
    <BaseModal
      v-if="activeDetail"
      class="plugin-detail-modal"
      @close="closeDetail"
    >
      <template #header>
        <div class="plugin-detail-header">
          <div class="plugin-detail-icon" aria-hidden="true">
            <img
              v-if="activeDetailLogo"
              :src="activeDetailLogo"
              alt=""
              class="plugin-logo-img"
            />
            <Blocks v-else :size="22" />
          </div>
          <div class="plugin-detail-heading">
            <h2 class="plugin-detail-title">{{ activeDetail.name }}</h2>
            <div class="plugin-detail-badges">
              <span class="plugin-chip">v{{ activeDetail.version }}</span>
              <span class="plugin-chip">{{ activeDetail.id }}</span>
              <span
                v-if="activeDetail.installed"
                class="plugin-chip"
                :class="activeDetail.enabled ? 'is-success' : 'is-muted'"
              >
                {{ activeDetail.enabled ? "已启用" : "已禁用" }}
              </span>
              <span v-else class="plugin-chip is-muted">未安装</span>
              <span
                v-if="isDev && activeDetail.devUrl"
                class="plugin-chip is-primary"
              >
                开发模式
              </span>
            </div>
          </div>
          <button
            class="plugin-btn plugin-detail-close"
            type="button"
            aria-label="关闭插件详情"
            @click="closeDetail"
          >
            <X :size="18" aria-hidden="true" />
          </button>
        </div>
      </template>

      <div class="plugin-detail-panel">
        <div class="plugin-detail-body">
          <p v-if="activeDetail.description" class="plugin-detail-desc">
            {{ activeDetail.description }}
          </p>
          <PluginDownloadControls
            :plugin-name="activeDetail.name"
            :state="downloads.get(activeDetail.id)"
            :installed="activeDetail.installed"
            :can-start="
              !activeDetail.canInstallLocal && Boolean(activeDetail.downloadUrl)
            "
            :pending="pendingPlugins.has(activeDetail.id)"
            @start="installRemote(activeDetail)"
            @pause="controlDownload(activeDetail.id, pluginApi.pauseDownload)"
            @cancel="controlDownload(activeDetail.id, pluginApi.cancelDownload)"
          />

          <section class="plugin-detail-section">
            <h3 class="plugin-detail-section-title">基本信息</h3>
            <dl class="plugin-meta-grid">
              <div class="plugin-meta-cell">
                <dt>插件 ID</dt>
                <dd class="plugin-mono">{{ activeDetail.id }}</dd>
              </div>
              <div class="plugin-meta-cell">
                <dt>仓库版本</dt>
                <dd>
                  v{{ activeDetail.catalogVersion || activeDetail.version }}
                </dd>
              </div>
              <div class="plugin-meta-cell">
                <dt>已安装版本</dt>
                <dd>
                  {{
                    activeDetail.installed
                      ? `v${activeDetail.installedVersion}`
                      : "未安装"
                  }}
                </dd>
              </div>
              <div class="plugin-meta-cell">
                <dt>安装来源</dt>
                <dd>{{ formatSourceLabel(activeDetail.source) }}</dd>
              </div>
              <div class="plugin-meta-cell">
                <dt>宿主 API 版本</dt>
                <dd>v{{ activeDetail.apiVersion || 1 }}</dd>
              </div>
              <div class="plugin-meta-cell">
                <dt>最低应用版本</dt>
                <dd>{{ activeDetail.minAppVersion || "无要求" }}</dd>
              </div>
              <div v-if="activeDetail.releaseTag" class="plugin-meta-cell">
                <dt>发布标签</dt>
                <dd class="plugin-mono">{{ activeDetail.releaseTag }}</dd>
              </div>
              <div v-if="activeDetail.installedAt" class="plugin-meta-cell">
                <dt>安装时间</dt>
                <dd>{{ formatInstalledAt(activeDetail.installedAt) }}</dd>
              </div>
            </dl>
          </section>

          <section class="plugin-detail-section">
            <h3 class="plugin-detail-section-title">
              权限声明
              <span class="plugin-detail-section-count">
                {{ activeDetail.permissions.length }}
              </span>
            </h3>
            <div
              v-if="activeDetail.permissions.length"
              class="plugin-perm-list"
            >
              <div
                v-for="perm in activeDetail.permissions"
                :key="perm"
                class="plugin-perm-item"
              >
                <ShieldCheck :size="16" class="plugin-perm-icon" />
                <div class="plugin-perm-copy">
                  <span class="plugin-perm-code plugin-mono">{{ perm }}</span>
                  <span class="plugin-perm-desc">
                    {{ describePermission(perm) }}
                  </span>
                </div>
              </div>
            </div>
            <p v-else class="plugin-detail-muted">
              该插件不申请任何额外系统或模型权限，仅在沙箱视图中独立运行。
            </p>
          </section>

          <section
            v-if="isDev && activeDetail.installed"
            class="plugin-detail-section"
          >
            <h3 class="plugin-detail-section-title">运行与开发调试</h3>
            <div class="plugin-runtime-box">
              <div class="plugin-runtime-row">
                <span class="plugin-runtime-label">本地入口</span>
                <span class="plugin-runtime-value plugin-mono">
                  {{ activeDetail.entryUrl || "—" }}
                </span>
              </div>
              <div class="plugin-dev-editor">
                <label for="plugin-detail-dev-url" class="plugin-runtime-label">
                  开发地址
                </label>
                <input
                  id="plugin-detail-dev-url"
                  v-model.trim="devUrlDraft"
                  class="plugin-input"
                  type="text"
                  placeholder="输入本机 Vite 调试地址（留空则使用已安装包）"
                />
                <button
                  class="plugin-btn is-primary"
                  type="button"
                  :disabled="pluginLocked(activeDetail.id)"
                  @click="saveDevUrl(activeDetail.id)"
                >
                  应用
                </button>
                <button
                  v-if="activeDetail.devUrl"
                  class="plugin-btn"
                  type="button"
                  :disabled="pluginLocked(activeDetail.id)"
                  @click="clearDevUrl(activeDetail.id)"
                >
                  恢复安装包
                </button>
              </div>
            </div>
          </section>
        </div>

        <footer
          v-if="activeDetail.installed || activeDetail.canInstallLocal"
          class="plugin-detail-actions"
        >
          <button
            v-if="activeDetail.installed && activeDetail.enabled"
            class="plugin-btn is-primary"
            type="button"
            @click="openInstalledPlugin(activeDetail.id)"
          >
            <ExternalLink :size="15" />
            打开插件
          </button>

          <button
            v-if="activeDetail.canInstallLocal"
            class="plugin-btn"
            :class="{ 'is-primary': !activeDetail.installed }"
            type="button"
            :disabled="
              pluginLocked(activeDetail.id) || !activeDetail.localReady
            "
            :title="
              activeDetail.localReady
                ? '从本地构建产物或 ZIP 包安装'
                : '请先在本地仓库构建或打包该插件'
            "
            @click="installLocal(activeDetail)"
          >
            <Download :size="15" />
            {{ activeDetail.installed ? "重新安装" : "本地安装" }}
          </button>

          <button
            v-if="activeDetail.installed"
            class="plugin-btn"
            type="button"
            :disabled="pluginLocked(activeDetail.id)"
            @click="toggleEnabled(activeDetail)"
          >
            {{ activeDetail.enabled ? "禁用" : "启用" }}
          </button>

          <button
            v-if="activeDetail.installed"
            class="plugin-btn is-danger"
            type="button"
            :disabled="pluginLocked(activeDetail.id)"
            @click="confirmUninstallId = activeDetail.id"
          >
            <Trash2 :size="15" />
            <span>删除</span>
          </button>
        </footer>
      </div>
    </BaseModal>

    <BaseModal
      v-if="pendingUninstallPlugin"
      class="plugin-confirm-modal"
      @close="confirmUninstallId = ''"
    >
      <template #header>
        <div class="plugin-confirm-header">
          <h2 class="plugin-confirm-title">确认删除插件</h2>
          <button
            class="plugin-btn plugin-detail-close"
            type="button"
            aria-label="关闭确认弹窗"
            @click="confirmUninstallId = ''"
          >
            <X :size="18" aria-hidden="true" />
          </button>
        </div>
      </template>
      <div class="plugin-confirm-body">
        <p class="plugin-confirm-desc">
          确定要删除插件「{{
            pendingUninstallPlugin.name
          }}」吗？删除后将一并移除该插件的本地安装包和产生的私有存储数据，且无法恢复。
        </p>
      </div>
      <div class="plugin-confirm-footer">
        <button
          class="plugin-btn"
          type="button"
          :disabled="pluginLocked(pendingUninstallPlugin.id)"
          @click="confirmUninstallId = ''"
        >
          <span>取消</span>
        </button>
        <button
          class="plugin-btn is-danger-solid"
          type="button"
          :disabled="pluginLocked(pendingUninstallPlugin.id)"
          @click="uninstallPlugin(pendingUninstallPlugin.id)"
        >
          <Trash2 :size="15" />
          <span>确认删除</span>
        </button>
      </div>
    </BaseModal>

    <template v-if="mode === 'catalog'">
      <header class="plugin-head">
        <div class="plugin-head-left">
          <button class="plugin-btn" type="button" @click="$emit('back')">
            <ArrowLeft :size="15" />
            <span>工具中心</span>
          </button>
          <span class="plugin-head-divider" aria-hidden="true" />
          <h1 class="plugin-head-title">插件仓库</h1>
          <span v-if="catalogEntries.length" class="plugin-chip">
            {{ catalogEntries.length }} 个插件
          </span>
        </div>

        <div class="plugin-head-actions">
          <div class="plugin-source-pills">
            <button
              class="plugin-source-pill"
              :class="{ 'is-active': catalogSource === 'local' }"
              type="button"
              :disabled="!localCatalogDir"
              @click="loadCatalog('local')"
            >
              本地仓库
            </button>
            <button
              class="plugin-source-pill"
              :class="{ 'is-active': catalogSource === 'remote' }"
              type="button"
              @click="loadCatalog('remote')"
            >
              GitHub 远程
            </button>
          </div>
          <button
            class="plugin-btn"
            :class="{ 'is-active-toggle': showCatalogConfig }"
            type="button"
            title="配置本地插件仓库目录"
            @click="showCatalogConfig = !showCatalogConfig"
          >
            <FolderOpen :size="15" />
            <span>目录配置</span>
          </button>
          <button
            class="plugin-btn"
            type="button"
            :disabled="catalogLoading"
            @click="loadCatalog(catalogSource)"
          >
            <RefreshCw :size="15" :class="{ 'is-spinning': catalogLoading }" />
            <span>刷新</span>
          </button>
        </div>
      </header>

      <div v-if="showCatalogConfig" class="plugin-config-row">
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
          <span>选择目录</span>
        </button>
        <button
          class="plugin-btn is-primary"
          type="button"
          :disabled="configPending"
          @click="saveConfig"
        >
          <span>保存</span>
        </button>
      </div>

      <div v-if="catalogEntries.length || catalogQuery" class="plugin-toolbar">
        <div class="plugin-search-box">
          <Search :size="15" class="plugin-search-icon" aria-hidden="true" />
          <input
            v-model.trim="catalogQuery"
            class="plugin-search-input"
            type="text"
            placeholder="搜索插件名称、ID 或描述"
          />
          <button
            v-if="catalogQuery"
            class="plugin-search-clear"
            type="button"
            aria-label="清空搜索"
            @click="catalogQuery = ''"
          >
            <X :size="14" />
          </button>
        </div>
        <div class="plugin-filter-pills">
          <button
            v-for="tab in catalogFilterOptions"
            :key="tab.value"
            class="plugin-filter-pill"
            :class="{ 'is-active': catalogFilter === tab.value }"
            type="button"
            @click="catalogFilter = tab.value"
          >
            <span>{{ tab.label }}</span>
            <span class="plugin-filter-count">{{ tab.count }}</span>
          </button>
        </div>
      </div>

      <p v-if="catalogError" class="plugin-error-banner">
        {{ catalogError }}
      </p>
      <p v-else-if="catalogNotice" class="plugin-catalog-notice" role="status">
        {{ catalogNotice }}
      </p>

      <div class="plugin-content-wrap">
        <div
          v-if="catalogLoading && catalogEntries.length"
          class="plugin-loading-mask"
          role="status"
          aria-live="polite"
        >
          <RefreshCw :size="18" class="is-spinning" />
          <span>正在刷新插件仓库……</span>
        </div>

        <div
          v-if="catalogLoading && !catalogEntries.length"
          class="plugin-empty"
        >
          <RefreshCw :size="20" class="is-spinning" />
          <p class="plugin-empty-title">正在读取插件仓库……</p>
        </div>
        <div v-else-if="!catalogEntries.length" class="plugin-empty">
          <p class="plugin-empty-title">插件仓库为空</p>
          <p class="plugin-empty-desc">
            {{
              catalogSource === "remote"
                ? "暂无包含 ZIP 安装包的已发布插件。"
                : "可在上方「目录配置」中设置本地插件仓库目录，或切换到「GitHub 远程」。"
            }}
          </p>
        </div>
        <div v-else-if="!filteredCatalogEntries.length" class="plugin-empty">
          <p class="plugin-empty-title">没有匹配的插件</p>
          <p class="plugin-empty-desc">请尝试调整搜索关键词或切换状态筛选。</p>
          <button class="plugin-btn" type="button" @click="resetCatalogFilters">
            <span>重置筛选</span>
          </button>
        </div>
        <div v-else class="plugin-list">
          <article
            v-for="item in filteredCatalogEntries"
            :key="item.id"
            class="plugin-card"
          >
            <span class="plugin-card-icon" aria-hidden="true">
              <img
                :src="getPluginLogoUrl(item)"
                alt=""
                class="plugin-logo-img"
              />
            </span>
            <div class="plugin-card-main">
              <div class="plugin-card-head">
                <span class="plugin-card-name">{{ item.name }}</span>
                <span class="plugin-chip">v{{ item.version }}</span>
                <span v-if="item.installed" class="plugin-chip is-success">
                  已安装 v{{ item.installedVersion }}
                </span>
                <span v-else class="plugin-chip is-muted">未安装</span>
                <span v-if="hasUpdate(item)" class="plugin-chip is-primary">
                  可更新
                </span>
              </div>
              <p class="plugin-card-desc">
                {{ item.description || "暂无描述" }}
              </p>
              <div class="plugin-card-meta">
                <span class="plugin-card-id plugin-mono">{{ item.id }}</span>
                <template v-if="item.permissions?.length">
                  <span class="plugin-meta-dot" aria-hidden="true">·</span>
                  <span
                    v-for="perm in visiblePermissions(item.permissions)"
                    :key="perm"
                    class="plugin-perm-tag"
                  >
                    {{ perm }}
                  </span>
                  <span
                    v-if="hiddenPermissionCount(item.permissions) > 0"
                    class="plugin-perm-more"
                  >
                    +{{ hiddenPermissionCount(item.permissions) }} 项权限
                  </span>
                </template>
              </div>
            </div>

            <div class="plugin-card-actions">
              <button
                class="plugin-btn"
                type="button"
                aria-haspopup="dialog"
                :aria-label="`查看${item.name}详情`"
                @click="openDetail(item.id)"
              >
                <span>详情</span>
              </button>
              <button
                v-if="catalogSource === 'local' && !item.downloadOnly"
                class="plugin-btn is-primary"
                type="button"
                :disabled="pluginLocked(item.id) || !item.localReady"
                :title="
                  item.localReady
                    ? '从本地构建产物或 ZIP 包安装'
                    : '请先在本地仓库构建或打包该插件'
                "
                @click="installLocal(item)"
              >
                <Download :size="15" />
                <span>{{ item.installed ? "重新安装" : "本地安装" }}</span>
              </button>
              <PluginDownloadControls
                :plugin-name="item.name"
                :state="downloads.get(item.id)"
                :installed="item.installed"
                :can-start="
                  catalogSource === 'remote' && Boolean(item.downloadUrl)
                "
                :pending="pendingPlugins.has(item.id)"
                @start="installRemote(item)"
                @pause="controlDownload(item.id, pluginApi.pauseDownload)"
                @cancel="controlDownload(item.id, pluginApi.cancelDownload)"
              />
            </div>
          </article>
        </div>
      </div>
    </template>

    <template v-else>
      <header class="plugin-head">
        <div class="plugin-head-left">
          <button class="plugin-btn" type="button" @click="$emit('back')">
            <ArrowLeft :size="15" />
            <span>工具中心</span>
          </button>
          <span class="plugin-head-divider" aria-hidden="true" />
          <h1 class="plugin-head-title">管理插件</h1>
          <span class="plugin-chip">{{ installed.length }} 个已安装</span>
        </div>

        <div class="plugin-head-actions">
          <button
            class="plugin-btn"
            type="button"
            @click="$emit('switch-mode', 'catalog')"
          >
            <Store :size="15" />
            <span>插件仓库</span>
          </button>
          <button class="plugin-btn" type="button" @click="$emit('import-zip')">
            <FolderArchive :size="15" />
            <span>导入插件</span>
          </button>
        </div>
      </header>

      <div v-if="installed.length || manageQuery" class="plugin-toolbar">
        <div class="plugin-search-box">
          <Search :size="15" class="plugin-search-icon" aria-hidden="true" />
          <input
            v-model.trim="manageQuery"
            class="plugin-search-input"
            type="text"
            placeholder="搜索已安装插件名称、ID 或描述"
          />
          <button
            v-if="manageQuery"
            class="plugin-search-clear"
            type="button"
            aria-label="清空搜索"
            @click="manageQuery = ''"
          >
            <X :size="14" />
          </button>
        </div>
        <div class="plugin-filter-pills">
          <button
            v-for="tab in manageFilterOptions"
            :key="tab.value"
            class="plugin-filter-pill"
            :class="{ 'is-active': manageFilter === tab.value }"
            type="button"
            @click="manageFilter = tab.value"
          >
            <span>{{ tab.label }}</span>
            <span class="plugin-filter-count">{{ tab.count }}</span>
          </button>
        </div>
      </div>

      <div v-if="!installed.length" class="plugin-empty">
        <p class="plugin-empty-title">暂未安装任何插件</p>
        <p class="plugin-empty-desc">
          可前往「插件仓库」安装，或点击右上角「导入插件」安装本地 ZIP 包。
        </p>
        <button
          class="plugin-btn is-primary"
          type="button"
          @click="$emit('switch-mode', 'catalog')"
        >
          <span>前往插件仓库</span>
        </button>
      </div>
      <div v-else-if="!filteredInstalled.length" class="plugin-empty">
        <p class="plugin-empty-title">没有匹配的已安装插件</p>
        <p class="plugin-empty-desc">
          请尝试调整搜索关键词或切换启用状态筛选。
        </p>
        <button class="plugin-btn" type="button" @click="resetManageFilters">
          <span>重置筛选</span>
        </button>
      </div>
      <div v-else class="plugin-list">
        <article
          v-for="item in filteredInstalled"
          :key="item.id"
          class="plugin-card"
        >
          <span class="plugin-card-icon" aria-hidden="true">
            <img :src="getPluginLogoUrl(item)" alt="" class="plugin-logo-img" />
          </span>
          <div class="plugin-card-main">
            <div class="plugin-card-head">
              <span class="plugin-card-name">{{ item.name }}</span>
              <span class="plugin-chip">v{{ item.version }}</span>
              <span
                class="plugin-chip"
                :class="item.enabled ? 'is-success' : 'is-muted'"
              >
                {{ item.enabled ? "已启用" : "已禁用" }}
              </span>
              <span v-if="isDev && item.devUrl" class="plugin-chip is-primary">
                开发模式
              </span>
            </div>
            <p class="plugin-card-desc">
              {{ item.description || "暂无描述" }}
            </p>
            <div class="plugin-card-meta">
              <span class="plugin-card-id plugin-mono">{{ item.id }}</span>
              <template v-if="item.permissions?.length">
                <span class="plugin-meta-dot" aria-hidden="true">·</span>
                <span
                  v-for="perm in visiblePermissions(item.permissions)"
                  :key="perm"
                  class="plugin-perm-tag"
                >
                  {{ perm }}
                </span>
                <span
                  v-if="hiddenPermissionCount(item.permissions) > 0"
                  class="plugin-perm-more"
                >
                  +{{ hiddenPermissionCount(item.permissions) }} 项权限
                </span>
              </template>
            </div>
          </div>

          <div class="plugin-card-actions">
            <button
              class="plugin-btn"
              type="button"
              aria-haspopup="dialog"
              :aria-label="`查看${item.name}详情`"
              @click="openDetail(item.id)"
            >
              <span>详情</span>
            </button>
            <PluginDownloadControls
              v-if="downloads.has(item.id)"
              :plugin-name="item.name"
              :state="downloads.get(item.id)"
              :installed="true"
              :pending="pendingPlugins.has(item.id)"
              @start="installRemote(item)"
              @pause="controlDownload(item.id, pluginApi.pauseDownload)"
              @cancel="controlDownload(item.id, pluginApi.cancelDownload)"
            />
            <button
              v-if="item.enabled"
              class="plugin-btn is-primary"
              type="button"
              @click="$emit('open-plugin', item.id)"
            >
              <span>打开</span>
            </button>
            <button
              class="plugin-btn"
              type="button"
              :disabled="pluginLocked(item.id)"
              @click="toggleEnabled(item)"
            >
              <span>{{ item.enabled ? "禁用" : "启用" }}</span>
            </button>
            <button
              class="plugin-btn is-danger"
              type="button"
              :disabled="pluginLocked(item.id)"
              @click="confirmUninstallId = item.id"
            >
              <Trash2 :size="15" />
              <span>删除</span>
            </button>
          </div>
        </article>
      </div>
    </template>
  </section>
</template>

<script setup>
import { computed, onMounted, onUnmounted, reactive, ref, watch } from "vue"
import {
  ArrowLeft,
  Blocks,
  Download,
  ExternalLink,
  FolderArchive,
  FolderOpen,
  RefreshCw,
  Search,
  ShieldCheck,
  Store,
  Trash2,
  X
} from "lucide-vue-next"
import { pluginApi, systemApi } from "@/api"
import BaseModal from "@/components/BaseModal.vue"
import { getPluginLogoUrl } from "@/features/tools/constant"
import { createMessage } from "@/utils/message"
import PluginDownloadControls from "./PluginDownloadControls.vue"

const props = defineProps({
  mode: {
    type: String,
    default: "catalog"
  },
  installed: {
    type: Array,
    default: () => []
  },
  config: {
    type: Object,
    default: () => ({})
  }
})

const emit = defineEmits([
  "back",
  "changed",
  "open-plugin",
  "switch-mode",
  "import-zip"
])

const isDev = import.meta.env.DEV
const selectedPluginId = ref("")
const localCatalogDir = ref(props.config?.localCatalogDir || "")
const showCatalogConfig = ref(!props.config?.localCatalogDir)
const catalogQuery = ref("")
const catalogFilter = ref("all")
const manageQuery = ref("")
const manageFilter = ref("all")
const catalogSource = ref(props.config?.localCatalogDir ? "local" : "remote")
const catalogPlugins = ref([])
const catalogLoading = ref(false)
const catalogError = ref("")
const catalogNotice = ref("")
const configPending = ref(false)
const pendingPlugins = reactive(new Set())
const downloads = reactive(new Map())
const downloadRevisions = new Map()
const devUrlDraft = ref("")
const confirmUninstallId = ref("")
let catalogRequest = 0
let unsubscribeProgress
let unmounted = false

const installedById = computed(
  () => new Map(props.installed.map((item) => [item.id, item]))
)
const catalogEntries = computed(() => {
  const entries = new Map(catalogPlugins.value.map((item) => [item.id, item]))
  for (const [id, download] of downloads) {
    if (entries.has(id)) continue
    const installed = installedById.value.get(id)
    entries.set(id, {
      id,
      name: installed?.name || id,
      version: download.version || installed?.version,
      description: installed?.description,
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
    item.version !== item.installedVersion
  )
}

function matchesQuery(item, rawQuery) {
  const query = rawQuery.trim().toLowerCase()
  if (!query) return true
  const text = `${item.name || ""} ${item.id || ""} ${item.description || ""}`
  return text.toLowerCase().includes(query)
}

// 卡片内最多展示 2 个权限标签，其余在详情弹窗中查看完整声明。
function visiblePermissions(permissions) {
  return Array.isArray(permissions) ? permissions.slice(0, 2) : []
}

function hiddenPermissionCount(permissions) {
  return Array.isArray(permissions) ? Math.max(0, permissions.length - 2) : 0
}

const catalogFilterOptions = computed(() => {
  const list = catalogEntries.value
  return [
    { label: "全部", value: "all", count: list.length },
    {
      label: "已安装",
      value: "installed",
      count: list.filter((item) => item.installed).length
    },
    {
      label: "未安装",
      value: "uninstalled",
      count: list.filter((item) => !item.installed).length
    },
    {
      label: "可更新",
      value: "update",
      count: list.filter((item) => hasUpdate(item)).length
    }
  ]
})

const filteredCatalogEntries = computed(() =>
  catalogEntries.value.filter((item) => {
    if (!matchesQuery(item, catalogQuery.value)) return false
    if (catalogFilter.value === "installed") return item.installed
    if (catalogFilter.value === "uninstalled") return !item.installed
    if (catalogFilter.value === "update") return hasUpdate(item)
    return true
  })
)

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

const permissionDescriptions = {
  "system.openExternal": "允许调用系统默认浏览器打开外部链接",
  "system.saveFile": "允许弹出文件保存对话框选择导出路径",
  "system.openPath": "允许在系统文件管理器中打开本地文件或目录",
  "images.export": "允许由宿主下载图片并打包导出为 PDF 或 ZIP 文件",
  "ai.context": "允许读取当前已配置的模型名称与可用状态（不含密钥）",
  "ai.request": "允许通过宿主模型网关发起流式 AI 对话与工具调用请求",
  "storage.read": "允许读取当前插件私有隔离存储中的数据",
  "storage.write": "允许写入和删除当前插件私有隔离存储中的数据",
  "assistant.editor": "允许响应桌面助手发起的 JSON 读写联动请求",
  "codex.pets": "允许读取和管理本机 Codex 宠物文件与启用状态",
  "ports.read": "允许读取本机监听端口、所属程序和系统服务信息",
  "ports.terminate": "允许按进程 ID 与启动时间安全关闭本机端口占用进程",
  "network.quality": "允许执行本机网络质量诊断、接收实时进度并导出报告",
  "traffic.read": "允许读取本机连接、网卡流量、已安装应用图标及分流配置",
  "traffic.write": "允许保存代理服务器与应用分流规则配置"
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
    catalogVersion: catalogItem?.version || "",
    installedVersion: installedItem?.version || "",
    apiVersion: installedItem?.apiVersion || catalogItem?.apiVersion || 1,
    minAppVersion:
      installedItem?.minAppVersion || catalogItem?.minAppVersion || "",
    permissions: installedItem?.permissions || catalogItem?.permissions || [],
    releaseTag: catalogItem?.releaseTag || "",
    downloadUrl: catalogItem?.downloadUrl || "",
    sha256: catalogItem?.sha256 || "",
    size: catalogItem?.size,
    localReady: Boolean(catalogItem?.localReady),
    canInstallLocal: Boolean(
      catalogItem &&
      !catalogItem.downloadOnly &&
      catalogSource.value === "local"
    ),
    installed: Boolean(installedItem),
    enabled: Boolean(installedItem?.enabled),
    source: installedItem?.source || (catalogItem ? catalogSource.value : ""),
    devUrl: installedItem?.devUrl || "",
    entryUrl: installedItem?.entryUrl || "",
    installedAt: installedItem?.installedAt || 0
  }
})

const activeDetailLogo = computed(() =>
  activeDetail.value ? getPluginLogoUrl(activeDetail.value) : ""
)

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
  (next) => {
    closeDetail()
    if (next === "catalog" && !catalogPlugins.value.length) {
      loadCatalog(localCatalogDir.value ? "local" : "remote")
    }
  }
)

watch(
  () => props.config?.localCatalogDir,
  (next) => {
    if (typeof next === "string" && next !== localCatalogDir.value) {
      localCatalogDir.value = next
    }
  }
)

function describePermission(code) {
  return permissionDescriptions[code] || "宿主受控能力权限"
}

function formatSourceLabel(source) {
  if (source === "local") return "本地插件仓库"
  if (source === "remote") return "GitHub Release"
  if (source === "zip") return "本地 ZIP 包"
  return "未知来源"
}

function formatInstalledAt(timestamp) {
  const date = new Date(Number(timestamp || 0))
  if (Number.isNaN(date.getTime())) return "—"
  return date.toLocaleString("zh-CN")
}

function openDetail(pluginId) {
  selectedPluginId.value = pluginId
  confirmUninstallId.value = ""
  const installedItem = props.installed.find((item) => item.id === pluginId)
  devUrlDraft.value = installedItem?.devUrl || ""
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
  if (activeDetail.value) {
    closeDetail()
  }
}

async function pickLocalCatalogDir() {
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
  if (configPending.value) return
  configPending.value = true
  try {
    const res = await pluginApi.saveConfig({
      localCatalogDir: localCatalogDir.value
    })
    emit("changed", res)
    createMessage.success("插件仓库配置已保存")
    if (localCatalogDir.value) {
      await loadCatalog("local")
    }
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
  try {
    const res = await pluginApi.catalog({
      source,
      localCatalogDir: localCatalogDir.value || undefined
    })
    if (requestId !== catalogRequest) return
    catalogSource.value = res.source || source
    catalogPlugins.value = res.plugins || []
    catalogNotice.value = res.notice || ""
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
  if (pluginLocked(item.id)) return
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
    if (revision === downloadRevisions.get(item.id))
      applyDownloadState(res?.download)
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
    if (revision === downloadRevisions.get(pluginId))
      applyDownloadState(res?.download)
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

async function saveDevUrl(pluginId) {
  if (pluginLocked(pluginId)) return
  pendingPlugins.add(pluginId)
  try {
    const res = await pluginApi.setDevUrl({
      pluginId,
      devUrl: devUrlDraft.value
    })
    emit("changed", res)
    createMessage.success(
      devUrlDraft.value ? "已启用本地开发地址" : "已恢复使用已安装包"
    )
  } catch (error) {
    createMessage.error(error?.message || "保存开发地址失败")
  } finally {
    pendingPlugins.delete(pluginId)
  }
}

async function clearDevUrl(pluginId) {
  devUrlDraft.value = ""
  await saveDevUrl(pluginId)
}

async function uninstallPlugin(pluginId) {
  if (pluginLocked(pluginId)) return
  pendingPlugins.add(pluginId)
  try {
    const res = await pluginApi.uninstall({ pluginId })
    emit("changed", res)
    confirmUninstallId.value = ""
    createMessage.success("插件已删除")
    if (catalogPlugins.value.length) {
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
      if (revisions.get(id) === downloadRevisions.get(id))
        applyDownloadState(state)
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
    loadCatalog(localCatalogDir.value ? "local" : "remote")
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
    border-bottom: 1px solid var(--color-line-strong);

    .plugin-head-left {
      display: flex;
      min-width: 0;
      align-items: center;
      gap: 10px;

      .plugin-head-divider {
        width: 1px;
        height: 18px;
        background: var(--color-line-strong);
      }

      .plugin-head-title {
        margin: 0;
        color: var(--color-text);
        font-size: var(--font-size-xl);
        line-height: 1.2;
        white-space: nowrap;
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
        border-radius: 8px;
        background: var(--color-panel-soft);

        .plugin-source-pill {
          height: 30px;
          padding: 0 12px;
          border: 1px solid transparent;
          border-radius: 6px;
          background: transparent;
          color: var(--color-text-muted);
          cursor: pointer;
          font-size: var(--font-size-sm);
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

  .plugin-config-row {
    display: flex;
    flex: none;
    align-items: center;
    gap: 8px;
    padding: 10px 14px;
    border: 1px solid var(--color-line);
    border-radius: 10px;
    background: var(--color-panel);

    .plugin-config-label {
      flex: none;
      color: var(--color-text-muted);
      font-size: var(--font-size-sm);
      white-space: nowrap;
    }
  }

  .plugin-input {
    min-width: 0;
    flex: 1;
    height: 36px;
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

  .plugin-btn,
  :deep(.plugin-download-controls .plugin-btn) {
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    gap: 6px;
    height: 36px;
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
        opacity: 0.92;
      }
    }

    &.is-danger {
      color: var(--color-danger);

      &:hover:not(:disabled) {
        border-color: var(--color-danger);
        background: var(--color-danger-soft);
      }
    }

    &.is-danger-solid {
      border-color: var(--color-danger);
      background: var(--color-danger);
      color: #ffffff;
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

    .is-spinning {
      animation: plugin-spin 0.9s linear infinite;
    }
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

      .plugin-detail-close {
        width: 32px;
        height: 32px;
        padding: 0;
        color: var(--color-text-muted);
      }
    }

    .plugin-confirm-body {
      padding: 18px 20px;

      .plugin-confirm-desc {
        margin: 0;
        color: var(--color-text-muted);
        font-size: var(--font-size-sm);
        line-height: 1.6;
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

  .plugin-chip {
    padding: 2px 9px;
    border: 1px solid var(--color-line);
    border-radius: 999px;
    background: var(--color-panel-soft);
    color: var(--color-text-muted);
    font-size: var(--font-size-xs);
    white-space: nowrap;

    &.is-success {
      border-color: var(--color-success-line);
      background: var(--color-success-soft);
      color: var(--color-success);
    }

    &.is-primary {
      border-color: var(--color-info-line);
      background: var(--color-primary-soft);
      color: var(--color-primary);
    }

    &.is-muted {
      color: var(--color-text-soft);
    }
  }

  .plugin-mono {
    font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
    overflow-wrap: anywhere;
  }

  .plugin-catalog-notice {
    margin: 0;
    color: var(--color-text-muted);
    font-size: var(--font-size-sm);
  }

  .plugin-error-banner {
    margin: 0;
    padding: 10px 14px;
    border: 1px solid var(--color-danger-line);
    border-radius: 8px;
    background: var(--color-danger-soft);
    color: var(--color-danger);
    font-size: var(--font-size-sm);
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
      max-width: 360px;
      height: 36px;
      align-items: center;
      gap: 8px;
      padding: 0 10px 0 12px;
      border: 1px solid var(--color-line-strong);
      border-radius: 8px;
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
        flex: none;
        width: 22px;
        height: 22px;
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

    .plugin-filter-pills {
      display: inline-flex;
      flex: none;
      align-items: center;
      gap: 4px;
      padding: 3px;
      border: 1px solid var(--color-line);
      border-radius: 8px;
      background: var(--color-panel-soft);

      .plugin-filter-pill {
        display: inline-flex;
        height: 30px;
        align-items: center;
        justify-content: center;
        gap: 6px;
        padding: 0 10px;
        border: 1px solid transparent;
        border-radius: 6px;
        background: transparent;
        color: var(--color-text-muted);
        cursor: pointer;
        font-size: var(--font-size-sm);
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
      border-radius: 10px;
      background: rgba(255, 255, 255, 0.72);
      color: var(--color-text-muted);
      font-size: var(--font-size-sm);
      backdrop-filter: blur(2px);
    }
  }

  .plugin-list {
    display: flex;
    min-height: 0;
    flex: 1;
    flex-direction: column;
    gap: 10px;
    overflow: auto;
    padding-right: 4px;

    .plugin-card {
      display: flex;
      align-items: center;
      justify-content: space-between;
      gap: 16px;
      padding: 16px 18px;
      border: 1px solid var(--color-line);
      border-radius: 10px;
      background: var(--color-panel);
      transition:
        border-color 0.15s ease,
        background-color 0.15s ease;

      &:hover {
        border-color: var(--color-line-strong);
      }

      .plugin-card-icon {
        display: inline-grid;
        width: 42px;
        height: 42px;
        flex: none;
        place-items: center;
        overflow: hidden;
        border-radius: 10px;

        .plugin-logo-img {
          width: 100%;
          height: 100%;
          object-fit: contain;
          display: block;
        }
      }

      .plugin-card-main {
        display: flex;
        min-width: 0;
        flex: 1;
        flex-direction: column;
        gap: 6px;

        .plugin-card-head {
          display: flex;
          flex-wrap: wrap;
          align-items: center;
          gap: 8px;

          .plugin-card-name {
            color: var(--color-text);
            font-size: var(--font-size-base);
          }
        }

        .plugin-card-desc {
          margin: 0;
          color: var(--color-text-muted);
          font-size: var(--font-size-sm);
          line-height: 1.5;
        }

        .plugin-card-meta {
          display: flex;
          flex-wrap: wrap;
          align-items: center;
          gap: 6px;

          .plugin-card-id {
            color: var(--color-text-soft);
            font-size: var(--font-size-xs);
          }

          .plugin-meta-dot {
            color: var(--color-text-soft);
            font-size: var(--font-size-xs);
          }

          .plugin-perm-tag {
            padding: 1px 7px;
            border: 1px solid var(--color-line);
            border-radius: 5px;
            background: var(--color-panel-soft);
            color: var(--color-text-muted);
            font-family:
              ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
            font-size: var(--font-size-xs);
          }

          .plugin-perm-more {
            color: var(--color-text-soft);
            font-size: var(--font-size-xs);
          }
        }
      }

      .plugin-card-actions {
        display: flex;
        flex: none;
        align-items: center;
        gap: 8px;
      }
    }
  }

  .plugin-empty {
    display: flex;
    min-height: 240px;
    flex: 1;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 10px;
    border: 1px dashed var(--color-line-strong);
    border-radius: 10px;
    background: var(--color-panel);
    color: var(--color-text-muted);
    text-align: center;

    .plugin-empty-title {
      margin: 0;
      color: var(--color-text);
      font-size: var(--font-size-base);
    }

    .plugin-empty-desc {
      margin: 0;
      font-size: var(--font-size-sm);
    }
  }

  .plugin-detail-modal {
    :deep(.base-modal__panel) {
      width: min(760px, calc(100vw - 48px));
    }

    :deep(.base-modal__header) {
      padding: 18px 22px 14px;
      border-bottom: 1px solid var(--color-line);
    }

    :deep(.base-modal__content) {
      padding: 0;
    }

    .plugin-detail-header {
      display: flex;
      width: 100%;
      min-width: 0;
      align-items: flex-start;
      gap: 14px;

      .plugin-detail-icon {
        display: inline-grid;
        width: 44px;
        height: 44px;
        flex: none;
        place-items: center;
        overflow: hidden;
        border-radius: 10px;
      }

      .plugin-logo-img {
        width: 100%;
        height: 100%;
        object-fit: contain;
        display: block;
      }

      .plugin-detail-heading {
        display: flex;
        min-width: 0;
        flex: 1;
        flex-direction: column;
        gap: 6px;

        .plugin-detail-title {
          margin: 0;
          color: var(--color-text);
          font-size: var(--font-size-lg);
          line-height: 1.3;
        }

        .plugin-detail-badges {
          display: flex;
          flex-wrap: wrap;
          align-items: center;
          gap: 6px;
        }
      }

      .plugin-detail-close {
        width: 34px;
        height: 34px;
        padding: 0;
        color: var(--color-text-muted);
      }
    }

    .plugin-detail-panel {
      display: flex;
      min-height: 0;
      flex: 1;
      flex-direction: column;
      overflow: hidden;

      .plugin-detail-body {
        display: flex;
        min-height: 0;
        flex: 1;
        flex-direction: column;
        gap: 16px;
        overflow: auto;
        padding: 16px 22px;

        .plugin-detail-desc {
          margin: 0;
          color: var(--color-text-muted);
          font-size: var(--font-size-sm);
          line-height: 1.6;
        }

        .plugin-detail-section {
          display: flex;
          flex-direction: column;
          gap: 10px;

          .plugin-detail-section-title {
            display: flex;
            align-items: center;
            gap: 6px;
            margin: 0;
            color: var(--color-text);
            font-size: var(--font-size-base);

            .plugin-detail-section-count {
              padding: 0 7px;
              border-radius: 999px;
              background: var(--color-panel-soft);
              color: var(--color-text-muted);
              font-size: var(--font-size-xs);
            }
          }

          .plugin-meta-grid {
            display: grid;
            grid-template-columns: repeat(2, minmax(0, 1fr));
            gap: 10px 14px;
            margin: 0;
            padding: 14px 16px;
            border: 1px solid var(--color-line);
            border-radius: 10px;
            background: var(--color-panel);

            .plugin-meta-cell {
              display: flex;
              min-width: 0;
              flex-direction: column;
              gap: 3px;

              dt {
                color: var(--color-text-soft);
                font-size: var(--font-size-xs);
              }

              dd {
                margin: 0;
                color: var(--color-text);
                font-size: var(--font-size-sm);
                overflow-wrap: anywhere;
              }
            }
          }

          .plugin-perm-list {
            display: flex;
            flex-direction: column;
            gap: 8px;

            .plugin-perm-item {
              display: flex;
              align-items: flex-start;
              gap: 10px;
              padding: 10px 14px;
              border: 1px solid var(--color-line);
              border-radius: 8px;
              background: var(--color-panel);

              .plugin-perm-icon {
                flex: none;
                margin-top: 2px;
                color: var(--color-primary);
              }

              .plugin-perm-copy {
                display: flex;
                min-width: 0;
                flex-direction: column;
                gap: 2px;

                .plugin-perm-code {
                  color: var(--color-text);
                  font-size: var(--font-size-sm);
                }

                .plugin-perm-desc {
                  color: var(--color-text-muted);
                  font-size: var(--font-size-xs);
                }
              }
            }
          }

          .plugin-detail-muted {
            margin: 0;
            padding: 12px 14px;
            border: 1px dashed var(--color-line);
            border-radius: 8px;
            color: var(--color-text-muted);
            font-size: var(--font-size-sm);
          }

          .plugin-runtime-box {
            display: flex;
            flex-direction: column;
            gap: 10px;
            padding: 14px 16px;
            border: 1px solid var(--color-line);
            border-radius: 10px;
            background: var(--color-panel-soft);

            .plugin-runtime-row {
              display: flex;
              align-items: center;
              gap: 10px;

              .plugin-runtime-value {
                min-width: 0;
                flex: 1;
                color: var(--color-text);
                font-size: var(--font-size-sm);
                overflow-wrap: anywhere;
              }
            }

            .plugin-dev-editor {
              display: flex;
              align-items: center;
              gap: 8px;
            }

            .plugin-runtime-label {
              flex: none;
              width: 72px;
              color: var(--color-text-muted);
              font-size: var(--font-size-sm);
            }
          }
        }
      }

      .plugin-detail-actions {
        display: flex;
        flex: none;
        align-items: center;
        justify-content: flex-end;
        gap: 8px;
        padding: 12px 22px 18px;
        border-top: 1px solid var(--color-line);
        background: var(--color-panel);
      }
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
