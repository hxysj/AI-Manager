<template>
  <section class="browser-guide" aria-label="SIMO 浏览器助手管理">
    <div v-if="failure" class="error-banner" role="alert">
      <AlertCircle :size="16" aria-hidden="true" />
      <p class="error-text">{{ failure }}</p>
      <button
        class="dismiss-error"
        type="button"
        aria-label="关闭错误提示"
        @click="failure = ''"
      >
        <X :size="15" aria-hidden="true" />
      </button>
    </div>

    <div class="guide-workspace">
      <section
        class="guide-card direct-skill"
        aria-labelledby="direct-skill-title"
      >
        <div class="direct-skill-info">
          <div class="heading-title">
            <h2 id="direct-skill-title" class="card-title">
              外部 Agent 浏览器 Skill
            </h2>
            <span
              class="count-badge"
              :class="{ accent: directSkillStatus === 'installed' }"
              role="status"
              >{{ directSkillStatusLabel }}</span
            >
          </div>
          <p>让其他 Agent 通过 SIMO 读取网页和操作表单。同名技能会覆盖更新。</p>
        </div>
        <div class="direct-skill-actions">
          <el-button
            size="small"
            type="primary"
            :loading="skillAction === 'install'"
            :disabled="Boolean(skillAction)"
            @click="manageDirectSkill('install')"
            >{{ directSkillInstallLabel }}</el-button
          >
          <el-button
            size="small"
            :loading="skillAction === 'export'"
            :disabled="Boolean(skillAction)"
            @click="manageDirectSkill('export')"
            >导出 ZIP</el-button
          >
        </div>
      </section>

      <section class="guide-card chrome-profiles">
        <header class="card-heading">
          <div class="heading-title">
            <Chrome :size="17" class="chrome-icon" aria-hidden="true" />
            <h2 class="card-title">Chrome 配置</h2>
          </div>
          <span class="count-badge">{{ profiles.length }} 个配置</span>
        </header>
        <ul v-if="profiles.length" class="profile-list">
          <li
            v-for="(profile, index) in profiles"
            :key="profile.id"
            class="profile-row"
          >
            <span
              class="profile-avatar"
              :class="'avatar-tone-' + (index % 3)"
              aria-hidden="true"
            >
              {{ Array.from(profile.name || profile.id)[0]?.toUpperCase() }}
            </span>
            <span class="profile-name" :title="profile.name">{{
              profile.name
            }}</span>
            <el-button
              v-if="!profile.connected"
              size="small"
              class="profile-action"
              :loading="working === profile.id"
              :disabled="Boolean(working) && working !== profile.id"
              :type="profile.installed === false ? 'primary' : 'default'"
              @click="connectProfile(profile)"
            >
              <Download
                v-if="profile.installed === false && working !== profile.id"
                :size="13"
                aria-hidden="true"
              />
              <Link2
                v-else-if="working !== profile.id"
                :size="13"
                aria-hidden="true"
              />
              {{
                working === profile.id
                  ? profile.installed === false
                    ? "安装中"
                    : "连接中"
                  : profile.installed === false
                    ? "安装扩展"
                    : "连接"
              }}
            </el-button>
          </li>
        </ul>
        <p v-else-if="loaded && !status.available" class="profiles-empty">
          当前系统不支持 Chrome 桌面连接。
        </p>
        <p v-else class="profiles-empty">
          {{ loaded ? "没有找到 Chrome 配置。" : "正在读取 Chrome 配置…" }}
        </p>
      </section>

      <section class="guide-card history-section" aria-label="网站会话">
        <header class="history-heading">
          <div class="heading-title">
            <span class="history-heading-icon"
              ><MessageSquare :size="17" aria-hidden="true"
            /></span>
            <h2 class="card-title">网站会话</h2>
            <span class="count-badge accent"
              >{{ threads.length }}{{ hasOlderSites ? "+" : "" }}</span
            >
          </div>
          <div class="search-control">
            <Search :size="15" class="search-icon" aria-hidden="true" />
            <input
              v-model.trim="query"
              class="search-field"
              type="search"
              aria-label="搜索网站或会话"
              placeholder="搜索网站或会话…"
            />
            <button
              v-if="query"
              class="clear-search"
              type="button"
              aria-label="清除搜索"
              @click="query = ''"
            >
              <X :size="14" aria-hidden="true" />
            </button>
          </div>
        </header>

        <div class="history-workspace">
          <nav class="site-list" aria-label="网站分组">
            <button
              class="site-row"
              :class="{ selected: !hostname }"
              :aria-pressed="!hostname"
              type="button"
              @click="selectSite('')"
            >
              <Layers :size="16" aria-hidden="true" />
              <span class="site-name">全部网站</span>
              <span class="site-count"
                >{{ threads.length }}{{ hasOlderSites ? "+" : "" }}</span
              >
            </button>
            <button
              v-for="site in sites"
              :key="site.hostname"
              class="site-row"
              :class="{ selected: site.hostname === hostname }"
              :aria-pressed="site.hostname === hostname"
              type="button"
              @click="selectSite(site.hostname)"
            >
              <Terminal
                v-if="
                  site.hostname === 'localhost' || site.hostname === '127.0.0.1'
                "
                :size="16"
                aria-hidden="true"
              />
              <Globe v-else :size="16" aria-hidden="true" />
              <span class="site-name" :title="site.hostname">{{
                site.hostname
              }}</span>
              <span class="site-count">{{ site.threads.length }}</span>
            </button>
          </nav>

          <div class="site-history">
            <header class="site-history-heading">
              <div class="site-heading-title">
                <Globe v-if="hostname" :size="15" aria-hidden="true" />
                <Layers v-else :size="15" aria-hidden="true" />
                <h3 class="site-heading-name" :title="hostname || '全部网站'">
                  {{ hostname || "全部网站" }}
                </h3>
              </div>
              <span class="site-history-count"
                >{{ visibleThreads.length }} 条会话 · 最近活跃</span
              >
            </header>
            <div class="thread-scroll">
              <div v-if="historyFailure" class="history-error" role="alert">
                <AlertCircle :size="16" aria-hidden="true" />
                <p class="error-text">{{ historyFailure }}</p>
                <el-button
                  size="small"
                  text
                  :loading="historyLoading"
                  @click="loadHistory()"
                  >重试</el-button
                >
              </div>
              <div
                v-if="!visibleThreads.length"
                class="history-empty"
                role="status"
              >
                <span class="empty-icon">
                  <LoaderCircle
                    v-if="historyLoading"
                    :size="24"
                    class="spinning"
                    aria-hidden="true"
                  />
                  <Search v-else-if="query" :size="24" aria-hidden="true" />
                  <MessageSquare v-else :size="24" aria-hidden="true" />
                </span>
                <p class="empty-title">
                  {{
                    historyLoading
                      ? "正在加载会话…"
                      : query
                        ? "没有找到匹配的会话"
                        : "这里会留下你的网页探索记录"
                  }}
                </p>
                <p class="empty-description">
                  {{
                    query
                      ? "试试其他关键词，或清除搜索条件。"
                      : "在 Chrome 侧栏与 SIMO 对话后，可在这里按网站回顾。"
                  }}
                </p>
                <el-button v-if="query" size="small" @click="query = ''"
                  >清除搜索</el-button
                >
              </div>
              <ul v-else class="thread-list">
                <li
                  v-for="thread in visibleThreads"
                  :key="thread.id"
                  class="thread-card"
                  :class="{ selected: thread.id === currentThreadId }"
                >
                  <button
                    class="thread-row"
                    :aria-expanded="thread.id === currentThreadId"
                    :aria-controls="'simo-thread-' + thread.id"
                    type="button"
                    @click="selectThread(thread.id)"
                  >
                    <span class="thread-main">
                      <span class="thread-title">{{
                        thread.title || "新对话"
                      }}</span>
                      <span class="thread-meta">
                        <span v-if="!hostname" class="thread-domain"
                          ><Globe :size="12" aria-hidden="true" />{{
                            thread.metadata?.hostname
                          }}</span
                        >
                        <span
                          v-if="thread.metadata?.profileId"
                          class="thread-profile"
                          ><Chrome :size="12" aria-hidden="true" />{{
                            profileName(thread.metadata.profileId)
                          }}</span
                        >
                        <time
                          class="thread-time"
                          :datetime="thread.updatedAt"
                          >{{ formatDate(thread.updatedAt) }}</time
                        >
                      </span>
                    </span>
                    <span class="thread-toggle"
                      >{{ thread.id === currentThreadId ? "收起" : "详情"
                      }}<ChevronDown
                        :size="14"
                        class="thread-chevron"
                        aria-hidden="true"
                    /></span>
                  </button>
                  <div
                    v-if="thread.id === currentThreadId"
                    :id="'simo-thread-' + thread.id"
                    class="thread-preview"
                  >
                    <el-button
                      v-if="hasOlderMessages"
                      size="small"
                      text
                      :loading="messageLoading"
                      @click="loadMessages(true)"
                      >查看更早的消息</el-button
                    >
                    <p v-if="messageFailure" class="preview-error" role="alert">
                      {{ messageFailure }}
                    </p>
                    <p
                      v-else-if="messageLoading && !messages.length"
                      class="preview-notice"
                    >
                      <LoaderCircle
                        :size="15"
                        class="spinning"
                        aria-hidden="true"
                      />正在加载消息…
                    </p>
                    <p v-else-if="!messages.length" class="preview-notice">
                      暂无消息。
                    </p>
                    <article
                      v-for="(message, index) in messages"
                      :key="message.id || index"
                      class="conversation-message"
                      :data-role="message.role"
                    >
                      <img
                        v-if="message.role === 'assistant'"
                        class="conversation-avatar"
                        :src="simoAvatarUrl"
                        alt="SIMO"
                        width="28"
                        height="28"
                      />
                      <span v-else class="conversation-user">你</span>
                      <div class="conversation-content">
                        <MarkdownContent
                          v-if="message.role === 'assistant' && message.text"
                          :text="message.text"
                        />
                        <p v-else-if="message.text" class="conversation-text">
                          {{ message.text }}
                        </p>
                        <span
                          v-if="message.images"
                          class="conversation-attachments"
                          >{{ message.images }} 张图片附件</span
                        >
                      </div>
                    </article>
                  </div>
                </li>
              </ul>
            </div>
            <footer v-if="hasOlderSites" class="history-footer">
              <span class="history-order"
                >已加载 {{ threads.length }} 条会话</span
              >
              <el-button
                size="small"
                text
                :loading="historyLoading"
                @click="loadHistory(true)"
                >加载更多会话</el-button
              >
            </footer>
          </div>
        </div>
      </section>
    </div>
  </section>
</template>

<script setup>
import { computed, onMounted, onUnmounted, ref, watch } from "vue"
import {
  AlertCircle,
  ChevronDown,
  Chrome,
  Download,
  Globe,
  Layers,
  Link2,
  LoaderCircle,
  MessageSquare,
  Search,
  Terminal,
  X
} from "lucide-vue-next"
import simoAvatarUrl from "../../../../extensions/simo/simo-avatar.png?url"
import { ElButton } from "element-plus"
import "element-plus/es/components/button/style/css"
import MarkdownContent from "@/components/MarkdownContent.vue"
import { request, subscribe } from "@/api/request"
import { createMessage } from "@/utils/message"

const emit = defineEmits(["status-change"])
const status = ref({ available: false, enabled: false })
const profiles = ref([])
const loaded = ref(false)
const working = ref("")
const failure = ref("")
const skillAction = ref("")
const directSkillStatus = ref("checking")
const directSkillStatusLabel = computed(
  () =>
    ({
      checking: "检测中…",
      "not-installed": "未安装",
      installed: "已安装",
      incomplete: "安装不完整",
      unknown: "状态不可用"
    })[directSkillStatus.value]
)
const directSkillInstallLabel = computed(() => {
  if (directSkillStatus.value === "installed") return "重新安装"
  if (directSkillStatus.value === "incomplete") return "修复安装"
  return "安装到我管理的技能"
})
const threads = ref([])
const query = ref("")
const hostname = ref("")
const historyLoading = ref(false)
const historyFailure = ref("")
const hasOlderSites = ref(false)
const currentThreadId = ref("")
const messages = ref([])
const messageLoading = ref(false)
const messageFailure = ref("")
const hasOlderMessages = ref(false)
const refreshing = ref(false)
let historyPage = 0
let messagePage = 0
let messageRevision = 0
let timer
let checking = false
let skillStatusRevision = 0
let unsubscribeSkillStatus

watch(
  [status, loaded, working, refreshing],
  () => {
    emit("status-change", {
      available: status.value.available,
      enabled: status.value.enabled,
      loaded: loaded.value,
      working: working.value,
      refreshing: refreshing.value
    })
  },
  { immediate: true }
)

const sites = computed(() => {
  const groups = new Map()
  for (const thread of threads.value) {
    const domain = thread.metadata?.hostname
    if (!domain) continue
    if (!groups.has(domain))
      groups.set(domain, { hostname: domain, threads: [] })
    groups.get(domain).threads.push(thread)
  }
  return [...groups.values()]
})
// 搜索叠加网站筛选，全部网站按最近活跃时间汇总真实会话。
const visibleThreads = computed(() => {
  const keyword = query.value.toLowerCase()
  return threads.value
    .filter((thread) => {
      const domain = thread.metadata?.hostname || ""
      return (
        (!hostname.value || domain === hostname.value) &&
        (!keyword ||
          domain.toLowerCase().includes(keyword) ||
          thread.title?.toLowerCase().includes(keyword))
      )
    })
    .sort((a, b) => new Date(b.updatedAt) - new Date(a.updatedAt))
})
const dateFormat = new Intl.DateTimeFormat("zh-CN", {
  month: "2-digit",
  day: "2-digit",
  hour: "2-digit",
  minute: "2-digit"
})

function formatDate(value) {
  const date = new Date(value)
  return Number.isNaN(date.getTime()) ? "" : dateFormat.format(date)
}

async function refreshDirectSkillStatus() {
  const revision = ++skillStatusRevision
  try {
    const result = await request("browser-guide:direct-skill-status")
    if (revision === skillStatusRevision)
      directSkillStatus.value = result?.status || "unknown"
  } catch {
    if (revision === skillStatusRevision) directSkillStatus.value = "unknown"
  }
}

async function manageDirectSkill(action) {
  if (skillAction.value) return
  skillAction.value = action
  try {
    const result = await request(`browser-guide:${action}-direct-skill`)
    if (action === "install") {
      createMessage.success(
        result.status === "updated"
          ? "simo-browser-control 已覆盖更新。"
          : "simo-browser-control 已添加到「我管理的技能」。"
      )
    } else if (!result.canceled) {
      createMessage.success(`SIMO Skill 导出成功，已保存到 ${result.filePath}`)
    }
  } catch (error) {
    createMessage.error(error.message || String(error))
  } finally {
    if (action === "install") await refreshDirectSkillStatus()
    skillAction.value = ""
  }
}

function profileName(id) {
  return profiles.value.find((profile) => profile.id === id)?.name || id
}

async function refresh() {
  if (checking) return
  checking = true
  try {
    status.value = await request("browser-guide:status")
    if (status.value.available)
      profiles.value = await request("browser-guide:profiles")
  } catch (error) {
    failure.value = error.message || String(error)
  } finally {
    loaded.value = true
    checking = false
  }
}

async function toggleService() {
  if (working.value) return
  working.value = "service"
  failure.value = ""
  try {
    await request(
      status.value.enabled ? "browser-guide:disconnect" : "browser-guide:start"
    )
    await refresh()
  } catch (error) {
    failure.value = error.message || String(error)
  } finally {
    working.value = ""
  }
}

async function refreshAll() {
  if (refreshing.value || working.value) return
  refreshing.value = true
  try {
    await Promise.all([refresh(), loadHistory(), refreshDirectSkillStatus()])
  } finally {
    refreshing.value = false
  }
}

async function connectProfile(profile) {
  if (working.value) return
  working.value = profile.id
  failure.value = ""
  try {
    const method = profile.installed === false ? "setup" : "pair"
    await request(`browser-guide:${method}`, { profile: profile.id })
    await refresh()
  } catch (error) {
    failure.value = error.message || String(error)
  } finally {
    working.value = ""
  }
}

async function loadHistory(older = false) {
  if (historyLoading.value) return
  historyLoading.value = true
  historyFailure.value = ""
  const page = older ? historyPage + 1 : 0
  try {
    const result = await request("browser-guide:history", { page })
    const existing = older ? threads.value : []
    const ids = new Set(existing.map((thread) => thread.id))
    threads.value = [
      ...existing,
      ...result.threads.filter((thread) => !ids.has(thread.id))
    ]
    historyPage = page
    hasOlderSites.value = result.hasMore
  } catch (error) {
    historyFailure.value = error.message || String(error)
  } finally {
    historyLoading.value = false
  }
}

function selectSite(site) {
  hostname.value = site
  currentThreadId.value = ""
  messageRevision++
  messageLoading.value = false
  messageFailure.value = ""
  messages.value = []
}

function selectThread(id) {
  currentThreadId.value = currentThreadId.value === id ? "" : id
  messageRevision++
  messageLoading.value = false
  messages.value = []
  hasOlderMessages.value = false
  if (currentThreadId.value) void loadMessages()
}

async function loadMessages(older = false) {
  const id = currentThreadId.value
  if (!id || messageLoading.value) return
  const revision = ++messageRevision
  messageLoading.value = true
  messageFailure.value = ""
  const page = older ? messagePage + 1 : 0
  try {
    const result = await request("browser-guide:history-messages", {
      threadId: id,
      page
    })
    if (revision !== messageRevision) return
    const entries = result.messages
      .filter((message) => ["user", "assistant"].includes(message.role))
      .map((message) => {
        const content = message.content
        const parts = content?.parts || []
        const text =
          typeof content === "string"
            ? content
            : parts
                .filter((part) => part.type === "text")
                .map((part) => part.text)
                .join("") ||
              content?.content ||
              message.error ||
              ""
        return {
          id: message.id,
          role: message.role,
          text: text.split("\n\n[本轮用户点选的元素引用]")[0],
          images: parts.filter(
            (part) =>
              part.type === "file" && part.mimeType?.startsWith("image/")
          ).length
        }
      })
    messages.value = older ? [...entries, ...messages.value] : entries
    messagePage = page
    hasOlderMessages.value = result.hasMore
  } catch (error) {
    if (revision === messageRevision)
      messageFailure.value = error.message || String(error)
  } finally {
    if (revision === messageRevision) messageLoading.value = false
  }
}

function refreshOnFocus() {
  void refresh()
  void refreshDirectSkillStatus()
}

onMounted(() => {
  unsubscribeSkillStatus = subscribe("state:changed", (state) => {
    if (Array.isArray(state?.skills)) void refreshDirectSkillStatus()
  })
  void refresh()
  void loadHistory()
  void refreshDirectSkillStatus()
  window.addEventListener("focus", refreshOnFocus)
  timer = setInterval(() => {
    void refresh()
    if (historyPage === 0 && !currentThreadId.value) void loadHistory()
  }, 3500)
})
onUnmounted(() => {
  clearInterval(timer)
  window.removeEventListener("focus", refreshOnFocus)
  unsubscribeSkillStatus?.()
  skillStatusRevision++
})

defineExpose({ refreshAll, toggleService })
</script>

<style scoped lang="less">
.browser-guide {
  display: flex;
  flex-direction: column;
  gap: 14px;
  flex: 1;
  min-width: 0;
  min-height: 0;
  overflow: auto;
  padding: 8px 12px 16px;
  background: var(--color-panel);
  color: var(--color-text);
  font-size: 14px;
  container-type: inline-size;
  scrollbar-color: var(--color-line-strong) transparent;

  .error-banner {
    display: flex;
    align-items: center;
    gap: 8px;
    max-width: 1240px;
    margin: 0 auto 14px;
    padding: 10px 12px;
    border: 1px solid var(--color-danger-line);
    border-radius: 9px;
    background: var(--color-danger-soft);
    color: var(--color-danger);

    .error-text {
      flex: 1;
      min-width: 0;
      margin: 0;
      overflow-wrap: anywhere;
    }
    .dismiss-error {
      display: grid;
      flex: none;
      place-items: center;
      width: 24px;
      height: 24px;
      border: 0;
      border-radius: 5px;
      background: transparent;
      color: inherit;
      cursor: pointer;
    }
  }

  .guide-workspace {
    display: flex;
    flex: 1;
    min-height: 0;
    flex-direction: column;
    gap: 16px;
    width: 100%;
    max-width: 1240px;
    margin: 0 auto;

    .guide-card {
      min-width: 0;
      overflow: hidden;
      border: 1px solid var(--color-line);
      border-radius: 12px;
      background: var(--color-panel);
      box-shadow: 0 1px 3px #14213a06;
    }
    .count-badge {
      flex: none;
      padding: 2px 7px;
      border-radius: 12px;
      background: var(--color-panel-soft);
      color: var(--color-text-muted);
      font-size: 12px;
      line-height: 1.5;
    }
    .count-badge.accent {
      background: var(--color-primary-soft);
      color: var(--color-primary);
    }
    .heading-title {
      display: flex;
      min-width: 0;
      align-items: center;
      gap: 9px;
    }
    .card-title {
      margin: 0;
      font-size: 14px;
      white-space: nowrap;
    }

    .direct-skill {
      display: flex;
      flex: none;
      flex-wrap: wrap;
      align-items: center;
      justify-content: space-between;
      gap: 10px 16px;
      padding: 12px 17px;

      p {
        margin: 4px 0 0;
        color: var(--color-text-muted);
        font-size: 12px;
      }
      .direct-skill-actions {
        display: flex;
        flex-wrap: wrap;
        gap: 8px;

        .el-button {
          margin: 0;
        }
      }
    }

    .chrome-profiles {
      flex: none;
      .card-heading {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 8px;
        padding: 15px 17px;
        border-bottom: 1px solid var(--color-line);
        .chrome-icon {
          flex: none;
          color: var(--color-primary);
        }
      }
      .profile-list {
        max-height: 230px;
        overflow: auto;
        margin: 0;
        padding: 0;
        list-style: none;
        .profile-row {
          display: flex;
          align-items: center;
          gap: 10px;
          min-height: 62px;
          padding: 10px 18px;
          border-bottom: 1px solid var(--color-line);
          &:last-child {
            border-bottom: 0;
          }
          .profile-avatar {
            display: grid;
            flex: 0 0 32px;
            width: 32px;
            height: 32px;
            place-items: center;
            border: 1px solid var(--color-info-line);
            border-radius: 50%;
            background: var(--color-primary-soft);
            color: var(--color-primary);
            font-size: 13px;
          }
          .avatar-tone-1 {
            border-color: var(--color-warning-line);
            background: var(--color-warning-soft);
            color: var(--color-warning);
          }
          .avatar-tone-2 {
            border-color: var(--color-success-line);
            background: var(--color-success-soft);
            color: var(--color-success);
          }
          .profile-name {
            flex: 1;
            min-width: 0;
            overflow: hidden;
            text-overflow: ellipsis;
            white-space: nowrap;
          }
          .profile-action {
            flex: none;
            height: 29px;
            padding: 0 9px;
            border-radius: 7px;
            font-size: 12px;
          }
          .profile-action :deep(.el-button__text),
          .profile-action :deep(span) {
            display: inline-flex;
            align-items: center;
            gap: 4px;
          }
        }
      }
      .profiles-empty {
        margin: 0;
        padding: 22px 17px;
        color: var(--color-text-muted);
        font-size: 13px;
      }
    }

    .history-section {
      display: flex;
      align-self: stretch;
      flex: 1;
      min-height: 300px;
      flex-direction: column;

      .history-heading {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 16px;
        min-height: 66px;
        padding: 14px 18px;
        border-bottom: 1px solid var(--color-line);
        .history-heading-icon {
          display: grid;
          flex: none;
          width: 28px;
          height: 28px;
          place-items: center;
          border-radius: 8px;
          background: var(--color-primary-soft);
          color: var(--color-primary);
        }
        .search-control {
          position: relative;
          flex: 0 1 240px;
          min-width: 0;
          .search-icon {
            position: absolute;
            left: 10px;
            top: 50%;
            color: var(--color-text-soft);
            transform: translateY(-50%);
            pointer-events: none;
          }
          .search-field {
            width: 100%;
            min-width: 0;
            height: 33px;
            padding: 0 29px 0 32px;
            border: 1px solid var(--color-line);
            border-radius: 8px;
            outline: none;
            background: var(--color-panel-soft);
            color: var(--color-text);
            font: inherit;
            font-size: 13px;
            transition:
              border-color 0.15s,
              box-shadow 0.15s;
          }
          .search-field::placeholder {
            color: var(--color-text-soft);
          }
          .search-field::-webkit-search-cancel-button {
            display: none;
          }
          .search-field:focus {
            border-color: var(--color-primary);
            background: var(--color-panel);
            box-shadow: 0 0 0 2px var(--color-primary-soft);
          }
          .clear-search {
            position: absolute;
            top: 50%;
            right: 5px;
            display: grid;
            width: 22px;
            height: 22px;
            place-items: center;
            padding: 0;
            border: 0;
            border-radius: 5px;
            background: transparent;
            color: var(--color-text-muted);
            cursor: pointer;
            transform: translateY(-50%);
          }
        }
      }
      .history-workspace {
        display: grid;
        flex: 1;
        min-height: 0;
        grid-template-columns: 210px minmax(0, 1fr);
        .site-list {
          display: flex;
          min-width: 0;
          min-height: 0;
          overflow-y: auto;
          flex-direction: column;
          gap: 4px;
          padding: 10px 8px;
          border-right: 1px solid var(--color-line);
          .site-row {
            display: flex;
            align-items: center;
            gap: 8px;
            width: 100%;
            min-height: 38px;
            padding: 8px;
            border: 0;
            border-radius: 8px;
            background: transparent;
            color: var(--color-text-muted);
            font: inherit;
            font-size: 12px;
            text-align: left;
            cursor: pointer;
            transition:
              background 0.15s,
              color 0.15s;
            &:hover {
              background: var(--color-panel-soft);
              color: var(--color-text);
            }
            &.selected {
              background: var(--color-primary-soft);
              color: var(--color-primary);
            }
            :deep(svg) {
              flex: none;
            }
            .site-name {
              flex: 1;
              min-width: 0;
              overflow: hidden;
              text-overflow: ellipsis;
              white-space: nowrap;
            }
            .site-count {
              flex: none;
              min-width: 20px;
              padding: 1px 5px;
              border-radius: 10px;
              background: var(--color-panel);
              color: inherit;
              font-size: 11px;
              text-align: center;
              font-variant-numeric: tabular-nums;
            }
          }
        }
        .site-history {
          display: flex;
          min-width: 0;
          min-height: 0;
          flex-direction: column;
          .site-history-heading {
            display: flex;
            flex-wrap: wrap;
            align-items: center;
            justify-content: space-between;
            gap: 8px;
            min-height: 51px;
            padding: 13px 18px;
            border-bottom: 1px solid var(--color-line);
            .site-heading-title {
              display: flex;
              min-width: 0;
              align-items: center;
              gap: 7px;
              color: var(--color-text-muted);
              .site-heading-name {
                max-width: 100%;
                overflow: hidden;
                margin: 0;
                color: var(--color-text);
                font-size: 13px;
                text-overflow: ellipsis;
                white-space: nowrap;
              }
            }
            .site-history-count {
              flex: none;
              color: var(--color-text-soft);
              font-size: 12px;
            }
          }
          .thread-scroll {
            flex: 1;
            min-height: 0;
            padding: 14px;
            overflow: auto;
            .history-error {
              display: flex;
              align-items: center;
              gap: 8px;
              margin-bottom: 12px;
              padding: 8px 10px;
              border-radius: 7px;
              background: var(--color-danger-soft);
              color: var(--color-danger);
              font-size: 13px;
            }
            .history-error .error-text {
              flex: 1;
              min-width: 0;
              margin: 0;
              overflow-wrap: anywhere;
            }
            .history-empty {
              display: flex;
              min-height: 300px;
              flex-direction: column;
              align-items: center;
              justify-content: center;
              gap: 9px;
              padding: 24px 15px;
              text-align: center;
              .empty-icon {
                display: grid;
                width: 48px;
                height: 48px;
                margin-bottom: 4px;
                place-items: center;
                border: 1px solid var(--color-line);
                border-radius: 12px;
                background: var(--color-panel-soft);
                color: var(--color-text-soft);
              }
              .empty-title {
                margin: 0;
                font-size: 14px;
              }
              .empty-description {
                max-width: 260px;
                margin: 0 0 4px;
                color: var(--color-text-soft);
                font-size: 12px;
                line-height: 1.75;
              }
            }
            .thread-list {
              display: grid;
              gap: 10px;
              margin: 0;
              padding: 0;
              list-style: none;
              .thread-card {
                min-width: 0;
                overflow: hidden;
                border: 1px solid var(--color-line);
                border-radius: 10px;
                transition: border-color 0.15s;
                &:hover {
                  border-color: var(--color-line-strong);
                }
                &.selected {
                  border-color: var(--color-info-line);
                }
                .thread-row {
                  display: flex;
                  align-items: flex-start;
                  gap: 12px;
                  width: 100%;
                  padding: 14px;
                  border: 0;
                  background: var(--color-panel);
                  color: var(--color-text);
                  font: inherit;
                  text-align: left;
                  cursor: pointer;
                  &:hover {
                    background: color-mix(
                      in srgb,
                      var(--color-panel-soft) 50%,
                      var(--color-panel)
                    );
                  }
                  .thread-main {
                    display: flex;
                    flex: 1;
                    min-width: 0;
                    flex-direction: column;
                    gap: 9px;
                    .thread-title {
                      font-size: 14px;
                      line-height: 1.65;
                      overflow-wrap: anywhere;
                    }
                    .thread-meta {
                      display: flex;
                      flex-wrap: wrap;
                      align-items: center;
                      gap: 7px 10px;
                      color: var(--color-text-soft);
                      font-size: 12px;
                      line-height: 1.5;
                      .thread-domain,
                      .thread-profile {
                        display: inline-flex;
                        min-width: 0;
                        max-width: 100%;
                        align-items: center;
                        gap: 4px;
                        overflow-wrap: anywhere;
                      }
                      .thread-profile {
                        padding: 1px 5px;
                        border-radius: 5px;
                        background: var(--color-panel-soft);
                        color: var(--color-text-muted);
                      }
                      .thread-time {
                        font-variant-numeric: tabular-nums;
                      }
                    }
                  }
                  .thread-toggle {
                    display: inline-flex;
                    flex: none;
                    align-items: center;
                    gap: 4px;
                    margin-top: 3px;
                    color: var(--color-text-soft);
                    font-size: 12px;
                  }
                  .thread-chevron {
                    transition: transform 0.18s;
                  }
                  &[aria-expanded="true"] .thread-chevron {
                    transform: rotate(180deg);
                  }
                }
                .thread-preview {
                  padding: 14px;
                  border-top: 1px solid var(--color-line);
                  background: var(--color-panel-soft);
                  .preview-error {
                    margin: 0;
                    color: var(--color-danger);
                    font-size: 13px;
                    overflow-wrap: anywhere;
                  }
                  .preview-notice {
                    display: flex;
                    align-items: center;
                    gap: 6px;
                    margin: 0;
                    color: var(--color-text-muted);
                    font-size: 13px;
                  }
                  .conversation-message {
                    display: flex;
                    align-items: flex-start;
                    gap: 9px;
                    min-width: 0;
                    margin-bottom: 15px;
                    &:last-child {
                      margin-bottom: 0;
                    }
                    .conversation-avatar {
                      flex: none;
                      object-fit: contain;
                    }
                    .conversation-user {
                      display: grid;
                      flex: 0 0 28px;
                      width: 28px;
                      height: 28px;
                      place-items: center;
                      border: 1px solid var(--color-line);
                      border-radius: 7px;
                      background: var(--color-panel);
                      color: var(--color-text-muted);
                      font-size: 12px;
                    }
                    .conversation-content {
                      flex: 1;
                      min-width: 0;
                      padding-top: 3px;
                      font-size: 13px;
                      line-height: 1.75;
                      overflow-wrap: anywhere;
                      :deep(.markdown-content) {
                        font-size: inherit;
                        line-height: inherit;
                      }
                      .conversation-text {
                        margin: 0;
                        white-space: pre-wrap;
                      }
                      .conversation-attachments {
                        color: var(--color-text-muted);
                        font-size: 12px;
                      }
                    }
                  }
                }
              }
            }
          }
          .history-footer {
            display: flex;
            align-items: center;
            justify-content: space-between;
            gap: 8px;
            min-height: 41px;
            padding: 8px 18px;
            border-top: 1px solid var(--color-line);
            color: var(--color-text-soft);
            font-size: 12px;
          }
        }
      }
    }
  }

  .spinning {
    animation: simo-management-spin 1s linear infinite;
  }
  :focus-visible {
    outline: 2px solid var(--color-primary);
    outline-offset: 2px;
  }
}

@container (max-width: 550px) {
  .browser-guide .guide-workspace {
    .history-section {
      .history-heading {
        padding: 13px 14px;
        flex-direction: column;
        align-items: stretch;

        .search-control {
          flex: none;
          width: 100%;
        }
      }
      .history-workspace {
        grid-template-columns: minmax(0, 1fr);
        .site-list {
          flex-direction: row;
          overflow-x: auto;
          padding: 8px;
          border-right: 0;
          border-bottom: 1px solid var(--color-line);
        }
        .site-list .site-row {
          flex: none;
          width: auto;
          max-width: 230px;
        }
        .site-history .thread-scroll {
          padding: 10px;
        }
      }
    }
  }
}
@media (prefers-reduced-motion: reduce) {
  .browser-guide .spinning {
    animation: none;
  }
}
@keyframes simo-management-spin {
  to {
    transform: rotate(360deg);
  }
}
</style>
