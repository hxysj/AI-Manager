<template>
  <BaseModal
    class="cloud-backup-dialog"
    title="云端备份内容"
    :description="headerDescription"
    role="dialog"
    aria-modal="true"
    aria-label="云端备份内容"
    @close="$emit('close')"
  >
    <div class="cloud-backup-shell">
      <template v-if="modules.length">
        <div v-if="!activeModule" class="cloud-backup-overview">
          <div class="cloud-backup-stats">
            <span class="cloud-backup-stat">
              <Layers :size="14" aria-hidden="true" />
              包含 {{ modules.length }} 个功能模块
            </span>
            <span class="cloud-backup-stat">
              <HardDrive :size="14" aria-hidden="true" />
              总大小 {{ formatSize(totalSize) }}
            </span>
          </div>

          <p v-if="pluginErrorCount" class="cloud-backup-warning" role="status">
            <Info :size="15" aria-hidden="true" />
            <span>
              有
              {{ pluginErrorCount }}
              个插件在本次备份时未完成导出，可点击「插件数据」查看说明。
            </span>
          </p>

          <section
            class="cloud-backup-module-list"
            aria-label="备份内容模块列表"
          >
            <button
              v-for="mod in modules"
              :key="mod.id"
              class="cloud-backup-module-card"
              type="button"
              @click="openModule(mod.id)"
            >
              <span class="cloud-backup-module-icon">
                <component :is="mod.icon" :size="18" aria-hidden="true" />
              </span>
              <span class="cloud-backup-module-info">
                <span data-emphasis class="cloud-backup-module-title">
                  {{ mod.label }}
                </span>
                <span class="cloud-backup-module-desc">
                  {{ mod.summary }}
                </span>
              </span>
              <span class="cloud-backup-module-meta">
                <span class="cloud-backup-pill">
                  {{ mod.countLabel }}
                </span>
                <span class="cloud-backup-size">
                  {{ formatSize(mod.totalSize) }}
                </span>
              </span>
              <span class="cloud-backup-module-enter">
                详情
                <ChevronRight :size="15" aria-hidden="true" />
              </span>
            </button>
          </section>
        </div>

        <section v-else class="cloud-backup-detail" aria-label="模块备份明细">
          <header class="cloud-backup-detail-header">
            <div class="cloud-backup-detail-left">
              <button
                class="cloud-backup-back"
                type="button"
                @click="closeModule"
              >
                <ArrowLeft :size="14" aria-hidden="true" />
                返回概览
              </button>
              <h3 data-emphasis class="cloud-backup-detail-title">
                {{ activeModule.label }}
              </h3>
              <span class="cloud-backup-detail-meta">
                {{ activeModule.countLabel }} ·
                {{ formatSize(activeModule.totalSize) }}
              </span>
            </div>
            <label
              v-if="activeModule.items.length > 6"
              class="cloud-backup-search"
            >
              <Search :size="14" aria-hidden="true" />
              <input
                v-model="searchText"
                type="search"
                placeholder="搜索项目名称"
                aria-label="搜索项目名称"
              />
            </label>
          </header>

          <div
            v-if="filteredModuleItems.length"
            class="cloud-backup-item-list"
            role="list"
          >
            <article
              v-for="item in filteredModuleItems"
              :key="item.id"
              class="cloud-backup-item"
              role="listitem"
            >
              <div class="cloud-backup-item-row">
                <div class="cloud-backup-item-main">
                  <div class="cloud-backup-item-heading">
                    <span data-emphasis class="cloud-backup-item-name">
                      {{ item.title }}
                    </span>
                    <span
                      v-if="item.badge"
                      class="cloud-backup-badge"
                      :class="{
                        'cloud-backup-badge-warning': item.warning,
                        'cloud-backup-badge-secure': item.secure
                      }"
                    >
                      {{ item.badge }}
                    </span>
                  </div>
                  <p v-if="item.summary" class="cloud-backup-item-summary">
                    {{ item.summary }}
                  </p>
                </div>
                <div class="cloud-backup-item-side">
                  <span class="cloud-backup-size">
                    {{ formatSize(item.size) }}
                  </span>
                  <button
                    v-if="item.rawEntries.length"
                    class="cloud-backup-raw-btn"
                    type="button"
                    :aria-expanded="expandedRawIds.has(item.id)"
                    @click="toggleRaw(item.id)"
                  >
                    {{
                      expandedRawIds.has(item.id) ? "收起原始详情" : "原始详情"
                    }}
                  </button>
                </div>
              </div>

              <div
                v-if="expandedRawIds.has(item.id) && item.rawEntries.length"
                class="cloud-backup-raw-box"
              >
                <div
                  v-for="raw in item.rawEntries"
                  :key="raw.path"
                  class="cloud-backup-raw-entry"
                >
                  <div class="cloud-backup-raw-head">
                    <span class="cloud-backup-raw-path">{{ raw.path }}</span>
                    <span class="cloud-backup-size">
                      {{ formatSize(raw.size) }}
                    </span>
                  </div>
                  <pre v-if="raw.content" class="cloud-backup-raw-pre">{{
                    raw.content
                  }}</pre>
                </div>
              </div>
            </article>
          </div>
          <div v-else class="cloud-backup-empty">没有匹配的项目</div>
        </section>
      </template>

      <div v-else class="cloud-backup-empty cloud-backup-empty-box">
        这份云端备份暂未包含可展示的数据内容。
      </div>

      <footer class="cloud-backup-footer">
        <div class="cloud-backup-actions">
          <button
            class="cloud-backup-action"
            type="button"
            :disabled="loading"
            @click="$emit('close')"
          >
            关闭
          </button>
          <button
            v-if="canRestore"
            class="cloud-backup-action cloud-backup-action-primary"
            type="button"
            :disabled="loading"
            @click="$emit('restore')"
          >
            <DownloadCloud :size="15" aria-hidden="true" />
            从这份备份恢复
          </button>
        </div>
      </footer>
    </div>
  </BaseModal>
</template>

<script setup>
import { computed, ref, watch } from "vue"
import {
  ArrowLeft,
  ChevronRight,
  Database,
  DownloadCloud,
  FileText,
  Folder,
  HardDrive,
  Info,
  Layers,
  Puzzle,
  Search,
  Server,
  Settings,
  Sparkles
} from "lucide-vue-next"
import BaseModal from "@/components/BaseModal.vue"

const props = defineProps({
  view: { type: Object, required: true },
  formatTime: { type: Function, required: true },
  formatSize: { type: Function, required: true },
  canRestore: { type: Boolean, default: false },
  loading: { type: Boolean, default: false }
})
defineEmits(["close", "restore"])

const activeModuleId = ref("")
const searchText = ref("")
const expandedRawIds = ref(new Set())

const moduleDefinitions = [
  { id: "core", label: "核心应用数据", icon: Database },
  { id: "providers", label: "服务商与账号", icon: Server },
  { id: "skills", label: "技能", icon: Sparkles },
  { id: "prompts", label: "提示词与规则", icon: FileText },
  { id: "plugins", label: "插件数据", icon: Puzzle },
  { id: "settings", label: "应用设置", icon: Settings },
  { id: "other", label: "其他数据", icon: Folder }
]

const promptScopeLabels = {
  common: "通用",
  claude: "Claude",
  codex: "Codex"
}

const storageItemLabels = {
  "storage/providers.json": { moduleId: "providers", title: "服务商配置" },
  "storage/runtime-models.json": { moduleId: "providers", title: "模型配置" },
  "storage/runtime-profiles.json": { moduleId: "providers", title: "运行配置" },
  "storage/runtime-provider-state.json": {
    moduleId: "providers",
    title: "服务商运行状态"
  },
  "storage/runtime-provider-keys.json": {
    moduleId: "providers",
    title: "服务商密钥"
  },
  "storage/codex-accounts.json": {
    moduleId: "providers",
    title: "Codex 官方账号"
  },
  "storage/codex-active-account-id.json": {
    moduleId: "providers",
    title: "当前启用官方账号"
  },
  "storage/skills.json": { moduleId: "skills", title: "技能索引" },
  "storage/skill-groups.json": { moduleId: "skills", title: "技能分组" },
  "storage/skill-repositories.json": { moduleId: "skills", title: "技能仓库" },
  "storage/installs.json": { moduleId: "skills", title: "技能安装记录" },
  "storage/rules.json": { moduleId: "prompts", title: "规则索引" },
  "storage/prompt-runtime-state.json": {
    moduleId: "prompts",
    title: "提示词运行配置"
  }
}

watch(
  () => props.view,
  () => {
    activeModuleId.value = ""
    searchText.value = ""
    expandedRawIds.value = new Set()
  }
)

const headerDescription = computed(() => {
  const provider = props.view?.providerName || "云端备份"
  const createdAt = props.formatTime(props.view?.backup?.createdAt)
  return `${provider} · 创建于 ${createdAt}`
})

const fileEntries = computed(() =>
  (props.view?.backup?.entries || []).filter((entry) => entry.type !== "dir")
)

const totalSize = computed(() =>
  fileEntries.value.reduce((sum, entry) => sum + Number(entry.size || 0), 0)
)

const pluginErrorCount = computed(
  () =>
    fileEntries.value.filter((entry) =>
      normalizePath(entry.path).endsWith("/backup-error")
    ).length
)

// 将底层存储路径和零散文件归类为面向普通用户的业务模块。
const modules = computed(() => {
  const buckets = new Map(moduleDefinitions.map((def) => [def.id, []]))
  const skillBuckets = new Map()

  for (const entry of fileEntries.value) {
    const path = normalizePath(entry.path)
    const parts = path.split("/").filter(Boolean)
    const [root, second] = parts

    if (path === "storage/ai-manager.db" || path === "storage/usage.db") {
      buckets.get("core").push({
        id: path,
        title:
          path === "storage/ai-manager.db" ? "主应用数据库" : "历史用量数据库",
        badge: "已打包",
        summary:
          path === "storage/ai-manager.db"
            ? "包含服务商配置、模型、规则索引、速记便签、日历与用量记录"
            : "历史版本保存的用量统计数据",
        size: Number(entry.size || 0),
        rawEntries: [entry]
      })
      continue
    }

    if (
      path === "service-provider-credentials" ||
      path === "runtime-provider-keys"
    ) {
      buckets.get("providers").push({
        id: path,
        title:
          path === "service-provider-credentials"
            ? "配置中心凭据"
            : "旧版服务商密钥",
        badge: "已加密",
        secure: true,
        summary: firstSentence(entry.content) || "敏感凭据已加密保存",
        size: Number(entry.size || 0),
        rawEntries: []
      })
      continue
    }

    if (Object.hasOwn(storageItemLabels, path)) {
      const info = storageItemLabels[path]
      buckets.get(info.moduleId).push({
        id: path,
        title: info.title,
        badge: "配置数据",
        summary: summarizeJsonEntry(entry.content),
        size: Number(entry.size || 0),
        rawEntries: [entry]
      })
      continue
    }

    if (root === "skills" && second) {
      let skill = skillBuckets.get(second)
      if (!skill) {
        skill = {
          id: `skill:${second}`,
          title: second,
          badge: entry.type === "symlink" ? "链接技能" : "技能包",
          size: 0,
          rawEntries: []
        }
        skillBuckets.set(second, skill)
      }
      skill.size += Number(entry.size || 0)
      skill.rawEntries.push(entry)
      continue
    }

    if (root === "prompts" || root === "profiles") {
      const scope =
        promptScopeLabels[second] || (root === "profiles" ? "配置方案" : "")
      buckets.get("prompts").push({
        id: path,
        title: baseName(path),
        badge: scope,
        summary: summarizeTextEntry(entry.content, "提示词与规则内容"),
        size: Number(entry.size || 0),
        rawEntries: [entry]
      })
      continue
    }

    if (root === "plugins") {
      const isError = path.endsWith("/backup-error")
      buckets.get("plugins").push({
        id: path,
        title: isError
          ? "插件备份未完成"
          : entry.typeName || second || "插件数据",
        badge: isError ? "未完成" : "插件封装",
        warning: isError,
        summary: summarizePluginContent(entry.content, isError),
        size: Number(entry.size || 0),
        rawEntries: []
      })
      continue
    }

    if (path === "app-settings.json" || root === "web-mcp") {
      buckets.get("settings").push({
        id: path,
        title: path === "app-settings.json" ? "云同步设置" : baseName(path),
        badge: "设置",
        summary:
          path === "app-settings.json"
            ? "已保存云端同步配置（密码已脱敏）"
            : "网页端 MCP 相关配置",
        size: Number(entry.size || 0),
        rawEntries: [entry]
      })
      continue
    }

    buckets.get("other").push({
      id: path,
      title:
        entry.typeName && entry.typeName !== "文件"
          ? entry.typeName
          : baseName(path),
      badge: "",
      summary: summarizeTextEntry(entry.content, "备份附加数据"),
      size: Number(entry.size || 0),
      rawEntries: [entry]
    })
  }

  for (const skill of skillBuckets.values()) {
    buckets.get("skills").push({
      ...skill,
      summary: `包含 ${skill.rawEntries.length} 个资源文件`
    })
  }

  return moduleDefinitions
    .map((def) => {
      const items = buckets.get(def.id) || []
      if (!items.length) return null
      const modSize = items.reduce((sum, item) => sum + item.size, 0)
      return {
        ...def,
        items,
        totalSize: modSize,
        countLabel: formatModuleCount(def.id, items.length),
        summary: formatModuleSummary(def.id, items)
      }
    })
    .filter(Boolean)
})

const activeModule = computed(
  () => modules.value.find((mod) => mod.id === activeModuleId.value) || null
)

const filteredModuleItems = computed(() => {
  if (!activeModule.value) return []
  const keyword = searchText.value.trim().toLowerCase()
  if (!keyword) return activeModule.value.items
  return activeModule.value.items.filter((item) =>
    `${item.title} ${item.badge || ""} ${item.summary || ""}`
      .toLowerCase()
      .includes(keyword)
  )
})

function normalizePath(path) {
  return String(path || "")
    .replaceAll("\\", "/")
    .replace(/^\/+|\/+$/g, "")
}

function baseName(path) {
  const parts = path.split("/").filter(Boolean)
  return parts[parts.length - 1] || path
}

function firstSentence(content) {
  return String(content || "")
    .split(/\r?\n/)
    .map((line) => line.trim())
    .find(Boolean)
}

function summarizeJsonEntry(content) {
  try {
    const parsed = JSON.parse(content || "")
    if (Array.isArray(parsed)) return `包含 ${parsed.length} 条记录`
    if (parsed && typeof parsed === "object") {
      return `包含 ${Object.keys(parsed).length} 项配置`
    }
  } catch {
    // 非标准 JSON 回退为通用提示
  }
  return "结构化配置数据"
}

function summarizeTextEntry(content, fallback) {
  const line = firstSentence(content)
  if (!line || line.startsWith("{") || line.startsWith("[")) return fallback
  return line.length > 56 ? `${line.slice(0, 56)}…` : line
}

function summarizePluginContent(content, isError) {
  const text = firstSentence(content)
  if (!text) return isError ? "该插件备份数据未能导出" : "插件数据已封装保存"
  if (isError) return text
  const versionMatch = text.match(/插件版本[：:]\s*([^；。]+)/)
  return versionMatch
    ? `已保存插件数据（版本 ${versionMatch[1]}）`
    : "已保存插件封装数据"
}

function formatModuleCount(moduleId, count) {
  if (moduleId === "core") return "已备份"
  if (moduleId === "skills") return `${count} 个技能`
  if (moduleId === "plugins") return `${count} 个插件`
  return `${count} 项`
}

function formatModuleSummary(moduleId, items) {
  if (moduleId === "core") {
    return "包含服务商配置、模型、规则、速记便签、日历与用量统计"
  }
  if (moduleId === "providers") {
    return items
      .map((item) => item.summary || item.title)
      .slice(0, 2)
      .join("；")
  }
  const names = items
    .slice(0, 3)
    .map((item) => item.title)
    .join("、")
  return items.length > 3 ? `${names} 等 ${items.length} 项` : names
}

function openModule(id) {
  activeModuleId.value = id
  searchText.value = ""
  expandedRawIds.value = new Set()
}

function closeModule() {
  activeModuleId.value = ""
  searchText.value = ""
  expandedRawIds.value = new Set()
}

function toggleRaw(id) {
  const next = new Set(expandedRawIds.value)
  if (next.has(id)) next.delete(id)
  else next.add(id)
  expandedRawIds.value = next
}
</script>

<style scoped lang="less">
.cloud-backup-dialog {
  :deep(.base-modal__backdrop) {
    backdrop-filter: blur(4px);
  }
  :deep(.base-modal__panel) {
    width: min(760px, 100%);
    border-radius: 14px;
    .base-modal__header {
      padding: 14px 24px 10px;
    }
    .base-modal__content {
      padding: 0 24px 20px;
    }
  }
  .cloud-backup-shell {
    display: flex;
    height: min(600px, calc(100vh - 170px));
    min-height: 0;
    flex-direction: column;
    gap: 12px;
    .cloud-backup-overview {
      display: flex;
      min-height: 0;
      flex: 1;
      flex-direction: column;
      gap: 12px;
      .cloud-backup-stats {
        display: flex;
        flex: none;
        flex-wrap: wrap;
        gap: 8px;
        .cloud-backup-stat {
          display: inline-flex;
          align-items: center;
          gap: 6px;
          padding: 5px 10px;
          border: 1px solid var(--color-line);
          border-radius: 999px;
          background: var(--color-panel-soft);
          color: var(--color-text-muted);
          font-size: var(--font-size-xs);
          :deep(svg) {
            color: var(--color-primary);
          }
        }
      }
      .cloud-backup-warning {
        display: flex;
        flex: none;
        align-items: flex-start;
        gap: 8px;
        margin: 0;
        padding: 9px 12px;
        border-radius: 8px;
        background: var(--color-warning-soft);
        color: var(--color-warning);
        font-size: var(--font-size-sm);
      }
      .cloud-backup-module-list {
        display: flex;
        min-height: 0;
        flex: 1;
        flex-direction: column;
        gap: 8px;
        overflow: auto;
        padding-right: 2px;
        .cloud-backup-module-card {
          display: flex;
          flex: none;
          min-width: 0;
          align-items: center;
          gap: 12px;
          padding: 12px 14px;
          border: 1px solid var(--color-line);
          border-radius: 10px;
          background: var(--color-panel);
          color: var(--color-text);
          cursor: pointer;
          text-align: left;
          &:hover {
            border-color: var(--color-primary);
            background: var(--color-primary-soft);
          }
          .cloud-backup-module-icon {
            display: flex;
            width: 38px;
            height: 38px;
            flex: none;
            align-items: center;
            justify-content: center;
            border: 1px solid var(--color-line);
            border-radius: 9px;
            background: var(--color-panel-soft);
            color: var(--color-primary);
          }
          .cloud-backup-module-info {
            display: flex;
            min-width: 0;
            flex: 1;
            flex-direction: column;
            gap: 3px;
            .cloud-backup-module-title {
              font-size: var(--font-size-base);
              color: var(--color-text);
            }
            .cloud-backup-module-desc {
              overflow: hidden;
              color: var(--color-text-muted);
              font-size: var(--font-size-xs);
              text-overflow: ellipsis;
              white-space: nowrap;
            }
          }
          .cloud-backup-module-meta {
            display: flex;
            flex: none;
            align-items: center;
            gap: 8px;
            .cloud-backup-pill {
              padding: 2px 8px;
              border-radius: 999px;
              background: var(--color-panel-soft);
              color: var(--color-text);
              font-size: var(--font-size-xs);
              white-space: nowrap;
            }
          }
          .cloud-backup-module-enter {
            display: inline-flex;
            flex: none;
            align-items: center;
            gap: 2px;
            color: var(--color-primary);
            font-size: var(--font-size-xs);
            white-space: nowrap;
          }
        }
      }
    }
    .cloud-backup-detail {
      display: flex;
      min-height: 0;
      flex: 1;
      flex-direction: column;
      gap: 10px;
      .cloud-backup-detail-header {
        display: flex;
        flex: none;
        align-items: center;
        justify-content: space-between;
        gap: 12px;
        flex-wrap: wrap;
        padding-bottom: 10px;
        border-bottom: 1px solid var(--color-line);
        .cloud-backup-detail-left {
          display: flex;
          min-width: 0;
          align-items: center;
          gap: 10px;
          .cloud-backup-back {
            display: inline-flex;
            flex: none;
            align-items: center;
            gap: 4px;
            padding: 6px 10px;
            border: 1px solid var(--color-line);
            border-radius: 8px;
            background: var(--color-panel-soft);
            color: var(--color-text);
            cursor: pointer;
            font-size: var(--font-size-xs);
            &:hover {
              border-color: var(--color-primary);
              color: var(--color-primary);
            }
          }
          .cloud-backup-detail-title {
            margin: 0;
            font-size: var(--font-size-base);
          }
          .cloud-backup-detail-meta {
            color: var(--color-text-muted);
            font-size: var(--font-size-xs);
            white-space: nowrap;
          }
        }
        .cloud-backup-search {
          display: flex;
          width: 190px;
          min-height: 32px;
          align-items: center;
          gap: 6px;
          padding: 0 10px;
          border: 1px solid var(--color-line);
          border-radius: 999px;
          color: var(--color-text-muted);
          &:focus-within {
            border-color: var(--color-primary);
          }
          input {
            width: 100%;
            min-width: 0;
            padding: 3px 0;
            border: 0;
            outline: 0;
            background: transparent;
            color: var(--color-text);
            font-size: var(--font-size-xs);
          }
        }
      }
      .cloud-backup-item-list {
        display: flex;
        min-height: 0;
        flex: 1;
        flex-direction: column;
        gap: 8px;
        overflow: auto;
        padding-right: 2px;
        .cloud-backup-item {
          display: flex;
          flex: none;
          flex-direction: column;
          gap: 10px;
          padding: 12px 14px;
          border: 1px solid var(--color-line);
          border-radius: 10px;
          background: var(--color-panel);
          .cloud-backup-item-row {
            display: flex;
            min-width: 0;
            align-items: center;
            justify-content: space-between;
            gap: 12px;
            .cloud-backup-item-main {
              display: flex;
              min-width: 0;
              flex: 1;
              flex-direction: column;
              gap: 4px;
              .cloud-backup-item-heading {
                display: flex;
                min-width: 0;
                align-items: center;
                gap: 8px;
                .cloud-backup-item-name {
                  overflow: hidden;
                  color: var(--color-text);
                  font-size: var(--font-size-sm);
                  text-overflow: ellipsis;
                  white-space: nowrap;
                }
                .cloud-backup-badge {
                  flex: none;
                  padding: 1px 7px;
                  border-radius: 999px;
                  background: var(--color-panel-soft);
                  color: var(--color-text-muted);
                  font-size: var(--font-size-xs);
                  &.cloud-backup-badge-warning {
                    background: var(--color-warning-soft);
                    color: var(--color-warning);
                  }
                  &.cloud-backup-badge-secure {
                    background: var(--color-success-soft);
                    color: var(--color-success);
                  }
                }
              }
              .cloud-backup-item-summary {
                margin: 0;
                color: var(--color-text-muted);
                font-size: var(--font-size-xs);
                line-height: 1.45;
                overflow-wrap: anywhere;
              }
            }
            .cloud-backup-item-side {
              display: flex;
              flex: none;
              align-items: center;
              gap: 10px;
              .cloud-backup-raw-btn {
                padding: 4px 9px;
                border: 1px solid var(--color-line);
                border-radius: 7px;
                background: var(--color-panel-soft);
                color: var(--color-text-muted);
                cursor: pointer;
                font-size: var(--font-size-xs);
                &:hover {
                  border-color: var(--color-primary);
                  color: var(--color-primary);
                }
              }
            }
          }
          .cloud-backup-raw-box {
            display: flex;
            flex-direction: column;
            gap: 8px;
            padding-top: 8px;
            border-top: 1px solid var(--color-line);
            .cloud-backup-raw-entry {
              display: flex;
              flex-direction: column;
              gap: 4px;
              .cloud-backup-raw-head {
                display: flex;
                align-items: center;
                justify-content: space-between;
                gap: 8px;
                .cloud-backup-raw-path {
                  color: var(--color-text-muted);
                  font-family: Consolas, monospace;
                  font-size: var(--font-size-xs);
                  word-break: break-all;
                }
              }
              .cloud-backup-raw-pre {
                margin: 0;
                padding: 9px 11px;
                max-height: 200px;
                overflow: auto;
                border: 1px solid var(--color-line);
                border-radius: 8px;
                background: var(--color-panel-soft);
                color: var(--color-text);
                font-family: Consolas, monospace;
                font-size: var(--font-size-xs);
                line-height: 1.5;
                white-space: pre-wrap;
                word-break: break-word;
              }
            }
          }
        }
      }
    }
    .cloud-backup-size {
      flex: none;
      color: var(--color-text-muted);
      font-size: var(--font-size-xs);
      font-variant-numeric: tabular-nums;
      white-space: nowrap;
    }
    .cloud-backup-empty {
      display: flex;
      flex: 1;
      align-items: center;
      justify-content: center;
      padding: 16px;
      color: var(--color-text-muted);
      font-size: var(--font-size-sm);
    }
    .cloud-backup-empty-box {
      border: 1px solid var(--color-line);
      border-radius: 10px;
      background: var(--color-panel-soft);
    }
    .cloud-backup-footer {
      display: flex;
      flex: none;
      align-items: center;
      justify-content: flex-end;
      gap: 12px;
      padding-top: 10px;
      border-top: 1px solid var(--color-line);
      .cloud-backup-actions {
        display: flex;
        flex: none;
        gap: 8px;
        .cloud-backup-action {
          display: inline-flex;
          min-height: 36px;
          align-items: center;
          gap: 6px;
          padding: 0 16px;
          border: 1px solid var(--color-line);
          border-radius: 8px;
          background: var(--color-panel);
          color: var(--color-text);
          cursor: pointer;
          font-size: var(--font-size-sm);
          &.cloud-backup-action-primary {
            border-color: var(--color-primary-solid);
            background: var(--color-primary-solid);
            color: #fff;
          }
          &:disabled {
            cursor: not-allowed;
            opacity: 0.55;
          }
        }
      }
    }
  }
}
</style>
