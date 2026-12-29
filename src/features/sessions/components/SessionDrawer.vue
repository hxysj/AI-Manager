<template>
  <div v-if="session" class="session-drawer">
    <div class="session-drawer-overlay" @click="$emit('close')"></div>
    <aside class="session-drawer-panel" role="dialog" aria-label="会话详情">
      <header class="session-drawer-head">
        <div class="session-drawer-title-group">
          <div class="session-drawer-title-row">
            <AiIcon
              v-if="cliIcon"
              class="session-drawer-cli-icon"
              :name="cliIcon"
              :alt="`${session.cliName || session.cli} 图标`"
            />
            <span class="session-drawer-cli-pill">
              {{ session.cliName || session.cli }}
            </span>
            <h2 class="session-drawer-title" :title="session.title">
              {{ session.title }}
            </h2>
          </div>
          <div class="session-drawer-sub">
            <button
              v-if="session.projectPath"
              class="session-inline-filter"
              type="button"
              title="点击按此项目筛选会话"
              @click="handleFilterProject"
            >
              {{ session.projectName || "未识别项目" }}
            </button>
            <span v-else>{{ session.projectName || "未识别项目" }}</span>
            <span class="session-dot">·</span>
            <span>{{ session.model || "未识别模型" }}</span>
            <span class="session-dot">·</span>
            <span>{{ session.messageCount }} 条消息</span>
            <span class="session-dot">·</span>
            <span>{{ formatDateTime(session.updatedAt) }}</span>
          </div>
        </div>

        <button
          class="session-drawer-close"
          type="button"
          title="关闭详情（Esc）"
          aria-label="关闭详情"
          @click="$emit('close')"
        >
          <X :size="16" />
        </button>
      </header>

      <div class="session-drawer-actions-bar">
        <div
          class="session-drawer-tabs"
          role="tablist"
          aria-label="会话详情视图"
        >
          <button
            v-for="tab in tabs"
            :key="tab.id"
            class="session-drawer-tab"
            :class="{ 'is-active': activeTab === tab.id }"
            type="button"
            role="tab"
            :aria-selected="activeTab === tab.id"
            @click="activeTab = tab.id"
          >
            <span>{{ tab.label }}</span>
            <span v-if="tab.count !== null" class="session-drawer-tab-count">
              {{ tab.count }}
            </span>
          </button>
        </div>

        <div class="session-drawer-tools">
          <template
            v-if="
              activeTab === 'messages' && !pending && visibleMessages.length
            "
          >
            <button
              class="session-mini-btn"
              type="button"
              title="滚动到顶部"
              @click="scrollContentEdge('top')"
            >
              <ArrowUpToLine :size="14" />
            </button>
            <button
              class="session-mini-btn"
              type="button"
              title="滚动到底部"
              @click="scrollContentEdge('bottom')"
            >
              <ArrowDownToLine :size="14" />
            </button>
          </template>
          <button
            v-else-if="activeTab === 'tools' && toolCalls.length > 1"
            class="session-mini-btn session-mini-btn-text"
            type="button"
            @click="toggleAllTools"
          >
            <ChevronsDownUp v-if="allToolsExpanded" :size="14" />
            <ChevronsUpDown v-else :size="14" />
            {{ allToolsExpanded ? "全部折叠" : "全部展开" }}
          </button>
        </div>
      </div>

      <div class="session-drawer-body">
        <div
          ref="contentRef"
          class="session-drawer-content"
          :class="{ 'has-nav': messageNavPositions.length > 0 }"
          @scroll="updateActiveMessage"
        >
          <div v-if="pending" class="session-drawer-state">
            正在加载会话消息……
          </div>

          <section
            v-else-if="activeTab === 'messages'"
            class="session-drawer-section"
          >
            <div class="session-message-toolbar">
              <label class="session-message-search">
                <Search
                  :size="15"
                  class="session-message-search-icon"
                  aria-hidden="true"
                />
                <input
                  v-model.trim="messageKeyword"
                  class="session-message-search-input"
                  type="text"
                  aria-label="搜索当前会话消息"
                  placeholder="搜索当前会话消息内容…"
                />
                <button
                  v-if="messageKeyword"
                  class="session-message-search-clear"
                  type="button"
                  aria-label="清除消息搜索"
                  @click="messageKeyword = ''"
                >
                  <X :size="13" />
                </button>
              </label>

              <div
                class="session-role-filters"
                role="group"
                aria-label="按角色筛选消息"
              >
                <button
                  v-for="item in roleFilterOptions"
                  :key="item.id"
                  class="session-role-pill"
                  :class="{ 'is-active': roleFilter === item.id }"
                  type="button"
                  @click="roleFilter = item.id"
                >
                  <span>{{ item.label }}</span>
                  <span class="session-role-pill-count">{{ item.count }}</span>
                </button>
              </div>
            </div>

            <div v-if="visibleMessages.length" class="session-message-list">
              <article
                v-for="item in visibleMessages"
                :id="messageTargetId(item.index)"
                :key="`${item.message.role}-${item.index}`"
                :data-message-index="item.index"
                class="session-chat-message"
                :class="`is-${item.message.role || 'system'}`"
              >
                <div class="session-chat-avatar">
                  <component :is="roleIcon(item.message.role)" :size="15" />
                </div>
                <div class="session-chat-body">
                  <div class="session-chat-meta">
                    <span class="session-chat-role">{{
                      roleLabel(item.message.role)
                    }}</span>
                    <span class="session-chat-index"
                      >#{{ item.index + 1 }}</span
                    >
                    <span
                      v-if="item.message.timestamp"
                      class="session-chat-time"
                    >
                      {{ formatDateTime(item.message.timestamp) }}
                    </span>
                    <button
                      class="session-chat-copy"
                      type="button"
                      title="复制消息内容"
                      @click="
                        copyText(`msg-${item.index}`, item.message.content)
                      "
                    >
                      <Check
                        v-if="copiedKey === `msg-${item.index}`"
                        :size="13"
                      />
                      <Copy v-else :size="13" />
                      {{
                        copiedKey === `msg-${item.index}` ? "已复制" : "复制"
                      }}
                    </button>
                  </div>
                  <div class="session-chat-bubble">
                    <p class="session-chat-text">{{ item.message.content }}</p>
                  </div>
                </div>
              </article>
            </div>

            <div v-else class="session-drawer-state">
              <span>没有匹配的消息。</span>
              <button
                v-if="messageKeyword || roleFilter !== 'all'"
                class="session-drawer-btn"
                type="button"
                @click="resetMessageFilters"
              >
                重置消息筛选
              </button>
            </div>
          </section>

          <section
            v-else-if="activeTab === 'files'"
            class="session-drawer-section"
          >
            <div v-if="files.length" class="session-file-list">
              <article
                v-for="(file, index) in files"
                :key="file"
                class="session-file-card"
              >
                <button
                  class="session-file-path"
                  type="button"
                  :title="`打开 ${file}`"
                  @click="$emit('open-path', file)"
                >
                  <FileCode :size="15" class="session-file-icon" />
                  <span class="session-file-text">{{ file }}</span>
                </button>
                <button
                  class="session-section-copy"
                  type="button"
                  @click="copyText(`file-${index}`, file)"
                >
                  <Check v-if="copiedKey === `file-${index}`" :size="13" />
                  <Copy v-else :size="13" />
                  {{ copiedKey === `file-${index}` ? "已复制" : "复制" }}
                </button>
              </article>
            </div>
            <div v-else class="session-drawer-state">
              当前会话未解析到引用文件。
            </div>
          </section>

          <section
            v-else-if="activeTab === 'tools'"
            class="session-drawer-section"
          >
            <div v-if="toolCalls.length" class="session-tool-list">
              <details
                v-for="(tool, index) in toolCalls"
                :key="`${tool.name}-${index}`"
                class="session-tool-card"
                :open="openToolIndexes.has(index)"
                @toggle="onToolToggle(index, $event)"
              >
                <summary class="session-tool-summary">
                  <span class="session-tool-index">{{ index + 1 }}</span>
                  <span class="session-tool-name">{{ tool.name }}</span>
                  <button
                    class="session-section-copy"
                    type="button"
                    @click.prevent.stop="
                      copyText(`tool-${index}`, JSON.stringify(tool, null, 2))
                    "
                  >
                    <Check v-if="copiedKey === `tool-${index}`" :size="13" />
                    <Copy v-else :size="13" />
                    {{ copiedKey === `tool-${index}` ? "已复制" : "复制" }}
                  </button>
                </summary>
                <div class="session-tool-body">
                  <div class="session-tool-block">
                    <span class="session-tool-label">参数</span>
                    <pre class="session-code-block">{{
                      tool.arguments || "无"
                    }}</pre>
                  </div>
                  <div class="session-tool-block">
                    <span class="session-tool-label">结果</span>
                    <pre class="session-code-block">{{
                      tool.result || "无"
                    }}</pre>
                  </div>
                </div>
              </details>
            </div>
            <div v-else class="session-drawer-state">
              当前会话未解析到工具调用记录。
            </div>
          </section>

          <section v-else class="session-drawer-section">
            <article class="session-info-card">
              <span class="session-info-label">会话摘要</span>
              <p class="session-info-text">
                {{ session.summary || "暂无摘要。" }}
              </p>
            </article>

            <dl class="session-meta-grid">
              <div class="session-meta-cell">
                <dt>来源 CLI</dt>
                <dd>{{ session.cliName || session.cli }}</dd>
              </div>
              <div class="session-meta-cell">
                <dt>模型</dt>
                <dd>{{ session.model || "未识别" }}</dd>
              </div>
              <div v-if="session.sessionType" class="session-meta-cell">
                <dt>会话类型</dt>
                <dd>{{ session.sessionType }}</dd>
              </div>
              <div v-if="session.tokenCount > 0" class="session-meta-cell">
                <dt>Token 用量</dt>
                <dd>{{ Number(session.tokenCount).toLocaleString() }}</dd>
              </div>
              <div class="session-meta-cell">
                <dt>消息数</dt>
                <dd>{{ session.messageCount }}</dd>
              </div>
              <div class="session-meta-cell">
                <dt>状态</dt>
                <dd>{{ session.readOnly ? "只读" : "可管理" }}</dd>
              </div>
              <div class="session-meta-cell">
                <dt>创建时间</dt>
                <dd>{{ formatDateTime(session.createdAt) }}</dd>
              </div>
              <div class="session-meta-cell">
                <dt>更新时间</dt>
                <dd>{{ formatDateTime(session.updatedAt) }}</dd>
              </div>
            </dl>

            <article v-if="session.externalSessionId" class="session-info-card">
              <div class="session-info-head">
                <span class="session-info-label">会话 ID</span>
                <button
                  class="session-section-copy"
                  type="button"
                  @click="copyText('session-id', session.externalSessionId)"
                >
                  <Check v-if="copiedKey === 'session-id'" :size="13" />
                  <Copy v-else :size="13" />
                  {{ copiedKey === "session-id" ? "已复制" : "复制" }}
                </button>
              </div>
              <p class="session-info-text session-info-mono">
                {{ session.externalSessionId }}
              </p>
            </article>

            <article v-if="session.parentSessionId" class="session-info-card">
              <div class="session-info-head">
                <span class="session-info-label">父会话 ID</span>
                <button
                  class="session-section-copy"
                  type="button"
                  @click="copyText('parent-id', session.parentSessionId)"
                >
                  <Check v-if="copiedKey === 'parent-id'" :size="13" />
                  <Copy v-else :size="13" />
                  {{ copiedKey === "parent-id" ? "已复制" : "复制" }}
                </button>
              </div>
              <p class="session-info-text session-info-mono">
                {{ session.parentSessionId }}
              </p>
            </article>

            <article v-if="session.accountUid" class="session-info-card">
              <div class="session-info-head">
                <span class="session-info-label">账号 UID</span>
                <button
                  class="session-section-copy"
                  type="button"
                  @click="copyText('account-uid', session.accountUid)"
                >
                  <Check v-if="copiedKey === 'account-uid'" :size="13" />
                  <Copy v-else :size="13" />
                  {{ copiedKey === "account-uid" ? "已复制" : "复制" }}
                </button>
              </div>
              <p class="session-info-text session-info-mono">
                {{ session.accountUid }}
              </p>
            </article>

            <article
              v-if="session.instances?.length || session.sourceInstance"
              class="session-info-card"
            >
              <span class="session-info-label">数据实例</span>
              <p class="session-info-text">
                {{
                  session.instances?.length
                    ? session.instances.join("、")
                    : session.sourceInstance
                }}
              </p>
            </article>

            <article class="session-info-card">
              <div class="session-info-head">
                <span class="session-info-label">项目路径</span>
                <button
                  v-if="session.projectPath"
                  class="session-section-copy"
                  type="button"
                  @click="copyText('project-path', session.projectPath)"
                >
                  <Check v-if="copiedKey === 'project-path'" :size="13" />
                  <Copy v-else :size="13" />
                  {{ copiedKey === "project-path" ? "已复制" : "复制" }}
                </button>
              </div>
              <button
                v-if="session.projectPath"
                class="session-path-link"
                type="button"
                @click="$emit('open-path', session.projectPath)"
              >
                {{ session.projectPath }}
              </button>
              <p v-else class="session-info-text">未识别项目路径。</p>
            </article>

            <article v-if="session.rawPath" class="session-info-card">
              <div class="session-info-head">
                <span class="session-info-label">原始文件路径</span>
                <button
                  class="session-section-copy"
                  type="button"
                  @click="copyText('raw-path', session.rawPath)"
                >
                  <Check v-if="copiedKey === 'raw-path'" :size="13" />
                  <Copy v-else :size="13" />
                  {{ copiedKey === "raw-path" ? "已复制" : "复制" }}
                </button>
              </div>
              <button
                class="session-path-link"
                type="button"
                @click="$emit('open-path', session.rawPath)"
              >
                {{ session.rawPath }}
              </button>
            </article>
          </section>
        </div>

        <nav
          v-if="messageNavPositions.length"
          ref="messageNavRef"
          class="session-message-nav"
          aria-label="消息快速导航"
          @pointerdown="startMessageScrollDrag"
        >
          <span
            class="session-message-nav-thumb"
            :style="{
              top: `${messageScrollThumb.top}%`,
              height: `${messageScrollThumb.height}%`
            }"
            @pointerdown.stop="startMessageScrollDrag"
          ></span>
          <button
            v-for="item in messageNavPositions"
            :key="`nav-${item.index}`"
            class="session-message-nav-item"
            :class="[
              `is-${item.role || 'system'}`,
              { 'is-active': activeMessageIndex === item.index }
            ]"
            :style="{ top: `${item.top}%` }"
            type="button"
            :title="`#${item.index + 1} ${roleLabel(item.role)}`"
            @pointerdown.stop
            @click="scrollToMessage(item.index)"
          >
            <component :is="roleIcon(item.role)" :size="10" />
          </button>
        </nav>
      </div>

      <footer class="session-drawer-footer">
        <div class="session-drawer-footer-left">
          <button
            v-if="session.projectPath"
            class="session-drawer-btn"
            type="button"
            title="打开项目目录"
            @click="$emit('open-path', session.projectPath)"
          >
            <FolderOpen :size="15" />
            项目目录
          </button>
          <button
            v-if="session.rawPath"
            class="session-drawer-btn"
            type="button"
            title="打开原始 Session 文件"
            @click="$emit('open-path', session.rawPath)"
          >
            <FileCode :size="15" />
            源文件
          </button>
        </div>

        <div class="session-drawer-footer-right">
          <button
            class="session-drawer-btn"
            type="button"
            :disabled="pending || !messages.length"
            title="复制当前会话全部消息"
            @click="copyAllMessages"
          >
            <Check v-if="copiedKey === '__all__'" :size="15" />
            <Copy v-else :size="15" />
            {{ copiedKey === "__all__" ? "已复制" : "复制对话" }}
          </button>
        </div>
      </footer>
    </aside>
  </div>
</template>

<script setup>
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue"
import {
  ArrowDownToLine,
  ArrowUpToLine,
  Bot,
  Check,
  ChevronsDownUp,
  ChevronsUpDown,
  Copy,
  FileCode,
  FolderOpen,
  Info,
  Search,
  UserRound,
  Wrench,
  X
} from "lucide-vue-next"
import AiIcon from "@/components/AiIcon.vue"
import { createMessage } from "@/utils/message"
import { formatDateTime } from "@/utils/formatters"

const props = defineProps({
  messages: {
    type: Array,
    required: true
  },
  pending: {
    type: Boolean,
    required: true
  },
  session: {
    type: Object,
    default: null
  },
  cliIcon: {
    type: String,
    default: ""
  }
})

const emit = defineEmits(["close", "open-path", "filter-project"])

const activeTab = ref("overview")
const messageKeyword = ref("")
const roleFilter = ref("all")
const activeMessageIndex = ref(null)
const contentRef = ref(null)
const messageNavRef = ref(null)
const messageNavPositions = ref([])
const messageScrollThumb = ref({ top: 0, height: 100 })
const messageScrollDragOffset = ref(0)
const openToolIndexes = ref(new Set())
const copiedKey = ref("")
let copiedTimer = null

const files = computed(() =>
  Array.from(new Set(props.messages.flatMap((item) => item.files || [])))
)

const toolCalls = computed(() =>
  props.messages.flatMap((item) => item.toolCalls || [])
)

const tabs = computed(() => [
  { id: "overview", label: "概览与信息", count: null },
  { id: "messages", label: "对话消息", count: props.messages.length },
  { id: "files", label: "引用文件", count: files.value.length },
  { id: "tools", label: "工具调用", count: toolCalls.value.length }
])

const roleFilterOptions = computed(() => {
  const counts = { user: 0, assistant: 0, tool: 0, system: 0 }
  for (const msg of props.messages) {
    if (msg.role in counts) counts[msg.role] += 1
  }
  const list = [{ id: "all", label: "全部", count: props.messages.length }]
  if (counts.user) list.push({ id: "user", label: "用户", count: counts.user })
  if (counts.assistant) {
    list.push({ id: "assistant", label: "助手", count: counts.assistant })
  }
  if (counts.tool) list.push({ id: "tool", label: "工具", count: counts.tool })
  if (counts.system) {
    list.push({ id: "system", label: "系统", count: counts.system })
  }
  return list
})

const visibleMessages = computed(() => {
  const kw = messageKeyword.value.toLowerCase()
  return props.messages
    .map((message, index) => ({ message, index }))
    .filter((item) => {
      if (
        roleFilter.value !== "all" &&
        item.message.role !== roleFilter.value
      ) {
        return false
      }
      if (!kw) return true
      return [item.message.role, item.message.content]
        .join(" ")
        .toLowerCase()
        .includes(kw)
    })
})

const allToolsExpanded = computed(
  () =>
    toolCalls.value.length > 0 &&
    toolCalls.value.every((_, index) => openToolIndexes.value.has(index))
)

function roleLabel(role) {
  const labels = {
    user: "用户",
    assistant: "AI 助手",
    tool: "工具",
    system: "系统"
  }
  return labels[role] || role || "消息"
}

function roleIcon(role) {
  const icons = {
    user: UserRound,
    assistant: Bot,
    tool: Wrench,
    system: Info
  }
  return icons[role] || Info
}

function messageTargetId(index) {
  return `session-message-${index}`
}

function handleFilterProject() {
  emit("filter-project", props.session)
  emit("close")
}

function resetMessageFilters() {
  messageKeyword.value = ""
  roleFilter.value = "all"
}

function scrollContentEdge(edge) {
  const content = contentRef.value
  if (!content) return
  content.scrollTo({
    top: edge === "top" ? 0 : content.scrollHeight,
    behavior: "smooth"
  })
}

function scrollToMessage(index) {
  const content = contentRef.value
  const messageElement = document.getElementById(messageTargetId(index))
  if (!content || !messageElement) return
  activeMessageIndex.value = index
  content.scrollTo({
    top: Math.max(messageElement.offsetTop - 16, 0),
    behavior: "smooth"
  })
}

function onToolToggle(index, event) {
  const next = new Set(openToolIndexes.value)
  if (event.target.open) next.add(index)
  else next.delete(index)
  openToolIndexes.value = next
}

function toggleAllTools() {
  if (allToolsExpanded.value) {
    openToolIndexes.value = new Set()
  } else {
    openToolIndexes.value = new Set(toolCalls.value.map((_, index) => index))
  }
}

function updateMessageNavPositions() {
  const content = contentRef.value
  if (!content || activeTab.value !== "messages") {
    messageNavPositions.value = []
    return
  }

  const messageElements = Array.from(
    content.querySelectorAll(".session-chat-message")
  )
  if (!messageElements.length) {
    messageNavPositions.value = []
    return
  }

  const maxScrollTop = Math.max(content.scrollHeight - content.clientHeight, 1)
  const positions = messageElements.map((item) => {
    const index = Number(item.dataset.messageIndex)
    const message = props.messages[index] || {}
    const targetTop = Math.min(item.offsetTop, maxScrollTop)
    return {
      index,
      role: message.role,
      top: Math.min(Math.max((targetTop / maxScrollTop) * 100, 4), 96)
    }
  })

  let previousKeptTop = null
  messageNavPositions.value = positions.filter((item, index) => {
    const keep =
      index === 0 ||
      index === positions.length - 1 ||
      previousKeptTop === null ||
      item.top - previousKeptTop >= 2.4
    if (keep) previousKeptTop = item.top
    return keep
  })

  updateActiveMessage()
  updateMessageScrollThumb()
}

function updateActiveMessage() {
  const content = contentRef.value
  if (!content || activeTab.value !== "messages") return

  const current = messageNavPositions.value
    .slice()
    .reverse()
    .find((item) => {
      const el = document.getElementById(messageTargetId(item.index))
      return el && el.offsetTop <= content.scrollTop + 28
    })

  activeMessageIndex.value = current?.index ?? activeMessageIndex.value
  updateMessageScrollThumb()
}

function updateMessageScrollThumb() {
  const content = contentRef.value
  if (!content || activeTab.value !== "messages") {
    messageScrollThumb.value = { top: 0, height: 100 }
    return
  }

  const maxScrollTop = Math.max(content.scrollHeight - content.clientHeight, 0)
  const height = Math.min(
    Math.max(
      (content.clientHeight / Math.max(content.scrollHeight, 1)) * 100,
      6
    ),
    100
  )
  messageScrollThumb.value = {
    top: maxScrollTop ? (content.scrollTop / maxScrollTop) * (100 - height) : 0,
    height
  }
}

function updateMessageScrollByPointer(event) {
  const content = contentRef.value
  const nav = messageNavRef.value
  if (!content || !nav) return

  const rect = nav.getBoundingClientRect()
  const maxScrollTop = Math.max(content.scrollHeight - content.clientHeight, 0)
  const thumbHeight = (messageScrollThumb.value.height / 100) * rect.height
  const maxThumbTop = Math.max(rect.height - thumbHeight, 1)
  const pointerTop = Math.min(
    Math.max(event.clientY - rect.top - messageScrollDragOffset.value, 0),
    maxThumbTop
  )
  content.scrollTop = (pointerTop / maxThumbTop) * maxScrollTop
  updateActiveMessage()
}

function startMessageScrollDrag(event) {
  const nav = messageNavRef.value
  if (!nav) return

  const navRect = nav.getBoundingClientRect()
  const thumbHeight = (messageScrollThumb.value.height / 100) * navRect.height
  event.preventDefault()
  messageScrollDragOffset.value =
    event.currentTarget === nav ? thumbHeight / 2 : event.offsetY
  updateMessageScrollByPointer(event)
  window.addEventListener("pointermove", updateMessageScrollByPointer)
  window.addEventListener("pointerup", stopMessageScrollDrag, { once: true })
}

function stopMessageScrollDrag() {
  window.removeEventListener("pointermove", updateMessageScrollByPointer)
}

function scheduleMessageNavPositions() {
  nextTick(() => {
    requestAnimationFrame(updateMessageNavPositions)
  })
}

function markCopied(key) {
  copiedKey.value = key
  if (copiedTimer) clearTimeout(copiedTimer)
  copiedTimer = setTimeout(() => {
    copiedKey.value = ""
  }, 1500)
}

async function copyText(key, value) {
  try {
    await navigator.clipboard.writeText(value || "")
    markCopied(key)
    createMessage.success("已复制到剪贴板")
  } catch {
    createMessage.error("复制失败")
  }
}

async function copyAllMessages() {
  if (!props.messages.length) return
  const text = props.messages
    .map(
      (msg, index) =>
        `[${index + 1}] ${roleLabel(msg.role)}${msg.timestamp ? ` (${formatDateTime(msg.timestamp)})` : ""}\n${msg.content || ""}`
    )
    .join("\n\n---\n\n")
  await copyText("__all__", text)
}

watch(
  () => props.session?.id,
  () => {
    activeTab.value = "overview"
    messageKeyword.value = ""
    roleFilter.value = "all"
    activeMessageIndex.value = null
    openToolIndexes.value = new Set()
    if (contentRef.value) contentRef.value.scrollTop = 0
    scheduleMessageNavPositions()
  }
)

watch(
  () => [
    props.messages,
    messageKeyword.value,
    roleFilter.value,
    activeTab.value
  ],
  () => {
    scheduleMessageNavPositions()
  },
  { deep: true }
)

watch(
  () => props.pending,
  () => {
    scheduleMessageNavPositions()
  }
)

onMounted(() => {
  scheduleMessageNavPositions()
  window.addEventListener("resize", scheduleMessageNavPositions)
})

onBeforeUnmount(() => {
  if (copiedTimer) clearTimeout(copiedTimer)
  window.removeEventListener("resize", scheduleMessageNavPositions)
  window.removeEventListener("pointermove", updateMessageScrollByPointer)
  window.removeEventListener("pointerup", stopMessageScrollDrag)
})
</script>

<style scoped lang="less">
.session-drawer {
  position: fixed;
  inset: 0;
  z-index: 30;

  .session-drawer-overlay {
    position: absolute;
    inset: 0;
    background: rgba(15, 23, 42, 0.24);
  }

  .session-drawer-panel {
    position: absolute;
    top: 0;
    right: 0;
    bottom: 0;
    display: flex;
    width: min(760px, 100%);
    flex-direction: column;
    overflow: hidden;
    border-left: 1px solid var(--color-line);
    background: var(--color-panel);
    box-shadow: var(--shadow-panel);

    .session-drawer-head {
      display: flex;
      flex: none;
      align-items: flex-start;
      justify-content: space-between;
      gap: 12px;
      padding: 16px 18px 14px;
      border-bottom: 1px solid var(--color-line);

      .session-drawer-title-group {
        display: flex;
        min-width: 0;
        flex: 1;
        flex-direction: column;
        gap: 6px;

        .session-drawer-title-row {
          display: flex;
          min-width: 0;
          align-items: center;
          gap: 8px;

          .session-drawer-cli-icon {
            width: 18px;
            height: 18px;
            flex: none;
          }

          .session-drawer-cli-pill {
            display: inline-flex;
            flex: none;
            align-items: center;
            height: 24px;
            padding: 0 8px;
            border: 1px solid var(--color-info-line);
            border-radius: 999px;
            background: var(--color-primary-soft);
            color: var(--color-primary);
            font-size: var(--font-size-xs);
            line-height: 1;
            white-space: nowrap;
          }

          .session-drawer-title {
            margin: 0;
            min-width: 0;
            overflow: hidden;
            color: var(--color-text);
            font-size: var(--font-size-lg);
            text-overflow: ellipsis;
            white-space: nowrap;
          }
        }

        .session-drawer-sub {
          display: flex;
          flex-wrap: wrap;
          align-items: center;
          gap: 6px;
          color: var(--color-text-muted);
          font-size: var(--font-size-sm);
          font-variant-numeric: tabular-nums;

          .session-inline-filter {
            padding: 0 4px;
            border: 0;
            border-radius: 4px;
            background: transparent;
            color: var(--color-text-muted);
            cursor: pointer;
            font: inherit;

            &:hover {
              background: var(--color-primary-soft);
              color: var(--color-primary);
            }
          }

          .session-dot {
            color: var(--color-text-soft);
          }
        }
      }

      .session-drawer-close {
        display: inline-grid;
        width: 34px;
        height: 34px;
        flex: none;
        padding: 0;
        place-items: center;
        border: 1px solid var(--color-line);
        border-radius: 8px;
        background: var(--color-panel);
        color: var(--color-text-muted);
        cursor: pointer;

        &:hover {
          border-color: var(--color-primary);
          background: var(--color-primary-soft);
          color: var(--color-primary);
        }
      }
    }

    .session-drawer-actions-bar {
      display: flex;
      flex: none;
      align-items: center;
      justify-content: space-between;
      gap: 8px;
      padding: 8px 18px;
      border-bottom: 1px solid var(--color-line);

      .session-drawer-tabs {
        display: flex;
        align-items: center;
        gap: 6px;

        .session-drawer-tab {
          display: inline-flex;
          align-items: center;
          gap: 6px;
          height: 32px;
          padding: 0 10px;
          border: 1px solid transparent;
          border-radius: 6px;
          background: transparent;
          color: var(--color-text-muted);
          cursor: pointer;
          font-size: var(--font-size-sm);
          white-space: nowrap;
          transition:
            background-color 0.15s ease,
            color 0.15s ease,
            border-color 0.15s ease;

          &:hover {
            background: var(--color-panel-soft);
            color: var(--color-text);
          }

          &.is-active {
            border-color: var(--color-info-line);
            background: var(--color-primary-soft);
            color: var(--color-primary);

            .session-drawer-tab-count {
              background: var(--color-panel);
              color: var(--color-primary);
            }
          }

          .session-drawer-tab-count {
            padding: 0 6px;
            border-radius: 999px;
            background: var(--color-panel-soft);
            color: var(--color-text-muted);
            font-size: var(--font-size-xs);
            font-variant-numeric: tabular-nums;
          }
        }
      }

      .session-drawer-tools {
        display: flex;
        align-items: center;
        gap: 6px;

        .session-mini-btn {
          display: inline-flex;
          flex: none;
          align-items: center;
          justify-content: center;
          gap: 4px;
          width: 30px;
          height: 30px;
          padding: 0;
          border: 1px solid var(--color-line);
          border-radius: 6px;
          background: var(--color-panel);
          color: var(--color-text-muted);
          cursor: pointer;
          font-size: var(--font-size-xs);
          white-space: nowrap;

          &:hover {
            border-color: var(--color-primary);
            color: var(--color-primary);
          }

          &.session-mini-btn-text {
            width: auto;
            padding: 0 9px;
          }
        }
      }
    }

    .session-drawer-body {
      position: relative;
      min-height: 0;
      flex: 1;

      .session-drawer-content {
        position: absolute;
        inset: 0;
        overflow: auto;
        padding: 14px 18px;

        &.has-nav {
          padding-right: 58px;
        }

        .session-drawer-section {
          display: flex;
          flex-direction: column;
          gap: 12px;

          .session-message-toolbar {
            display: flex;
            flex-wrap: wrap;
            align-items: center;
            gap: 8px;

            .session-message-search {
              display: flex;
              flex: 1;
              min-width: 180px;
              height: 36px;
              align-items: center;
              gap: 6px;
              padding: 0 10px;
              border: 1px solid var(--color-line);
              border-radius: 8px;
              background: var(--color-panel);
              color: var(--color-text-muted);

              &:focus-within {
                border-color: var(--color-primary);
                box-shadow: 0 0 0 3px rgba(37, 99, 235, 0.12);
              }

              .session-message-search-icon {
                flex: none;
              }

              .session-message-search-input {
                flex: 1;
                min-width: 0;
                border: 0;
                background: transparent;
                color: var(--color-text);
                font: inherit;
                font-size: var(--font-size-sm);
                outline: none;

                &::placeholder {
                  color: var(--color-text-soft);
                }
              }

              .session-message-search-clear {
                display: inline-grid;
                width: 20px;
                height: 20px;
                padding: 0;
                place-items: center;
                border: 0;
                border-radius: 50%;
                background: transparent;
                color: var(--color-text-muted);
                cursor: pointer;

                &:hover {
                  background: var(--color-line);
                  color: var(--color-text);
                }
              }
            }

            .session-role-filters {
              display: flex;
              flex-wrap: wrap;
              align-items: center;
              gap: 5px;

              .session-role-pill {
                display: inline-flex;
                align-items: center;
                gap: 4px;
                height: 30px;
                padding: 0 10px;
                border: 1px solid var(--color-line);
                border-radius: 999px;
                background: var(--color-panel);
                color: var(--color-text-muted);
                cursor: pointer;
                font-size: var(--font-size-xs);
                white-space: nowrap;

                &:hover {
                  border-color: var(--color-line-strong);
                  color: var(--color-text);
                }

                &.is-active {
                  border-color: var(--color-primary-solid);
                  background: var(--color-primary-solid);
                  color: #ffffff;
                }

                .session-role-pill-count {
                  font-variant-numeric: tabular-nums;
                  opacity: 0.85;
                }
              }
            }
          }

          .session-message-list {
            display: flex;
            flex-direction: column;
            gap: 14px;

            .session-chat-message {
              display: flex;
              align-items: flex-start;
              gap: 10px;

              &.is-user {
                flex-direction: row-reverse;

                .session-chat-avatar {
                  border-color: var(--color-primary-solid);
                  background: var(--color-primary-solid);
                  color: #ffffff;
                }

                .session-chat-body {
                  align-items: flex-end;

                  .session-chat-bubble {
                    border-color: var(--color-info-line);
                    background: var(--color-primary-soft);
                  }
                }
              }

              &.is-assistant {
                .session-chat-avatar {
                  border-color: var(--color-line);
                  background: var(--color-panel-soft);
                  color: var(--color-primary);
                }
              }

              &.is-tool {
                .session-chat-avatar {
                  border-color: var(--color-warning-line);
                  background: var(--color-warning-soft);
                  color: var(--color-warning);
                }

                .session-chat-body .session-chat-bubble {
                  border-color: var(--color-warning-line);
                  background: var(--color-warning-soft);
                }
              }

              &.is-system {
                .session-chat-body .session-chat-bubble {
                  border-style: dashed;
                  background: var(--color-panel-soft);
                }
              }

              .session-chat-avatar {
                display: grid;
                width: 30px;
                height: 30px;
                flex: none;
                place-items: center;
                border: 1px solid var(--color-line);
                border-radius: 50%;
                background: var(--color-panel);
                color: var(--color-text-muted);
              }

              .session-chat-body {
                display: flex;
                min-width: 0;
                max-width: 88%;
                flex-direction: column;
                gap: 4px;

                .session-chat-meta {
                  display: flex;
                  align-items: center;
                  gap: 6px;
                  color: var(--color-text-soft);
                  font-size: var(--font-size-xs);
                  font-variant-numeric: tabular-nums;

                  .session-chat-role {
                    color: var(--color-text-muted);
                  }

                  .session-chat-copy {
                    display: inline-flex;
                    align-items: center;
                    gap: 3px;
                    height: 22px;
                    padding: 0 6px;
                    border: 0;
                    border-radius: 4px;
                    background: transparent;
                    color: var(--color-text-soft);
                    cursor: pointer;
                    font-size: var(--font-size-xs);

                    &:hover {
                      background: var(--color-panel-soft);
                      color: var(--color-primary);
                    }
                  }
                }

                .session-chat-bubble {
                  padding: 10px 14px;
                  border: 1px solid var(--color-line);
                  border-radius: 8px;
                  background: var(--color-panel);

                  .session-chat-text {
                    margin: 0;
                    color: var(--color-text);
                    font-family:
                      ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
                    font-size: var(--font-size-sm);
                    line-height: 1.65;
                    white-space: pre-wrap;
                    overflow-wrap: anywhere;
                  }
                }
              }
            }
          }

          .session-file-list {
            display: flex;
            flex-direction: column;
            gap: 8px;

            .session-file-card {
              display: flex;
              align-items: center;
              justify-content: space-between;
              gap: 8px;
              padding: 10px 12px;
              border: 1px solid var(--color-line);
              border-radius: 8px;
              background: var(--color-panel);

              &:hover {
                background: var(--color-panel-soft);
              }

              .session-file-path {
                display: flex;
                min-width: 0;
                flex: 1;
                align-items: center;
                gap: 8px;
                padding: 0;
                border: 0;
                background: transparent;
                color: var(--color-text);
                cursor: pointer;
                font-family:
                  ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
                font-size: var(--font-size-sm);
                text-align: left;

                &:hover {
                  color: var(--color-primary);
                }

                .session-file-icon {
                  flex: none;
                  color: var(--color-text-muted);
                }

                .session-file-text {
                  min-width: 0;
                  overflow-wrap: anywhere;
                }
              }
            }
          }

          .session-tool-list {
            display: flex;
            flex-direction: column;
            gap: 8px;

            .session-tool-card {
              overflow: hidden;
              border: 1px solid var(--color-line);
              border-radius: 8px;
              background: var(--color-panel);

              .session-tool-summary {
                display: flex;
                align-items: center;
                gap: 8px;
                min-height: 40px;
                padding: 6px 12px;
                color: var(--color-text);
                cursor: pointer;
                font-size: var(--font-size-sm);
                user-select: none;

                &:hover {
                  background: var(--color-panel-soft);
                }

                .session-tool-index {
                  display: inline-flex;
                  width: 22px;
                  height: 22px;
                  flex: none;
                  align-items: center;
                  justify-content: center;
                  border-radius: 50%;
                  background: var(--color-primary-soft);
                  color: var(--color-primary);
                  font-size: var(--font-size-xs);
                }

                .session-tool-name {
                  min-width: 0;
                  flex: 1;
                  overflow: hidden;
                  font-family:
                    ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
                  text-overflow: ellipsis;
                  white-space: nowrap;
                }
              }

              .session-tool-body {
                display: flex;
                flex-direction: column;
                gap: 10px;
                padding: 12px;
                border-top: 1px solid var(--color-line);
                background: var(--color-panel-soft);

                .session-tool-block {
                  display: flex;
                  flex-direction: column;
                  gap: 4px;

                  .session-tool-label {
                    color: var(--color-text-soft);
                    font-size: var(--font-size-xs);
                  }

                  .session-code-block {
                    max-height: 280px;
                    overflow: auto;
                    margin: 0;
                    padding: 10px 12px;
                    border: 1px solid var(--color-line);
                    border-radius: 6px;
                    background: var(--color-panel);
                    color: var(--color-text);
                    font-family:
                      ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
                    font-size: var(--font-size-sm);
                    line-height: 1.55;
                    white-space: pre-wrap;
                    overflow-wrap: anywhere;
                  }
                }
              }
            }
          }

          .session-info-card {
            display: flex;
            flex-direction: column;
            gap: 6px;
            padding: 12px 14px;
            border: 1px solid var(--color-line);
            border-radius: 8px;
            background: var(--color-panel-soft);

            .session-info-head {
              display: flex;
              align-items: center;
              justify-content: space-between;
              gap: 8px;
            }

            .session-info-label {
              color: var(--color-text-soft);
              font-size: var(--font-size-xs);
            }

            .session-info-text {
              margin: 0;
              color: var(--color-text);
              font-size: var(--font-size-sm);
              line-height: 1.6;
              overflow-wrap: anywhere;

              &.session-info-mono {
                font-family:
                  ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
                font-size: var(--font-size-xs);
                color: var(--color-text-muted);
              }
            }

            .session-path-link {
              padding: 0;
              border: 0;
              background: transparent;
              color: var(--color-primary);
              cursor: pointer;
              font-family:
                ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
              font-size: var(--font-size-sm);
              line-height: 1.5;
              text-align: left;
              overflow-wrap: anywhere;

              &:hover {
                text-decoration: underline;
              }
            }
          }

          .session-meta-grid {
            display: grid;
            grid-template-columns: repeat(2, minmax(0, 1fr));
            gap: 10px 14px;
            margin: 0;
            padding: 12px 14px;
            border: 1px solid var(--color-line);
            border-radius: 8px;
            background: var(--color-panel-soft);

            .session-meta-cell {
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

          .session-section-copy {
            display: inline-flex;
            flex: none;
            align-items: center;
            gap: 4px;
            height: 28px;
            padding: 0 8px;
            border: 1px solid var(--color-line);
            border-radius: 6px;
            background: var(--color-panel);
            color: var(--color-text-muted);
            cursor: pointer;
            font-size: var(--font-size-xs);

            &:hover {
              border-color: var(--color-primary);
              color: var(--color-primary);
            }
          }
        }

        .session-drawer-state {
          display: flex;
          min-height: 180px;
          flex-direction: column;
          align-items: center;
          justify-content: center;
          gap: 10px;
          padding: 24px;
          color: var(--color-text-muted);
          font-size: var(--font-size-base);
          text-align: center;
        }
      }

      .session-message-nav {
        position: absolute;
        top: 12px;
        right: 10px;
        bottom: 12px;
        z-index: 4;
        width: 34px;
        border: 1px solid var(--color-line);
        border-radius: 999px;
        background: var(--color-panel-soft);
        cursor: pointer;
        user-select: none;

        &::before {
          content: "";
          position: absolute;
          top: 8px;
          right: 15px;
          bottom: 8px;
          width: 2px;
          border-radius: 999px;
          background: var(--color-line-strong);
        }

        .session-message-nav-thumb {
          position: absolute;
          right: 11px;
          z-index: 1;
          width: 10px;
          min-height: 24px;
          border: 1px solid var(--color-panel);
          border-radius: 999px;
          background: color-mix(in srgb, var(--color-primary) 35%, transparent);
          cursor: grab;

          &:active {
            cursor: grabbing;
          }
        }

        .session-message-nav-item {
          position: absolute;
          right: 9px;
          z-index: 2;
          display: grid;
          width: 14px;
          height: 14px;
          place-items: center;
          padding: 0;
          border: 1px solid var(--color-panel);
          border-radius: 50%;
          background: var(--color-panel);
          color: var(--color-text-muted);
          cursor: pointer;
          transform: translateY(-50%);

          &:hover {
            color: var(--color-primary);
          }

          &.is-user {
            background: var(--color-primary-soft);
            color: var(--color-primary);
          }

          &.is-tool {
            background: var(--color-warning-soft);
            color: var(--color-warning);
          }

          &.is-active {
            border-color: var(--color-primary);
            box-shadow: 0 0 0 2px rgba(37, 99, 235, 0.2);
          }
        }
      }
    }

    .session-drawer-footer {
      display: flex;
      flex: none;
      align-items: center;
      justify-content: space-between;
      gap: 10px;
      padding: 12px 18px;
      border-top: 1px solid var(--color-line);
      background: var(--color-panel);

      .session-drawer-footer-left,
      .session-drawer-footer-right {
        display: flex;
        align-items: center;
        gap: 8px;
      }
    }

    .session-drawer-btn {
      display: inline-flex;
      flex: none;
      align-items: center;
      justify-content: center;
      gap: 6px;
      height: 34px;
      padding: 0 12px;
      border: 1px solid var(--color-line);
      border-radius: 7px;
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

      &:disabled {
        cursor: not-allowed;
        opacity: 0.5;
      }
    }
  }
}
</style>
