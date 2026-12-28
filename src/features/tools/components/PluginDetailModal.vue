<template>
  <BaseModal class="plugin-detail-modal" @close="$emit('close')">
    <template #header>
      <div class="plugin-detail-header">
        <div class="plugin-detail-icon" aria-hidden="true">
          <img
            v-if="logoUrl"
            :src="logoUrl"
            alt=""
            class="plugin-detail-logo"
          />
          <Blocks v-else :size="22" />
        </div>
        <div class="plugin-detail-heading">
          <div class="plugin-detail-title-row">
            <h2 class="plugin-detail-title">{{ detail.name }}</h2>
            <span
              v-if="currentVersion && !hasUpdate"
              class="plugin-version-pill"
            >
              v{{ currentVersion }}
            </span>
            <span
              v-if="detail.installed"
              class="plugin-status-pill"
              :class="detail.enabled ? 'is-success' : 'is-muted'"
            >
              <span class="plugin-status-dot" />
              {{ detail.enabled ? "已启用" : "已禁用" }}
            </span>
            <span v-else class="plugin-status-pill is-muted">未安装</span>
            <span v-if="hasUpdate" class="plugin-status-pill is-primary">
              v{{ detail.installedVersion }} → v{{ detail.catalogVersion }}
            </span>
            <span
              v-if="hasUpdate && updateIgnored"
              class="plugin-status-pill is-muted"
            >
              已忽略此版本
            </span>
          </div>
        </div>
        <button
          class="plugin-icon-btn"
          type="button"
          aria-label="关闭插件详情"
          @click="$emit('close')"
        >
          <X :size="18" aria-hidden="true" />
        </button>
      </div>
    </template>

    <div class="plugin-detail-panel">
      <nav class="plugin-detail-tabs" role="tablist" aria-label="插件详情视图">
        <button
          class="plugin-detail-tab"
          :class="{ 'is-active': activeTab === 'overview' }"
          type="button"
          role="tab"
          :aria-selected="activeTab === 'overview'"
          @click="activeTab = 'overview'"
        >
          <span>概览</span>
        </button>
        <button
          class="plugin-detail-tab"
          :class="{ 'is-active': activeTab === 'permissions' }"
          type="button"
          role="tab"
          :aria-selected="activeTab === 'permissions'"
          @click="activeTab = 'permissions'"
        >
          <span>权限与安全</span>
          <span
            class="plugin-detail-tab-count"
            :class="{ 'is-warning': hasElevatedPermission }"
          >
            {{ detail.permissions.length }}
          </span>
        </button>
        <button
          v-if="changelogEntries.length"
          class="plugin-detail-tab"
          :class="{ 'is-active': activeTab === 'changelog' }"
          type="button"
          role="tab"
          :aria-selected="activeTab === 'changelog'"
          @click="activeTab = 'changelog'"
        >
          <span>更新日志</span>
          <span
            class="plugin-detail-tab-count"
            :class="{ 'is-update': hasUpdate }"
          >
            {{ changelogEntries.length }}
          </span>
        </button>
      </nav>

      <!-- 下载控件固定在滚动区上方，切换标签页时仍可随时查看进度与操作。 -->
      <div v-if="downloadState" class="plugin-detail-download">
        <PluginDownloadControls
          :plugin-name="detail.name"
          :state="downloadState"
          :installed="detail.installed"
          :pending="pending"
          block
          @start="$emit('install-remote')"
          @pause="$emit('pause-download')"
          @cancel="$emit('cancel-download')"
        />
      </div>

      <div class="plugin-detail-body">
        <template v-if="activeTab === 'overview'">
          <section
            v-if="latestChangelog"
            class="plugin-detail-section"
            :class="{ 'is-update': hasUpdate }"
          >
            <div class="plugin-detail-section-head">
              <h3 class="plugin-detail-section-title">
                <span>{{ hasUpdate ? "新版本内容" : "最近更新" }}</span>
                <span class="plugin-changelog-badge">
                  v{{ latestChangelog.version }}
                </span>
              </h3>
              <button
                v-if="changelogEntries.length > 1"
                class="plugin-link-btn"
                type="button"
                @click="activeTab = 'changelog'"
              >
                <span>查看全部 {{ changelogEntries.length }} 个版本</span>
                <ChevronRight :size="14" aria-hidden="true" />
              </button>
            </div>
            <div class="plugin-latest-card">
              <ul class="plugin-changelog-list">
                <li
                  v-for="(item, idx) in latestChangelog.items"
                  :key="idx"
                  class="plugin-changelog-item"
                >
                  <span class="plugin-changelog-bullet" aria-hidden="true" />
                  <span class="plugin-changelog-text">
                    <template v-for="(seg, segIdx) in item" :key="segIdx">
                      <code v-if="seg.code" class="plugin-inline-code">{{
                        seg.text
                      }}</code>
                      <template v-else>{{ seg.text }}</template>
                    </template>
                  </span>
                </li>
              </ul>
            </div>
          </section>

          <section class="plugin-detail-section">
            <h3 class="plugin-detail-section-title">基本信息</h3>
            <dl class="plugin-meta-grid">
              <div v-if="detail.description" class="plugin-meta-cell is-full">
                <dt>插件简介</dt>
                <dd class="plugin-meta-desc">{{ detail.description }}</dd>
              </div>
              <div class="plugin-meta-cell">
                <dt>插件 ID</dt>
                <dd class="plugin-mono">{{ detail.id }}</dd>
              </div>
              <div class="plugin-meta-cell">
                <dt>仓库版本</dt>
                <dd>v{{ detail.catalogVersion || detail.version }}</dd>
              </div>
              <div class="plugin-meta-cell">
                <dt>已安装版本</dt>
                <dd>
                  {{
                    detail.installed ? `v${detail.installedVersion}` : "未安装"
                  }}
                </dd>
              </div>
              <div class="plugin-meta-cell">
                <dt>安装来源</dt>
                <dd>{{ formatSourceLabel(detail.source) }}</dd>
              </div>
              <div class="plugin-meta-cell">
                <dt>宿主 API 版本</dt>
                <dd>v{{ detail.apiVersion || 1 }}</dd>
              </div>
              <div class="plugin-meta-cell">
                <dt>最低应用版本</dt>
                <dd>{{ detail.minAppVersion || "无要求" }}</dd>
              </div>
              <div v-if="detail.releaseTag" class="plugin-meta-cell">
                <dt>发布标签</dt>
                <dd class="plugin-mono">{{ detail.releaseTag }}</dd>
              </div>
              <div v-if="detail.installedAt" class="plugin-meta-cell">
                <dt>安装时间</dt>
                <dd>{{ formatInstalledAt(detail.installedAt) }}</dd>
              </div>
            </dl>
          </section>
        </template>

        <section
          v-else-if="activeTab === 'permissions'"
          class="plugin-detail-section"
        >
          <div class="plugin-perm-list">
            <div
              v-for="perm in detail.permissions"
              :key="perm"
              class="plugin-perm-item"
              :class="{ 'is-elevated': perm === 'backend.process' }"
            >
              <ShieldAlert
                v-if="perm === 'backend.process'"
                :size="16"
                class="plugin-perm-icon is-warning"
              />
              <ShieldCheck v-else :size="16" class="plugin-perm-icon" />
              <div class="plugin-perm-copy">
                <div class="plugin-perm-head">
                  <span class="plugin-perm-title">
                    {{ permissionTitle(perm) }}
                  </span>
                  <span class="plugin-perm-code plugin-mono">{{ perm }}</span>
                </div>
                <span class="plugin-perm-desc">
                  {{ permissionDescription(perm) }}
                </span>
              </div>
            </div>
            <div class="plugin-perm-item">
              <ShieldCheck :size="16" class="plugin-perm-icon" />
              <div class="plugin-perm-copy">
                <div class="plugin-perm-head">
                  <span class="plugin-perm-title">备份与恢复</span>
                  <span class="plugin-perm-code plugin-mono">backup</span>
                </div>
                <span class="plugin-perm-desc">
                  {{
                    detail.backupRequested
                      ? detail.backupGranted
                        ? "插件已申请并获得备份权限，可导出和恢复自己的业务数据"
                        : "插件已申请备份权限，但需要你明确授权后才能使用"
                      : "插件未申请备份权限"
                  }}
                </span>
              </div>
              <button
                v-if="detail.installed && detail.backupRequested"
                class="plugin-btn plugin-perm-action"
                type="button"
                :disabled="locked"
                @click="
                  $emit('toggle-backup-permission', {
                    granted: !detail.backupGranted
                  })
                "
              >
                {{ detail.backupGranted ? "撤销授权" : "允许备份" }}
              </button>
            </div>
          </div>
          <p
            v-if="!detail.permissions.length && !detail.backupRequested"
            class="plugin-detail-muted"
          >
            该插件不申请任何额外系统或模型权限，仅在沙箱视图中独立运行。
          </p>
        </section>

        <section v-else class="plugin-changelog-timeline">
          <article
            v-for="entry in changelogEntries"
            :key="entry.version"
            class="plugin-timeline-item"
          >
            <div class="plugin-timeline-axis" aria-hidden="true">
              <span
                class="plugin-timeline-dot"
                :class="{ 'is-latest': entry.isLatest }"
              />
              <span class="plugin-timeline-line" />
            </div>
            <div class="plugin-timeline-card">
              <header class="plugin-changelog-version">
                <span class="plugin-mono">v{{ entry.version }}</span>
                <span v-if="entry.isLatest" class="plugin-changelog-badge">
                  最新
                </span>
                <span
                  v-if="entry.isInstalled"
                  class="plugin-changelog-badge is-current"
                >
                  当前版本
                </span>
              </header>
              <ul class="plugin-changelog-list">
                <li
                  v-for="(item, idx) in entry.items"
                  :key="idx"
                  class="plugin-changelog-item"
                >
                  <span class="plugin-changelog-bullet" aria-hidden="true" />
                  <span class="plugin-changelog-text">
                    <template v-for="(seg, segIdx) in item" :key="segIdx">
                      <code v-if="seg.code" class="plugin-inline-code">{{
                        seg.text
                      }}</code>
                      <template v-else>{{ seg.text }}</template>
                    </template>
                  </span>
                </li>
              </ul>
            </div>
          </article>
        </section>
      </div>

      <footer
        v-if="detail.installed || detail.canInstallLocal || canInstallRemote"
        class="plugin-detail-actions"
      >
        <div class="plugin-detail-actions-left">
          <button
            v-if="detail.installed"
            class="plugin-btn is-danger-ghost"
            type="button"
            :disabled="locked"
            @click="$emit('request-uninstall')"
          >
            <Trash2 :size="15" />
            <span>删除插件</span>
          </button>
          <button
            v-if="hasUpdate"
            class="plugin-btn"
            type="button"
            :disabled="locked"
            :title="
              updateIgnored
                ? `恢复工具中心对 v${detail.catalogVersion} 的更新提示`
                : `在工具中心隐藏 v${detail.catalogVersion} 的更新提示，后续新版本仍会提示`
            "
            @click="
              $emit('toggle-ignore-update', {
                pluginId: detail.id,
                version: detail.catalogVersion
              })
            "
          >
            <BellOff v-if="!updateIgnored" :size="15" />
            <Bell v-else :size="15" />
            <span>{{ updateIgnored ? "取消忽略" : "忽略此版本" }}</span>
          </button>
        </div>

        <div class="plugin-detail-actions-right">
          <button
            v-if="detail.installed"
            class="plugin-btn"
            type="button"
            :disabled="locked"
            @click="$emit('toggle-enabled')"
          >
            <Power :size="15" />
            <span>{{ detail.enabled ? "禁用" : "启用" }}</span>
          </button>

          <button
            v-if="detail.canInstallLocal"
            class="plugin-btn"
            :class="{ 'is-primary': !detail.installed || hasUpdate }"
            type="button"
            :disabled="locked || !detail.localReady"
            :title="
              detail.localReady
                ? '从本地构建产物或 ZIP 包安装'
                : '请先在本地仓库构建或打包该插件'
            "
            @click="$emit('install-local')"
          >
            <Download :size="15" />
            <span>
              {{
                !detail.installed
                  ? "本地安装"
                  : hasUpdate
                    ? "本地更新"
                    : "重新安装"
              }}
            </span>
          </button>

          <!-- 生产环境仅在未安装或有新版本时显示；开发环境额外允许覆盖重装。 -->
          <button
            v-if="canInstallRemote && (!detail.installed || hasUpdate || isDev)"
            class="plugin-btn"
            :class="{ 'is-primary': !detail.installed || hasUpdate }"
            type="button"
            :disabled="locked"
            :title="
              detail.installed && !hasUpdate
                ? '开发环境下重新下载并覆盖安装当前版本'
                : undefined
            "
            @click="$emit('install-remote')"
          >
            <RotateCw v-if="detail.installed && !hasUpdate" :size="15" />
            <Download v-else :size="15" />
            <span>
              {{
                !detail.installed
                  ? "安装插件"
                  : hasUpdate
                    ? `更新到 v${detail.catalogVersion}`
                    : "重新安装"
              }}
            </span>
          </button>

          <button
            v-if="detail.installed && detail.enabled"
            class="plugin-btn"
            :class="{ 'is-primary': !canInstallRemote || !hasUpdate }"
            type="button"
            @click="$emit('open-plugin')"
          >
            <ExternalLink :size="15" />
            <span>打开插件</span>
          </button>
        </div>
      </footer>
    </div>
  </BaseModal>
</template>

<script setup>
import { computed, ref, watch } from "vue"
import {
  Bell,
  BellOff,
  Blocks,
  ChevronRight,
  Download,
  ExternalLink,
  Power,
  RotateCw,
  ShieldAlert,
  ShieldCheck,
  Trash2,
  X
} from "lucide-vue-next"
import BaseModal from "@/components/BaseModal.vue"
import PluginDownloadControls from "./PluginDownloadControls.vue"
import { isNewerVersion, compareVersions } from "@/features/tools/version"

const props = defineProps({
  detail: { type: Object, required: true },
  logoUrl: { type: String, default: "" },
  downloadState: { type: Object, default: null },
  pending: { type: Boolean, default: false },
  locked: { type: Boolean, default: false },
  updateIgnored: { type: Boolean, default: false }
})

const emit = defineEmits([
  "close",
  "open-plugin",
  "install-local",
  "install-remote",
  "pause-download",
  "cancel-download",
  "toggle-enabled",
  "toggle-backup-permission",
  "request-uninstall",
  "toggle-ignore-update"
])

const isDev = import.meta.env.DEV
const activeTab = ref("overview")

watch(
  () => props.detail.id,
  () => {
    activeTab.value = "overview"
  }
)

const currentVersion = computed(() =>
  props.detail.installed
    ? props.detail.installedVersion || props.detail.version || ""
    : props.detail.catalogVersion || props.detail.version || ""
)

const hasElevatedPermission = computed(
  () =>
    Array.isArray(props.detail.permissions) &&
    props.detail.permissions.includes("backend.process")
)

const hasUpdate = computed(() =>
  Boolean(
    props.detail.installed &&
    props.detail.catalogVersion &&
    props.detail.installedVersion &&
    isNewerVersion(props.detail.catalogVersion, props.detail.installedVersion)
  )
)

// 将更新日志按行拆分并解析反引号行内代码，避免直接显示原始 Markdown 符号。
function parseChangelogNotes(notes) {
  return String(notes || "")
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter(Boolean)
    .map((line) => line.replace(/^[-*•]\s+/, ""))
    .map((line) => {
      const segments = []
      const parts = line.split(/(`[^`]+`)/g)
      for (const part of parts) {
        if (!part) continue
        if (part.startsWith("`") && part.endsWith("`") && part.length > 2) {
          segments.push({ text: part.slice(1, -1), code: true })
        } else {
          segments.push({ text: part, code: false })
        }
      }
      return segments.length ? segments : [{ text: line, code: false }]
    })
}

// 展示每个版本的更新日志（按版本号从新到旧）；旧目录缺少 changelogHistory 时退回单条 changelog。
const changelogEntries = computed(() => {
  const latestVersion =
    props.detail.catalogVersion || props.detail.version || ""
  const installedVersion = props.detail.installed
    ? props.detail.installedVersion || ""
    : ""
  const history = Array.isArray(props.detail.changelogHistory)
    ? props.detail.changelogHistory.filter(
        (entry) => entry && String(entry.notes || "").trim()
      )
    : []
  const list = history.length
    ? history
        .map((entry) => ({
          version: String(entry.version || "").trim() || latestVersion,
          notes: String(entry.notes)
        }))
        .sort((a, b) => compareVersions(b.version, a.version))
    : props.detail.changelog
      ? [{ version: latestVersion, notes: props.detail.changelog }]
      : []
  return list.map((entry) => ({
    ...entry,
    items: parseChangelogNotes(entry.notes),
    isLatest:
      Boolean(entry.version) &&
      Boolean(latestVersion) &&
      compareVersions(entry.version, latestVersion) === 0,
    isInstalled:
      Boolean(entry.version) &&
      Boolean(installedVersion) &&
      compareVersions(entry.version, installedVersion) === 0
  }))
})

const latestChangelog = computed(() => changelogEntries.value[0] || null)

// 仅远程目录且带下载地址时可发起下载；本地目录走底部的本地安装按钮。
const canInstallRemote = computed(() =>
  Boolean(!props.detail.canInstallLocal && props.detail.downloadUrl)
)

const permissionMeta = {
  "system.openExternal": {
    title: "打开外部链接",
    desc: "允许调用系统默认浏览器打开外部链接"
  },
  "system.saveFile": {
    title: "保存文件",
    desc: "允许弹出文件保存对话框选择导出路径"
  },
  "desktop.badge": {
    title: "悬浮窗角标",
    desc: "允许插件在悬浮窗显示未读数量"
  },
  "files.drop": {
    title: "文件拖拽",
    desc: "允许接收当前插件区域的本机拖拽文件路径"
  },
  "system.notifications": {
    title: "系统通知",
    desc: "允许插件发送系统通知"
  },
  "system.selectFiles": {
    title: "选择本地文件",
    desc: "允许用户选择本机文件"
  },
  "system.selectDirectory": {
    title: "选择本地目录",
    desc: "允许用户选择本地目录"
  },
  "system.openPath": {
    title: "打开本地路径",
    desc: "允许在系统文件管理器中打开本地文件或目录"
  },
  "ai.context": {
    title: "读取模型状态",
    desc: "允许读取当前已配置的模型名称与可用状态（不含密钥）"
  },
  "ai.request": {
    title: "调用宿主模型网关",
    desc: "允许通过宿主模型网关发起流式 AI 对话与工具调用请求"
  },
  "storage.read": {
    title: "读取私有存储",
    desc: "允许读取当前插件私有隔离存储中的数据"
  },
  "storage.write": {
    title: "写入私有存储",
    desc: "允许写入和删除当前插件私有隔离存储中的数据"
  },
  "assistant.editor": {
    title: "助手编辑器联动",
    desc: "允许响应桌面助手发起的 JSON 读写联动请求"
  },
  "cli.paths": {
    title: "读取 CLI 目录",
    desc: "允许插件后端获取已配置 CLI 的安装状态与配置目录"
  },
  "codex.accounts": {
    title: "读取 Codex 账号",
    desc: "允许插件后端通过受控通道调用已登录的 Codex 官方账号能力"
  },
  "backend.process": {
    title: "运行本地后端进程",
    desc: "以当前用户权限运行插件自带的本地程序，仅安装可信来源的插件"
  }
}

function permissionTitle(code) {
  return permissionMeta[code]?.title || "受控扩展权限"
}

function permissionDescription(code) {
  return permissionMeta[code]?.desc || "宿主受控能力权限"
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
</script>

<style scoped lang="less">
.plugin-detail-modal {
  :deep(.base-modal__panel) {
    width: min(740px, calc(100vw - 48px));
  }

  :deep(.base-modal__header) {
    padding: 16px 22px;
    border-bottom: 1px solid var(--color-line);
  }

  :deep(.base-modal__content) {
    padding: 0;
  }

  .plugin-detail-header {
    display: flex;
    width: 100%;
    min-width: 0;
    align-items: center;
    gap: 14px;

    .plugin-detail-icon {
      display: inline-flex;
      width: 48px;
      height: 48px;
      flex: none;
      align-items: center;
      justify-content: center;
      overflow: hidden;
      border-radius: 12px;
      background: var(--color-panel-soft);
      color: var(--color-primary);

      .plugin-detail-logo {
        display: block;
        width: 100%;
        height: 100%;
        object-fit: contain;
      }
    }

    .plugin-detail-heading {
      display: flex;
      min-width: 0;
      flex: 1;
      flex-direction: column;
      gap: 5px;

      .plugin-detail-title-row {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 8px;

        .plugin-detail-title {
          margin: 0;
          color: var(--color-text);
          font-size: var(--font-size-lg);
          line-height: 1.3;
        }

        .plugin-version-pill {
          padding: 2px 8px;
          border: 1px solid var(--color-line);
          border-radius: 999px;
          background: var(--color-panel-soft);
          color: var(--color-text-muted);
          font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
          font-size: var(--font-size-xs);
          line-height: 1.4;
          white-space: nowrap;
        }
      }
    }

    .plugin-icon-btn {
      display: inline-flex;
      width: 32px;
      height: 32px;
      flex: none;
      align-items: center;
      justify-content: center;
      padding: 0;
      border: 1px solid transparent;
      border-radius: 8px;
      background: transparent;
      color: var(--color-text-muted);
      cursor: pointer;
      transition:
        border-color 0.15s ease,
        background-color 0.15s ease,
        color 0.15s ease;

      &:hover {
        border-color: var(--color-line);
        background: var(--color-panel-soft);
        color: var(--color-text);
      }
    }
  }

  .plugin-status-pill {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 2px 9px;
    border: 1px solid var(--color-line);
    border-radius: 999px;
    background: var(--color-panel-soft);
    color: var(--color-text-muted);
    font-size: var(--font-size-xs);
    white-space: nowrap;

    .plugin-status-dot {
      width: 6px;
      height: 6px;
      border-radius: 50%;
      background: currentColor;
    }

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

  .plugin-detail-panel {
    display: flex;
    min-height: 0;
    flex: 1;
    flex-direction: column;
    overflow: hidden;

    .plugin-detail-tabs {
      display: flex;
      flex: none;
      align-items: center;
      gap: 4px;
      padding: 0 22px;
      border-bottom: 1px solid var(--color-line);
      background: var(--color-panel);

      .plugin-detail-tab {
        position: relative;
        display: inline-flex;
        align-items: center;
        gap: 6px;
        height: 40px;
        padding: 0 12px;
        border: 0;
        background: transparent;
        color: var(--color-text-muted);
        cursor: pointer;
        font-size: var(--font-size-sm);
        transition: color 0.15s ease;

        &::after {
          content: "";
          position: absolute;
          right: 8px;
          bottom: 0;
          left: 8px;
          height: 2px;
          border-radius: 2px 2px 0 0;
          background: transparent;
          transition: background-color 0.15s ease;
        }

        &:hover {
          color: var(--color-text);
        }

        &.is-active {
          color: var(--color-primary);

          &::after {
            background: var(--color-primary);
          }

          .plugin-detail-tab-count:not(.is-warning) {
            background: var(--color-primary-soft);
            color: var(--color-primary);
          }
        }

        .plugin-detail-tab-count {
          padding: 1px 7px;
          border-radius: 999px;
          background: var(--color-panel-soft);
          color: var(--color-text-muted);
          font-size: var(--font-size-xs);
          line-height: 1.35;

          &.is-update {
            background: var(--color-primary-soft);
            color: var(--color-primary);
          }

          &.is-warning {
            background: var(--color-warning-soft);
            color: var(--color-warning);
          }
        }
      }
    }

    .plugin-detail-download {
      flex: none;
      padding: 14px 22px 0;
    }

    .plugin-detail-body {
      display: flex;
      min-height: 0;
      flex: 1;
      flex-direction: column;
      gap: 18px;
      overflow-y: auto;
      padding: 18px 22px;
      scrollbar-gutter: stable;
      scrollbar-width: thin;
      scrollbar-color: var(--color-line-strong) transparent;

      &::-webkit-scrollbar {
        width: 6px;
        height: 6px;
      }

      &::-webkit-scrollbar-track {
        background: transparent;
      }

      &::-webkit-scrollbar-thumb {
        border-radius: 999px;
        background: var(--color-line-strong);
      }

      .plugin-detail-section {
        display: flex;
        flex-direction: column;
        gap: 10px;

        .plugin-detail-section-head {
          display: flex;
          align-items: center;
          justify-content: space-between;
          gap: 12px;

          .plugin-link-btn {
            display: inline-flex;
            align-items: center;
            gap: 2px;
            padding: 3px 6px;
            border: 0;
            border-radius: 6px;
            background: transparent;
            color: var(--color-primary);
            cursor: pointer;
            font-size: var(--font-size-xs);
            transition: background-color 0.15s ease;

            &:hover {
              background: var(--color-primary-soft);
            }
          }
        }

        .plugin-detail-section-title {
          display: flex;
          align-items: center;
          gap: 8px;
          margin: 0;
          color: var(--color-text);
          font-size: var(--font-size-base);

          .plugin-detail-section-count {
            padding: 1px 8px;
            border-radius: 999px;
            background: var(--color-panel-soft);
            color: var(--color-text-muted);
            font-size: var(--font-size-xs);
          }
        }

        &.is-update {
          .plugin-latest-card {
            border-color: var(--color-info-line);
            background: var(--color-primary-soft);
          }
        }

        .plugin-latest-card {
          padding: 12px 14px;
          border: 1px solid var(--color-line);
          border-radius: 10px;
          background: var(--color-panel-soft);
        }

        .plugin-meta-grid {
          display: grid;
          grid-template-columns: repeat(2, minmax(0, 1fr));
          gap: 12px 16px;
          margin: 0;
          padding: 14px 16px;
          border: 1px solid var(--color-line);
          border-radius: 10px;
          background: var(--color-panel-soft);

          .plugin-meta-cell {
            display: flex;
            min-width: 0;
            flex-direction: column;
            gap: 3px;

            &.is-full {
              grid-column: 1 / -1;
              padding-bottom: 10px;
              border-bottom: 1px solid var(--color-line);
            }

            dt {
              color: var(--color-text-soft);
              font-size: var(--font-size-xs);
            }

            dd {
              margin: 0;
              color: var(--color-text);
              font-size: var(--font-size-sm);
              overflow-wrap: anywhere;

              &.plugin-meta-desc {
                line-height: 1.6;
              }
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
            border-radius: 10px;
            background: var(--color-panel);

            &.is-elevated {
              border-color: var(--color-warning-line);
              background: var(--color-warning-soft);
            }

            .plugin-perm-icon {
              flex: none;
              margin-top: 2px;
              color: var(--color-primary);

              &.is-warning {
                color: var(--color-warning);
              }
            }

            .plugin-perm-copy {
              display: flex;
              min-width: 0;
              flex: 1;
              flex-direction: column;
              gap: 3px;

              .plugin-perm-head {
                display: flex;
                flex-wrap: wrap;
                align-items: center;
                gap: 8px;

                .plugin-perm-title {
                  color: var(--color-text);
                  font-size: var(--font-size-sm);
                }

                .plugin-perm-code {
                  padding: 1px 6px;
                  border: 1px solid var(--color-line);
                  border-radius: 5px;
                  background: var(--color-panel-soft);
                  color: var(--color-text-muted);
                  font-size: var(--font-size-xs);
                }
              }

              .plugin-perm-desc {
                color: var(--color-text-muted);
                font-size: var(--font-size-xs);
                line-height: 1.5;
              }
            }

            .plugin-perm-action {
              flex: none;
              align-self: center;
              white-space: nowrap;
            }
          }
        }

        .plugin-detail-muted {
          margin: 0;
          padding: 12px 14px;
          border: 1px dashed var(--color-line);
          border-radius: 10px;
          color: var(--color-text-muted);
          font-size: var(--font-size-sm);
        }
      }

      .plugin-changelog-badge {
        padding: 1px 8px;
        border-radius: 999px;
        background: var(--color-primary-soft);
        color: var(--color-primary);
        font-size: var(--font-size-xs);
        line-height: 1.4;

        &.is-current {
          background: var(--color-success-soft);
          color: var(--color-success);
        }
      }

      .plugin-changelog-list {
        display: flex;
        flex-direction: column;
        gap: 6px;
        margin: 0;
        padding: 0;
        list-style: none;

        .plugin-changelog-item {
          display: flex;
          align-items: flex-start;
          gap: 8px;
          color: var(--color-text);
          font-size: var(--font-size-sm);
          line-height: 1.65;

          .plugin-changelog-bullet {
            flex: none;
            width: 5px;
            height: 5px;
            margin-top: 9px;
            border-radius: 50%;
            background: var(--color-text-soft);
          }

          .plugin-changelog-text {
            min-width: 0;
            flex: 1;
            overflow-wrap: anywhere;

            .plugin-inline-code {
              padding: 1px 5px;
              margin: 0 2px;
              border: 1px solid var(--color-line);
              border-radius: 4px;
              background: var(--color-panel);
              color: var(--color-text);
              font-family:
                ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
              font-size: var(--font-size-xs);
            }
          }
        }
      }

      .plugin-changelog-timeline {
        display: flex;
        flex-direction: column;

        .plugin-timeline-item {
          display: flex;
          gap: 14px;

          &:last-child .plugin-timeline-axis .plugin-timeline-line {
            display: none;
          }

          &:last-child .plugin-timeline-card {
            margin-bottom: 0;
          }

          .plugin-timeline-axis {
            display: flex;
            flex: none;
            width: 14px;
            flex-direction: column;
            align-items: center;
            padding-top: 16px;

            .plugin-timeline-dot {
              flex: none;
              width: 8px;
              height: 8px;
              border-radius: 50%;
              background: var(--color-line-strong);

              &.is-latest {
                width: 10px;
                height: 10px;
                background: var(--color-primary);
                box-shadow: 0 0 0 3px var(--color-primary-soft);
              }
            }

            .plugin-timeline-line {
              width: 1px;
              flex: 1;
              margin-top: 6px;
              background: var(--color-line);
            }
          }

          .plugin-timeline-card {
            display: flex;
            min-width: 0;
            flex: 1;
            flex-direction: column;
            gap: 8px;
            margin-bottom: 12px;
            padding: 12px 14px;
            border: 1px solid var(--color-line);
            border-radius: 10px;
            background: var(--color-panel-soft);

            .plugin-changelog-version {
              display: flex;
              flex-wrap: wrap;
              align-items: center;
              gap: 8px;
              color: var(--color-text);
              font-size: var(--font-size-sm);
              line-height: 1.4;
            }
          }
        }
      }
    }

    .plugin-detail-actions {
      display: flex;
      flex: none;
      align-items: center;
      justify-content: space-between;
      gap: 12px;
      padding: 14px 22px;
      border-top: 1px solid var(--color-line);
      background: var(--color-panel);

      .plugin-detail-actions-left,
      .plugin-detail-actions-right {
        display: flex;
        align-items: center;
        gap: 8px;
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
    padding: 0 13px;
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

    &.is-danger-ghost {
      border-color: transparent;
      background: transparent;
      color: var(--color-danger);

      &:hover:not(:disabled) {
        border-color: var(--color-danger);
        background: var(--color-danger-soft);
        color: var(--color-danger);
      }
    }

    &:disabled {
      cursor: not-allowed;
      opacity: 0.5;
    }
  }
}
</style>
