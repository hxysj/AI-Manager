<template>
  <section class="browser-guide">
    <header class="service-bar">
      <div class="service-info">
        <img :src="simoAvatarUrl" alt="" width="28" height="28" />
        <div>
          <h2>SIMO</h2>
          <p role="status">{{ serviceStatus }}</p>
        </div>
      </div>
      <el-button
        v-if="status.available"
        size="small"
        :loading="working === 'service'"
        @click="toggleService"
      >
        {{ status.enabled ? "停止服务" : "启动服务" }}
      </el-button>
    </header>

    <p v-if="failure" class="error-copy" role="alert">{{ failure }}</p>
    <section v-if="status.available" class="chrome-profiles">
      <h2>Chrome 配置</h2>
      <ul v-if="profiles.length" class="profile-list">
        <li v-for="profile in profiles" :key="profile.id" class="profile-row">
          <Globe :size="16" aria-hidden="true" />
          <span class="profile-name" :title="profile.name">{{
            profile.name
          }}</span>
          <span
            class="profile-status"
            :class="{ connected: profile.connected }"
          >
            {{
              profile.connected
                ? "已安装 · 已连接"
                : profile.installed === true
                  ? "已安装 · 未连接"
                  : profile.installed === false
                    ? "未安装"
                    : "安装状态待确认"
            }}
          </span>
          <el-button
            v-if="!profile.connected"
            size="small"
            :loading="working === profile.id"
            :disabled="Boolean(working) && working !== profile.id"
            :type="profile.installed === false ? 'primary' : 'default'"
            @click="connectProfile(profile)"
          >
            {{ profile.installed === false ? "安装扩展" : "连接" }}
          </el-button>
        </li>
      </ul>
      <p v-else-if="loaded" class="empty-copy">没有找到 Chrome 配置。</p>
    </section>

    <section class="history-section">
      <header class="history-heading">
        <h2>网站会话</h2>
        <input
          v-model.trim="query"
          class="search-field"
          type="search"
          aria-label="搜索网站或会话"
          placeholder="搜索网站或会话"
        />
      </header>
      <div class="history-workspace">
        <nav class="site-list" aria-label="网站分组">
          <button
            v-for="site in sites"
            :key="site.hostname"
            class="site-row"
            :class="{ selected: site.hostname === currentSite?.hostname }"
            :aria-pressed="site.hostname === currentSite?.hostname"
            type="button"
            @click="selectSite(site)"
          >
            <Globe :size="15" aria-hidden="true" />
            <span :title="site.hostname">{{ site.hostname }}</span>
            <small>{{ site.threads.length }}</small>
          </button>
          <p v-if="!sites.length" class="empty-copy">
            {{
              historyLoading
                ? "正在加载会话…"
                : query
                  ? "当前列表没有匹配的会话。"
                  : "暂无网站会话。"
            }}
          </p>
          <el-button
            v-if="hasOlderSites"
            size="small"
            text
            :loading="historyLoading"
            @click="loadHistory(true)"
          >
            加载更多会话
          </el-button>
        </nav>

        <div class="site-history">
          <template v-if="currentSite">
            <h3>{{ currentSite.hostname }}</h3>
            <ul class="thread-list">
              <li v-for="thread in currentSite.threads" :key="thread.id">
                <button
                  class="thread-row"
                  :class="{ selected: thread.id === currentThreadId }"
                  :aria-expanded="thread.id === currentThreadId"
                  type="button"
                  @click="selectThread(thread.id)"
                >
                  <span class="thread-title">{{
                    thread.title || "新对话"
                  }}</span>
                  <small v-if="thread.metadata?.profileId">{{
                    profileName(thread.metadata.profileId)
                  }}</small>
                  <time :datetime="thread.updatedAt">{{
                    formatDate(thread.updatedAt)
                  }}</time>
                </button>
                <div
                  v-if="thread.id === currentThreadId"
                  class="thread-preview"
                >
                  <el-button
                    v-if="hasOlderMessages"
                    size="small"
                    text
                    :loading="messageLoading"
                    @click="loadMessages(true)"
                  >
                    查看更早的消息
                  </el-button>
                  <p v-if="messageFailure" class="error-copy" role="alert">
                    {{ messageFailure }}
                  </p>
                  <p
                    v-else-if="messageLoading && !messages.length"
                    class="empty-copy"
                  >
                    正在加载消息…
                  </p>
                  <p v-else-if="!messages.length" class="empty-copy">
                    暂无消息。
                  </p>
                  <article
                    v-for="(message, index) in messages"
                    :key="message.id || index"
                    class="conversation-message"
                  >
                    <small>{{ message.role === "user" ? "你" : "SIMO" }}</small>
                    <MarkdownContent
                      v-if="message.role === 'assistant' && message.text"
                      :text="message.text"
                    />
                    <p v-else-if="message.text">{{ message.text }}</p>
                    <span v-if="message.images"
                      >{{ message.images }} 张图片附件</span
                    >
                  </article>
                </div>
              </li>
            </ul>
          </template>
          <p v-else-if="!historyLoading" class="empty-copy">
            在 Chrome 侧栏发起对话后，会话会显示在这里。
          </p>
          <p v-if="historyFailure" class="error-copy" role="alert">
            {{ historyFailure }}
          </p>
        </div>
      </div>
    </section>
  </section>
</template>

<script setup>
import { computed, onMounted, onUnmounted, ref } from "vue"
import { Globe } from "lucide-vue-next"
import simoAvatarUrl from "../../../../browser-extension/simo-avatar.png?url"
import { ElButton } from "element-plus"
import "element-plus/es/components/button/style/css"
import MarkdownContent from "@/components/MarkdownContent.vue"
import { request } from "@/api/request"

const status = ref({ available: false, connected: false, enabled: false })
const profiles = ref([])
const loaded = ref(false)
const working = ref("")
const failure = ref("")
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
let historyPage = 0
let messagePage = 0
let messageRevision = 0
let timer
let checking = false

const serviceStatus = computed(() => {
  if (!loaded.value) return "正在检查服务"
  if (!status.value.available) return "当前系统不支持 Chrome 桌面连接"
  if (!status.value.enabled) return "服务已停止"
  const count = profiles.value.filter((profile) => profile.connected).length
  return count ? `运行中 · ${count} 个配置已连接` : "运行中 · 等待配置连接"
})

const sites = computed(() => {
  const groups = new Map()
  const keyword = query.value.toLowerCase()
  for (const thread of threads.value) {
    const domain = thread.metadata?.hostname
    if (
      !domain ||
      !(
        domain.toLowerCase().includes(keyword) ||
        thread.title?.toLowerCase().includes(keyword)
      )
    )
      continue
    if (!groups.has(domain))
      groups.set(domain, { hostname: domain, threads: [] })
    groups.get(domain).threads.push(thread)
  }
  return [...groups.values()]
})
const currentSite = computed(
  () =>
    sites.value.find((site) => site.hostname === hostname.value) ||
    sites.value[0]
)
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
  hostname.value = site.hostname
  currentThreadId.value = ""
  messageRevision++
  messageLoading.value = false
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

onMounted(() => {
  void refresh()
  void loadHistory()
  window.addEventListener("focus", refresh)
  timer = setInterval(() => {
    void refresh()
    if (historyPage === 0 && !currentThreadId.value) void loadHistory()
  }, 3500)
})
onUnmounted(() => {
  clearInterval(timer)
  window.removeEventListener("focus", refresh)
})
</script>

<style scoped lang="less">
.browser-guide {
  display: grid;
  align-content: start;
  gap: 14px;
  min-width: 0;
  padding: 14px 18px;

  h2,
  h3,
  p {
    margin: 0;
  }
  h2 {
    font-size: 14px;
  }
  h3 {
    font-size: 13px;
    overflow-wrap: anywhere;
  }

  .service-bar,
  .chrome-profiles,
  .history-section {
    min-width: 0;
    border: 1px solid var(--el-border-color-light);
    border-radius: 10px;
    background: var(--el-bg-color);
  }

  .service-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding: 12px 14px;

    .service-info {
      display: flex;
      align-items: center;
      gap: 10px;

      svg {
        color: var(--el-color-primary);
      }
      p {
        margin-top: 2px;
        font-size: 12px;
        color: var(--el-text-color-secondary);
      }
    }
  }

  .chrome-profiles > h2 {
    padding: 10px 14px;
  }
  .profile-list,
  .thread-list {
    list-style: none;
    margin: 0;
    padding: 0;
  }

  .profile-list {
    max-height: 190px;
    overflow: auto;

    .profile-row {
      display: flex;
      align-items: center;
      gap: 8px;
      min-height: 41px;
      padding: 6px 14px;
      border-top: 1px solid var(--el-border-color-lighter);

      svg {
        flex: none;
        color: var(--el-text-color-secondary);
      }
      .profile-name {
        flex: 1;
        min-width: 0;
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
      }
      .profile-status {
        flex: none;
        font-size: 12px;
        color: var(--el-text-color-secondary);
      }
      .connected {
        color: var(--el-color-success);
      }
    }
  }

  .history-heading {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 10px 14px;
    border-bottom: 1px solid var(--el-border-color-light);

    .search-field {
      width: min(210px, 55%);
      padding: 4px 8px;
      border: 1px solid var(--el-border-color);
      border-radius: 6px;
      background: var(--el-bg-color);
      color: var(--el-text-color-primary);
    }
  }

  .history-workspace {
    display: grid;
    grid-template-columns: minmax(112px, 28%) minmax(0, 1fr);
    min-height: 210px;

    .site-list {
      padding: 6px;
      border-right: 1px solid var(--el-border-color-light);

      .site-row {
        display: flex;
        align-items: center;
        gap: 6px;
        width: 100%;
        padding: 7px 8px;
        border: 0;
        border-radius: 6px;
        background: transparent;
        color: var(--el-text-color-regular);
        cursor: pointer;

        svg {
          flex: none;
        }
        span {
          flex: 1;
          overflow: hidden;
          text-overflow: ellipsis;
          white-space: nowrap;
          text-align: left;
        }
        small {
          color: var(--el-text-color-secondary);
        }
      }
    }

    .site-history {
      min-width: 0;
      padding: 10px;

      .thread-list {
        margin-top: 7px;
      }
      .thread-row {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 8px;
        width: 100%;
        padding: 7px 8px;
        border: 0;
        border-radius: 6px;
        background: transparent;
        color: var(--el-text-color-regular);
        text-align: left;
        cursor: pointer;

        .thread-title {
          flex: 1 1 130px;
          overflow-wrap: anywhere;
        }
        small,
        time {
          flex: none;
          font-size: 11px;
          color: var(--el-text-color-secondary);
        }
      }
    }

    .site-row:hover,
    .thread-row:hover,
    .selected {
      background: var(--el-color-primary-light-9);
      color: var(--el-color-primary);
    }

    .thread-preview {
      padding: 6px 8px;

      .conversation-message {
        margin-bottom: 8px;
        padding: 7px 9px;
        border: 1px solid var(--el-border-color-lighter);
        border-radius: 6px;
        overflow-wrap: anywhere;

        small {
          display: block;
          margin-bottom: 3px;
          color: var(--el-text-color-secondary);
        }
        p {
          white-space: pre-wrap;
        }
      }
    }
  }

  .error-copy,
  .empty-copy {
    padding: 6px 10px;
    font-size: 12px;
  }
  .error-copy {
    color: var(--el-color-danger);
    overflow-wrap: anywhere;
  }
  .empty-copy {
    color: var(--el-text-color-secondary);
  }
}
</style>
