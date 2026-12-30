<template>
  <section
    ref="panelElement"
    v-if="ready && layoutReady"
    class="quick-switch-panel"
    :style="centerLayoutStyle"
    :class="{
      'quick-switch-panel-expanded': expanded,
      'quick-switch-panel-dragging': drag.active
    }"
    @pointerenter="enterPanel"
    @pointerleave="leavePanel"
    @pointermove="handlePointerMove"
    @focusin="enterPanel"
    @focusout="handleFocusOut"
    @keydown.esc="closeDesktopChat"
    @dragstart.prevent
  >
    <template
      v-if="expanded && !desktopChatVisible && !(drag.active && drag.moved)"
    >
      <svg
        v-if="orbitLayout === 'radial'"
        class="quick-switch-connections"
        viewBox="0 0 560 560"
        aria-hidden="true"
      >
        <line
          v-for="tool in orbitTools"
          :key="tool.id"
          :x1="centerPosition.x"
          :y1="centerPosition.y"
          :x2="tool.x"
          :y2="tool.y"
        />
      </svg>
      <div
        v-if="orbitLayout === 'radial'"
        class="quick-switch-orbit-ring"
        aria-hidden="true"
      ></div>
      <nav
        class="quick-switch-tools"
        :class="{ 'quick-switch-tools-adaptive': toolTray }"
        :style="
          toolTray && {
            '--tray-left': `${toolTray.x}px`,
            '--tray-top': `${toolTray.y}px`,
            '--tray-width': `${toolTray.width}px`,
            '--tray-height': `${toolTray.height}px`
          }
        "
        aria-label="悬浮工具"
      >
        <button
          v-for="tool in orbitTools"
          :key="tool.id"
          class="quick-switch-tool"
          :class="`quick-switch-tool-${tool.theme}`"
          :style="{
            '--tool-left': `${tool.x}px`,
            '--tool-top': `${tool.y}px`,
            '--tool-order': tool.order
          }"
          type="button"
          :title="tool.summary"
          @click="openToolWindow(tool.id)"
        >
          <span class="quick-switch-tool-icon">
            <img
              v-if="tool.iconUrl"
              :src="tool.iconUrl"
              alt=""
              width="24"
              height="24"
            />
            <component v-else :is="tool.icon" :size="24" :stroke-width="1.7" />
          </span>
          <span class="quick-switch-tool-name">{{ tool.label }}</span>
        </button>
      </nav>
    </template>

    <article
      class="quick-switch-center"
      :class="{ 'quick-switch-center-pet': desktopPet }"
      @pointerdown="startDrag"
      @click="handleMainClick"
      @contextmenu.prevent="openAssistant"
    >
      <button
        v-if="desktopPet"
        class="quick-switch-pet-button"
        :class="{
          'quick-switch-pet-mirrored': shouldMirrorPet
        }"
        type="button"
        :aria-label="`${desktopPet.name} · 点击打开主界面，拖动移动悬浮窗`"
        @pointermove="updatePetPointer"
        @pointerleave="resetPetPointer"
      >
        <DesktopPet
          ref="desktopPetRef"
          :pet="desktopPet"
          :dragging="drag.active"
          :drag-velocity="{ x: drag.vx, y: drag.vy }"
          :pointer-offset="petPointerOffset"
          :trigger="petTrigger"
          :action="petAction"
          :paused="!windowVisible"
        />
      </button>
      <template v-else>
        <div class="quick-switch-card">
          <button
            class="quick-switch-main"
            type="button"
            :title="
              activeCli
                ? `${activeCli.name} · ${activeName} · ${activeModel}`
                : 'Monkey Thief'
            "
            aria-label="点击打开主界面，拖动移动悬浮窗"
          >
            <span class="quick-switch-head">
              <span class="quick-switch-avatar">
                <AiIcon
                  v-if="activeCli"
                  :name="activeCli.id"
                  :alt="activeCli.name"
                  class-name="quick-switch-cli-icon"
                />
                <img
                  v-else
                  class="quick-switch-logo"
                  :src="logoUrl"
                  alt="Monkey Thief"
                />
              </span>
              <span class="quick-switch-name">{{
                activeCli?.name || "Monkey Thief"
              }}</span>
            </span>
            <span
              class="quick-switch-metrics"
              :aria-label="usageError || '今日用量'"
              aria-live="polite"
            >
              <span class="quick-switch-metric-row">
                <span class="quick-switch-metric-label">Token</span>
                <span class="quick-switch-metric-value">{{
                  usageSummary?.actualTokens != null ? tokenCount.compact : "—"
                }}</span>
              </span>
              <span class="quick-switch-metric-row">
                <span class="quick-switch-metric-label">费用</span>
                <span class="quick-switch-metric-value">{{
                  usageSummary ? formatCost(usageSummary.totalCostUsd) : "—"
                }}</span>
              </span>
            </span>
          </button>
          <nav
            v-if="centerPages.length > 1"
            class="quick-switch-pages"
            aria-label="中心节点内容"
            @pointerdown.stop
            @click.stop
          >
            <button
              v-for="page in centerPages"
              :key="page.id"
              class="quick-switch-page"
              :class="{ 'quick-switch-page-active': selectedPage === page.id }"
              type="button"
              :aria-label="page.name"
              :aria-pressed="selectedPage === page.id"
              @click="selectCenterPage(page.id, $event)"
            ></button>
          </nav>
          <button
            v-if="pluginUnreadCount"
            class="quick-switch-unread-badge"
            :class="{
              'quick-switch-unread-badge-left': screenEdge === 'left',
              'quick-switch-unread-badge-right': screenEdge === 'right'
            }"
            type="button"
            :title="`插件有 ${pluginUnreadCount} 条未读消息`"
            @pointerdown.stop
            @click.stop="openUnreadPlugin"
          >
            {{ displayUnreadCount }}
          </button>
        </div>
      </template>
      <button
        v-if="desktopPet && pluginUnreadCount"
        class="quick-switch-unread-badge"
        :class="{
          'quick-switch-unread-badge-left': screenEdge === 'left',
          'quick-switch-unread-badge-right': screenEdge === 'right'
        }"
        type="button"
        :title="`插件有 ${pluginUnreadCount} 条未读消息`"
        @pointerdown.stop
        @click.stop="openUnreadPlugin"
      >
        {{ displayUnreadCount }}
      </button>
    </article>
    <aside
      v-if="expanded && desktopChatVisible"
      class="quick-switch-chat"
      :style="desktopChatLayout.style"
      :data-side="desktopChatLayout.side"
      aria-label="桌宠对话"
      @pointerenter="pauseDesktopReply"
      @pointerleave="resumeDesktopReply"
      @focusin="pauseDesktopReply"
      @focusout="resumeDesktopReply"
      @pointerdown.stop
      @click.stop
    >
      <div
        class="quick-switch-speech"
        :class="{
          'quick-switch-speech-thinking': desktopThinking
        }"
        :aria-label="desktopThinking ? '桌宠正在思考' : '桌宠说话'"
        aria-live="polite"
      >
        <span v-if="desktopThinking" class="quick-switch-thought">
          {{ desktopThoughtLabel }}
          <span class="quick-switch-thinking-dots" aria-hidden="true">
            <i class="quick-switch-thinking-dot"></i>
            <i class="quick-switch-thinking-dot"></i>
            <i class="quick-switch-thinking-dot"></i>
          </span>
        </span>
        <MarkdownContent
          v-if="desktopReply"
          ref="desktopReplyElement"
          class="quick-switch-speech-text"
          :class="{ 'quick-switch-speech-text-streaming': desktopBusy }"
          :text="desktopReply"
        />
        <AssistantChoices
          v-if="desktopTask.status === 'completed'"
          :tools="desktopTask.tools"
          :disabled="desktopChoiceSending"
          @choose="chooseDesktopOption"
        />
        <span
          v-if="desktopChatError"
          class="quick-switch-speech-error-text"
          role="alert"
        >
          {{ desktopChatError }}
        </span>
        <div class="quick-switch-speech-actions">
          <button
            v-if="desktopBusy"
            class="quick-switch-speech-button"
            type="button"
            aria-label="停止回复"
            title="停止回复"
            :disabled="!desktopRunId || desktopTask.status === 'cancelling'"
            @click="stopDesktopChat"
          >
            <Square :size="11" />
          </button>
          <button
            v-if="
              !desktopBusy &&
              desktopTask.operation === 'quick-note' &&
              desktopTask.noteId
            "
            class="quick-switch-speech-button quick-switch-speech-link"
            type="button"
            @click="
              quickNotesApi
                .invoke('open', { id: desktopTask.noteId })
                .catch((error) =>
                  createMessage.error(error.message || String(error))
                )
            "
          >
            查看便签
          </button>
          <button
            class="quick-switch-speech-button"
            type="button"
            aria-label="关闭桌宠对话"
            title="收起气泡"
            @click="closeDesktopChat"
          >
            <X :size="13" />
          </button>
        </div>
      </div>
    </aside>
  </section>
</template>

<script setup>
import {
  computed,
  nextTick,
  onBeforeUnmount,
  onMounted,
  reactive,
  ref,
  watch
} from "vue"
import { Square, X } from "lucide-vue-next"
import { appApi, assistantApi, pluginApi, usageApi } from "@/api"
import { quickNotesApi } from "@/api/modules/quick-notes"
import AiIcon from "@/components/AiIcon.vue"
import DesktopPet from "@/components/DesktopPet.vue"
import MarkdownContent from "@/components/MarkdownContent.vue"
import AssistantChoices from "@/features/assistant/components/AssistantChoices.vue"
import {
  getDesktopPet,
  refreshCustomDesktopPets
} from "@/constants/desktop-pets"
import logoUrl from "@/assets/ai-manager-logo.png?url"
import { getToolItems } from "@/features/tools/constant"
import { formatTokenCountParts } from "@/utils/formatters"
import { createMessage } from "@/utils/message"

const props = defineProps({
  state: { type: Object, required: true },
  ready: { type: Boolean, default: true }
})
const expanded = ref(false)
const panelElement = ref(null)
const desktopPetRef = ref(null)
const layoutReady = ref(false)
const windowVisible = ref(false)
const screenEdge = ref("")
const hovered = ref(false)
const selectedPage = ref("home")
const usageSummary = ref(null)
const usageError = ref("")
const pluginBadges = ref([])
const pluginUnreadCount = computed(() =>
  pluginBadges.value.reduce((total, p) => total + p.count, 0)
)
let unsubscribePluginBadges = null
const assistantState = ref({})
const noteState = ref({})
const desktopTask = computed(() =>
  noteState.value.runId === desktopRunId.value
    ? noteState.value
    : assistantState.value
)
let unsubscribeAssistant
let unsubscribeNotes
let noteStateVersion = 0
const assistantEnabled = computed(
  () => props.state.appSettings?.agents?.assistant?.enabled !== false
)
const desktopReplyElement = ref(null)
const desktopRunId = ref("")
const desktopReply = ref("")
const desktopChatError = ref("")
const desktopChoiceSending = ref(false)
const chatWaiting = ref(false)
let desktopReplyTimer = null
let assistantStateVersion = 0
const desktopSeenRuns = new Set()
let desktopReplyPaused = false
let desktopTimerVersion = 0
const desktopBusy = computed(() => chatWaiting.value)
const desktopHasChoices = computed(
  () =>
    desktopTask.value.status === "completed" &&
    desktopTask.value.tools?.some(
      (tool) => tool.name === "ask_user_choice" && tool.output?.options?.length
    )
)
const desktopThinking = computed(
  () => desktopBusy.value && !desktopReply.value && !desktopChatError.value
)
const desktopThoughtLabel = computed(
  () =>
    ({
      working: "正在处理",
      cancelling: "正在停止"
    })[desktopTask.value.status] || "思考中"
)
const desktopChatVisible = computed(() =>
  Boolean(
    desktopPet.value &&
    assistantEnabled.value &&
    (desktopReply.value || desktopChatError.value || desktopBusy.value)
  )
)
// 对话窗口独立保留，主面板切换工具时仍能继续交流。
function openAssistant() {
  appApi.openToolWindow({ toolId: "assistant" }).catch((error) => {
    createMessage.error(error.message || String(error))
  })
}

// 侧边气泡抬到头部斜上方；顶部空间不足时留在屏幕内，尾巴仍指向头部。
const desktopChatLayout = computed(() => {
  const { x, y } = centerPosition.value
  // 气泡宽度按内容收缩，最大宽度受桌宠所在一侧的可用空间限制。
  let width = 440
  let left = Math.max(12, Math.min(548 - width, x - width / 2))
  let top
  let bottom
  let height = 280
  let side
  if (548 - x - 68 >= 320) {
    width = Math.min(width, 548 - x - 68)
    side = "right"
    left = x + 68
  } else if (x - 68 - 12 >= 320) {
    width = Math.min(width, x - 68 - 12)
    side = "left"
    left = x - 68 - width
  } else if (y >= 280) {
    side = "top"
    height = Math.min(height, y - 80)
    bottom = 560 - y + 68
  } else {
    side = "bottom"
    height = Math.min(height, 480 - y)
    top = y + 68
  }
  if (side === "left" || side === "right") {
    if (y >= 104) {
      bottom = 560 - y + 32
      height = Math.min(height, y - 44)
    } else top = 12
  }
  return {
    side,
    style: {
      left: `${left}px`,
      top: top === undefined ? undefined : `${top}px`,
      bottom: bottom === undefined ? undefined : `${bottom}px`,
      width: `${width}px`,
      maxHeight: `${height}px`,
      "--chat-height": `${height}px`,
      "--speech-tail-y":
        y >= 104 ? "calc(100% - 14px)" : `${Math.max(18, y - 40)}px`
    }
  }
})

let desktopReplyPointer = false
let desktopReplyFocused = false
function pauseDesktopReply(event) {
  if (event?.type === "focusin") desktopReplyFocused = true
  else desktopReplyPointer = true
  desktopReplyPaused = true
  desktopTimerVersion += 1
  clearTimeout(desktopReplyTimer)
  desktopReplyTimer = null
}

function resumeDesktopReply(event) {
  if (
    event?.type === "focusout" &&
    event.currentTarget?.contains(event.relatedTarget)
  )
    return
  if (event?.type === "focusout") desktopReplyFocused = false
  else desktopReplyPointer = false
  desktopReplyPaused = desktopReplyPointer || desktopReplyFocused
  if (!desktopReplyPaused && !desktopBusy.value && desktopChatVisible.value)
    startDesktopReplyTimer()
}

// 计时只收起气泡；移出后重新计满十秒，过期回调不能清除新回复。
function startDesktopReplyTimer(delay = 10000) {
  const version = ++desktopTimerVersion
  clearTimeout(desktopReplyTimer)
  // 有待用户决定的选项时保留气泡，直到选择或手动关闭。
  if (desktopReplyPaused || desktopHasChoices.value) return
  const runId = desktopRunId.value
  desktopReplyTimer = window.setTimeout(() => {
    if (
      disposed ||
      version !== desktopTimerVersion ||
      desktopRunId.value !== runId
    )
      return
    desktopReplyTimer = null
    desktopReply.value = ""
    desktopChatError.value = ""
    desktopRunId.value = ""
    if (!hovered.value) setExpanded(false)
  }, delay)
}

function closeDesktopChat() {
  clearTimeout(hoverTimer)
  hoverTimer = null
  clearTimeout(desktopReplyTimer)
  desktopReplyTimer = null
  desktopTimerVersion += 1
  desktopReplyPaused = false
  desktopReplyPointer = false
  desktopReplyFocused = false
  desktopReply.value = ""
  desktopChatError.value = ""
  desktopRunId.value = ""
  chatWaiting.value = false
  setExpanded(false)
}

function applyDesktopTask(snapshot) {
  desktopRunId.value = snapshot.runId
  desktopSeenRuns.add(snapshot.runId)
  desktopReply.value = snapshot.text || ""
  const waiting = ["thinking", "working", "replying", "cancelling"].includes(
    snapshot.status
  )
  // 只在本轮结束时计时，配置同步等重复快照不会延长回复展示。
  const finished = chatWaiting.value && !waiting
  chatWaiting.value = waiting
  if (!finished) return
  desktopChatError.value =
    snapshot.error || (snapshot.status === "cancelled" ? "已停止回复" : "")
  startDesktopReplyTimer(
    snapshot.finishedAt
      ? Math.max(0, snapshot.finishedAt + 10000 - Date.now())
      : 10000
  )
}

function applyAssistantState(snapshot) {
  assistantState.value = snapshot
  applyDesktopReply(snapshot)
}

async function chooseDesktopOption(option) {
  if (
    desktopChoiceSending.value ||
    desktopBusy.value ||
    !desktopHasChoices.value
  )
    return
  desktopChoiceSending.value = true
  try {
    const snapshot = await assistantApi.desktopSend(option)
    if (assistantState.value.runId !== snapshot.runId)
      applyAssistantState(snapshot)
  } catch (error) {
    desktopChatError.value = error.message || String(error)
  } finally {
    desktopChoiceSending.value = false
  }
}

function applyNoteState(snapshot) {
  if (!snapshot?.runId) return
  noteState.value = snapshot
  applyDesktopReply(snapshot)
}

// 速记与聊天共用桌宠气泡，旧任务的重复快照不抢占当前回复。
function applyDesktopReply(snapshot) {
  const current = desktopRunId.value && snapshot.runId === desktopRunId.value
  const fresh =
    snapshot.surface === "desktop" &&
    snapshot.replyAtPet &&
    !desktopSeenRuns.has(snapshot.runId) &&
    windowVisible.value &&
    (["thinking", "working", "replying", "cancelling"].includes(
      snapshot.status
    ) ||
      snapshot.finishedAt > Date.now() - 10000)
  if (!assistantEnabled.value || !desktopPet.value || (!current && !fresh))
    return
  if (!current) {
    clearTimeout(desktopReplyTimer)
    desktopReplyTimer = null
    desktopTimerVersion += 1
    desktopReply.value = ""
    desktopChatError.value = ""
    chatWaiting.value = true
  }
  applyDesktopTask(snapshot)
  if (desktopChatVisible.value) setExpanded(true)
}

async function stopDesktopChat() {
  if (!desktopRunId.value) return
  try {
    if (desktopTask.value.operation === "quick-note")
      await quickNotesApi.invoke("capture-cancel", {
        requestId: desktopTask.value.requestId
      })
    else await assistantApi.cancel(desktopRunId.value)
  } catch (error) {
    desktopChatError.value = error.message || String(error)
  }
}

// 统一使用后端快照，避免主窗口和悬浮窗各自累加产生偏差。
function applyPluginBadges(payload) {
  pluginBadges.value = Array.isArray(payload)
    ? payload.filter((p) => p.count > 0)
    : []
}

// 点击徽标打开对应插件。
function openUnreadPlugin() {
  appApi
    .showMainPanel({ toolId: pluginBadges.value[0]?.pluginId })
    .catch((error) => {
      createMessage.error(error.message || String(error))
    })
}

const displayUnreadCount = computed(() =>
  pluginUnreadCount.value > 99 ? "99+" : pluginUnreadCount.value
)
const desktopPet = computed(() =>
  props.state.appSettings?.desktop?.enabled
    ? getDesktopPet(props.state.appSettings.desktop.petId)
    : null
)
const cliTargets = computed(() =>
  (props.state.cliTargets || []).filter(
    (cli) => props.state.runtimeConfigSchemas?.[cli.id]?.enabled
  )
)
const centerPages = computed(() => [
  { id: "home", name: "Monkey Thief" },
  ...cliTargets.value
])
const activeCli = computed(
  () => cliTargets.value.find((cli) => cli.id === selectedPage.value) || null
)
const activeProfile = computed(() =>
  (props.state.runtimeProfiles || []).find(
    (profile) => profile.cli === activeCli.value?.id
  )
)
const activeProvider = computed(() =>
  (props.state.serviceProviders?.providers || []).find(
    (provider) => provider.id === activeProfile.value?.providerId
  )
)
const activeAccount = computed(() => {
  if (activeCli.value?.id !== "codex") return null
  return (props.state.codexAccounts || []).find((account) => account.active)
})
const activeName = computed(() => {
  if (!activeCli.value) return "你的桌面工具中心"
  return (
    activeAccount.value?.email ||
    activeAccount.value?.accountId ||
    activeProvider.value?.name ||
    "未启用 Provider"
  )
})
const activeModel = computed(() => {
  const providerModel =
    activeProvider.value?.runtimeConfig?.mainModel ||
    (props.state.runtimeModels || []).find(
      (model) => model.providerId === activeProvider.value?.id
    )?.name
  return (
    activeProfile.value?.model ||
    providerModel ||
    (activeAccount.value ? "官方账号" : "未选择模型")
  )
})
const visibleTools = computed(() =>
  getToolItems(props.state).filter(
    (tool) =>
      props.state.appSettings?.system?.quickSwitchTools?.[tool.id] !== false
  )
)
const centerPosition = ref({ x: 64, y: 64 })
// 宿主只产出语义触发器，由各桌宠在 pet.json 中自行映射到具体动作。
const activePetContext = computed(() =>
  ["thinking", "working", "replying", "cancelling"].includes(
    noteState.value.status
  )
    ? noteState.value
    : assistantState.value
)
const petAction = computed(() => {
  if (!desktopPet.value || drag.active) return ""
  const explicit = activePetContext.value.petAction || ""
  return desktopPet.value.animations.some(
    (animation) => animation.id === explicit
  )
    ? explicit
    : ""
})
const petTrigger = computed(() => {
  if (!desktopPet.value || drag.active || petAction.value) return ""
  const status = activePetContext.value.status
  if (status === "thinking") return "ai_think"
  if (status === "replying") return "ai_reply"
  if (status === "working") return "ai_work"
  if (hovered.value) return "hover"
  if (screenEdge.value === "left" || screenEdge.value === "right") {
    return "edge_peek"
  }
  return ""
})
// 仅在贴右边且当前动作确实是 edge_peek（非拖拽、非眩晕/彩蛋/照料）时镜像。
const shouldMirrorPet = computed(() => {
  if (
    screenEdge.value !== "right" ||
    drag.active ||
    !desktopPet.value ||
    petTrigger.value !== "edge_peek"
  ) {
    return false
  }
  const declaredPeek = desktopPet.value.triggers?.edge_peek
  const peekAction =
    declaredPeek &&
    desktopPet.value.animations?.some((item) => item.id === declaredPeek)
      ? declaredPeek
      : desktopPet.value.animations?.some((item) => item.id === "peek")
        ? "peek"
        : ""
  if (!peekAction) return false
  return desktopPetRef.value?.currentActionId === peekAction
})
const centerLayoutStyle = computed(() => ({
  "--center-x": `${centerPosition.value.x}px`,
  "--center-y": `${centerPosition.value.y}px`,
  // 左右贴边时靠近边缘 20px，上下贴边保持原位。
  "--pet-offset-x": `${desktopPet.value ? (screenEdge.value === "left" ? -20 : screenEdge.value === "right" ? 20 : 0) : 0}px`
}))
// 边缘空间不足时改用可用网格，工具不再强行围绕中心节点。
const orbitLayout = computed(() => {
  const { x, y } = centerPosition.value
  return x >= 200 && x <= 360 && y >= 200 && y <= 360 ? "radial" : "adaptive"
})
const toolTray = computed(() => {
  if (orbitLayout.value === "radial" || !visibleTools.value.length) return null
  const { x, y } = centerPosition.value
  // 工具集中在空间较大的一侧，保持等距排列和固定阅读顺序。
  const regions = [
    {
      side: "right",
      x: x + 68,
      y: 12,
      width: 480 - x,
      height: 536,
      columns: 3
    },
    { side: "left", x: 12, y: 12, width: x - 80, height: 536, columns: 3 },
    {
      side: "bottom",
      x: 12,
      y: y + 68,
      width: 536,
      height: 480 - y,
      columns: 4
    },
    { side: "top", x: 12, y: 12, width: 536, height: y - 80, columns: 4 }
  ]
  const candidates = regions
    .map((region) => {
      const columns = Math.min(
        visibleTools.value.length,
        region.columns,
        Math.floor((region.width - 10) / 94)
      )
      const rows =
        columns > 0 ? Math.ceil(visibleTools.value.length / columns) : 0
      return {
        ...region,
        columns,
        trayWidth: columns * 94 + 10,
        trayHeight: rows * 80 + 10
      }
    })
    .filter(
      (region) => region.columns > 0 && region.trayHeight <= region.height
    )
  const region = candidates.sort(
    (a, b) => b.width * b.height - a.width * a.height
  )[0]
  const width = region.trayWidth
  const height = region.trayHeight
  let left = Math.max(12, Math.min(548 - width, x - width / 2))
  let top = Math.max(12, Math.min(548 - height, y - height / 2))
  if (region.side === "left") left = x - 68 - width
  if (region.side === "right") left = x + 68
  if (region.side === "top") top = y - 68 - height
  if (region.side === "bottom") top = y + 68
  return { x: left, y: top, width, height, columns: region.columns }
})
const orbitTools = computed(() => {
  const tools = visibleTools.value
  if (!tools.length) return []
  if (orbitLayout.value === "radial") {
    return tools.map((tool, index) => {
      const angle = -Math.PI / 2 + (index * Math.PI * 2) / tools.length
      return {
        ...tool,
        x: Math.min(
          515,
          Math.max(45, centerPosition.value.x + Math.cos(angle) * 205)
        ),
        y: Math.min(
          519,
          Math.max(41, centerPosition.value.y + Math.sin(angle) * 205)
        ),
        order: index
      }
    })
  }

  const tray = toolTray.value
  return tools.map((tool, index) => {
    const row = Math.floor(index / tray.columns)
    const rowCount = Math.min(tray.columns, tools.length - row * tray.columns)
    return {
      ...tool,
      x:
        tray.x +
        52 +
        (index % tray.columns) * 94 +
        (tray.columns - rowCount) * 47,
      y: tray.y + 45 + row * 80,
      order: index
    }
  })
})
const tokenCount = computed(() =>
  formatTokenCountParts(usageSummary.value?.actualTokens)
)
let hoverTimer = null
let resizing = false
let wantedExpanded = false
let disposed = false
let usageSequence = 0
let usageKey = ""
let moveRequest = Promise.resolve()
let unsubscribeVisibility = null
let visibilitySequence = 0
// 拖动期间锁住悬浮样式，避免移动时误触发工具效果。
const drag = reactive({
  active: false,
  moved: false,
  x: 0,
  y: 0,
  vx: 0,
  vy: 0,
  distance: 0
})
const petPointerOffset = reactive({ x: 0, y: 0 })

function updatePetPointer(event) {
  const rect = event.currentTarget?.getBoundingClientRect?.()
  if (!rect || !rect.width || !rect.height) return
  petPointerOffset.x = Math.max(
    -1,
    Math.min(1, ((event.clientX - rect.left) / rect.width) * 2 - 1)
  )
  petPointerOffset.y = Math.max(
    -1,
    Math.min(1, ((event.clientY - rect.top) / rect.height) * 2 - 1)
  )
}

function resetPetPointer() {
  petPointerOffset.x = 0
  petPointerOffset.y = 0
}

function formatCost(value) {
  if (value == null) return "—"
  const cost = Number(value || 0)
  return `$${cost === 0 ? "0" : cost.toFixed(cost >= 1 ? 2 : 4)}`
}

// 原生窗口按中心扩缩；串行处理，避免快速进出时旧请求覆盖新状态。
async function setExpanded(value) {
  wantedExpanded =
    value && (visibleTools.value.length > 0 || desktopChatVisible.value)
  if (!windowVisible.value || drag.active || resizing || disposed) return
  resizing = true
  try {
    // 先完成拖动，避免迟到的坐标覆盖展开或收起后的中心位置。
    await moveRequest
    while (
      !disposed &&
      windowVisible.value &&
      !drag.active &&
      wantedExpanded !== expanded.value
    ) {
      const next = wantedExpanded
      const sequence = visibilitySequence
      const layout = await appApi.setQuickSwitchCollapsed({ collapsed: !next })
      if (!disposed && sequence === visibilitySequence) {
        expanded.value =
          typeof layout?.collapsed === "boolean" ? !layout.collapsed : next
        if (expanded.value !== next) wantedExpanded = expanded.value
        const fallback = expanded.value ? 280 : 64
        const centerX = Number(layout?.centerX)
        const centerY = Number(layout?.centerY)
        centerPosition.value = {
          x: Number.isFinite(centerX) ? centerX : fallback,
          y: Number.isFinite(centerY) ? centerY : fallback
        }
        screenEdge.value = layout?.edge || ""
      }
    }
  } catch (error) {
    wantedExpanded = expanded.value
    createMessage.error(error.message || String(error))
  } finally {
    resizing = false
  }
}

function selectCenterPage(pageId, event) {
  selectedPage.value = pageId
  // 切换分页后释放按钮焦点，避免焦点滞留导致浮窗一直维持悬浮展开态。
  event?.currentTarget?.blur?.()
}

function isInteractiveTarget(target) {
  return Boolean(
    target?.closest?.(
      ".quick-switch-center, .quick-switch-tools, .quick-switch-chat"
    )
  )
}

function isPointInsideCenter(clientX, clientY) {
  const centerEl = panelElement.value?.querySelector?.(".quick-switch-center")
  if (!centerEl) return false
  const bounds = centerEl.getBoundingClientRect()
  return (
    clientX >= bounds.left &&
    clientX < bounds.right &&
    clientY >= bounds.top &&
    clientY < bounds.bottom
  )
}

function enterPanel(event) {
  if (!windowVisible.value) return
  if (event?.type === "pointerenter" && !isInteractiveTarget(event.target)) {
    return
  }
  hovered.value = true
  clearTimeout(hoverTimer)
  if (drag.active) return
  hoverTimer = setTimeout(() => {
    hoverTimer = null
    setExpanded(true)
  }, 100)
}

// 仅在指针位于卡片/工具/对话气泡上时触发悬浮，避免鼠标划过透明窗口空白区就展开。
function handlePointerMove(event) {
  if (drag.active || resizing) return
  if (!isInteractiveTarget(event.target)) {
    if (hovered.value) leavePanel()
    return
  }
  if (!hovered.value || (!expanded.value && hoverTimer === null)) enterPanel()
}

function leavePanel() {
  hovered.value = false
  clearTimeout(hoverTimer)
  hoverTimer = null
  // 短延迟收起：兼顾鼠标移向周边工具，避免离开后工具久不消失。
  if (windowVisible.value && !drag.active && !desktopChatVisible.value)
    hoverTimer = setTimeout(() => {
      hoverTimer = null
      setExpanded(false)
    }, 100)
}

function handleWindowBlur() {
  if (!windowVisible.value || drag.active || desktopChatVisible.value) return
  hovered.value = false
  clearTimeout(hoverTimer)
  hoverTimer = null
  setExpanded(false)
}

function handleFocusOut(event) {
  if (!event.currentTarget.contains(event.relatedTarget)) leavePanel()
}

async function openToolWindow(toolId) {
  try {
    setExpanded(false)
    await appApi.openToolWindow({ toolId })
  } catch (error) {
    createMessage.error(error?.message || String(error))
  }
}

async function showMainPanel() {
  try {
    await appApi.showMainPanel()
  } catch (error) {
    createMessage.error(error.message || String(error))
  }
}

let lastDragMoveAt = 0
let dragDecayRaf = 0
let pendingDragX = 0
let pendingDragY = 0
let moveInFlight = false

function stopDragDecay() {
  if (dragDecayRaf) {
    window.cancelAnimationFrame(dragDecayRaf)
    dragDecayRaf = 0
  }
}

// 合并同一时间片内的高频 pointermove 位移，确保最多只有一个移动 IPC 在途，消除拖拽排队延迟。
function flushMoveDrag() {
  if (disposed || moveInFlight || (!pendingDragX && !pendingDragY)) return
  const x = pendingDragX
  const y = pendingDragY
  pendingDragX = 0
  pendingDragY = 0
  const sequence = visibilitySequence
  moveInFlight = true
  moveRequest = appApi
    .moveQuickSwitchBy({ x, y })
    .then((layout) => {
      if (
        !disposed &&
        sequence === visibilitySequence &&
        Number.isFinite(layout?.centerX) &&
        Number.isFinite(layout?.centerY)
      ) {
        centerPosition.value = { x: layout.centerX, y: layout.centerY }
        screenEdge.value = layout.edge || ""
      }
    })
    .catch((error) => createMessage.error(error.message || String(error)))
    .finally(() => {
      moveInFlight = false
      if (
        !disposed &&
        sequence === visibilitySequence &&
        (pendingDragX || pendingDragY)
      ) {
        flushMoveDrag()
      }
    })
}

function scheduleMoveFlush() {
  if (moveInFlight || (!pendingDragX && !pendingDragY)) return
  flushMoveDrag()
}

// 拖拽时若指针停住超过 60ms，将水平/垂直速度平滑衰减回 0，避免桌宠歪着不动。
function tickDragDecay() {
  if (!drag.active || disposed) {
    dragDecayRaf = 0
    return
  }
  if (performance.now() - lastDragMoveAt > 60) {
    drag.vx *= 0.78
    drag.vy *= 0.78
    if (Math.abs(drag.vx) < 0.15) drag.vx = 0
    if (Math.abs(drag.vy) < 0.15) drag.vy = 0
  }
  dragDecayRaf = window.requestAnimationFrame(tickDragDecay)
}

function handleMainClick(event) {
  if (!drag.moved || event.detail === 0) {
    // 拖拽手势在父节点捕获指针，点击会直接落到 article 上；轻戳反馈同步触发且避免重复计数。
    if (
      desktopPet.value &&
      !event.target?.closest?.(".pet-rig-renderer") &&
      !event.target?.closest?.(".pet-rive-renderer") &&
      !event.target?.closest?.(".desktop-pet-animation")
    ) {
      desktopPetRef.value?.handlePoke?.()
    }
    showMainPanel()
  }
}

function startDrag(event) {
  if (!windowVisible.value || event.button !== 0) return
  event.preventDefault()
  clearTimeout(hoverTimer)
  hoverTimer = null
  wantedExpanded = expanded.value
  drag.active = true
  drag.moved = false
  drag.distance = 0
  drag.vx = 0
  drag.vy = 0
  drag.x = event.screenX
  drag.y = event.screenY
  pendingDragX = 0
  pendingDragY = 0
  lastDragMoveAt = performance.now()
  stopDragDecay()
  dragDecayRaf = window.requestAnimationFrame(tickDragDecay)
  event.currentTarget.setPointerCapture(event.pointerId)
  window.addEventListener("pointermove", moveDrag)
  window.addEventListener("pointerup", stopDrag)
  window.addEventListener("pointercancel", stopDrag)
}

function moveDrag(event) {
  const x = event.screenX - drag.x
  const y = event.screenY - drag.y
  drag.x = event.screenX
  drag.y = event.screenY
  lastDragMoveAt = performance.now()
  drag.vx = drag.vx * 0.45 + x * 0.55
  drag.vy = drag.vy * 0.45 + y * 0.55
  drag.distance += Math.abs(x) + Math.abs(y)
  if (drag.distance > 3 && !drag.moved) {
    drag.moved = true
    clearTimeout(hoverTimer)
    hoverTimer = null
    wantedExpanded = false
  }
  if (drag.moved && (x || y)) {
    pendingDragX += x
    pendingDragY += y
    scheduleMoveFlush()
  }
}

function stopDrag(event) {
  const wasActive = drag.active
  drag.active = false
  drag.vx = 0
  drag.vy = 0
  stopDragDecay()
  window.removeEventListener("pointermove", moveDrag)
  window.removeEventListener("pointerup", stopDrag)
  window.removeEventListener("pointercancel", stopDrag)
  if (wasActive && drag.moved && !disposed) {
    if (pendingDragX || pendingDragY) flushMoveDrag()
    // 仅实际拖动过才落盘保存，避免普通点击唤出主面板时无谓抢占全局锁写盘。
    moveRequest = Promise.resolve(moveRequest)
      .then(() => {
        if (pendingDragX || pendingDragY) {
          const x = pendingDragX
          const y = pendingDragY
          pendingDragX = 0
          pendingDragY = 0
          return appApi.moveQuickSwitchBy({ x, y })
        }
      })
      .then(() => appApi.saveQuickSwitchPosition())
      .catch((error) => createMessage.error(error.message || String(error)))
  } else {
    pendingDragX = 0
    pendingDragY = 0
  }
  if (wasActive && !disposed && windowVisible.value) {
    if (drag.moved) {
      // 拖动结束保持收起态，避免刚松手立刻弹出工具栏干扰定位。
      wantedExpanded = false
      hovered.value = false
      clearTimeout(hoverTimer)
      hoverTimer = null
      if (expanded.value) setExpanded(false)
    } else {
      // 松开时按真实卡片边界判断悬浮态，防止松手落在透明区域也保持展开。
      if (Number.isFinite(event?.clientX) && Number.isFinite(event?.clientY)) {
        hovered.value = isPointInsideCenter(event.clientX, event.clientY)
      }
      hovered.value ? enterPanel() : leavePanel()
    }
  }
}

// 复用窗口时清掉上次悬浮和拖动状态，显示位置由原生窗口一次性同步。
function handleVisibilityChange(layout) {
  visibilitySequence += 1
  closeDesktopChat()
  // 先停止交互，再恢复可见性，避免拖动结束时重新安排悬浮计时。
  windowVisible.value = false
  clearTimeout(hoverTimer)
  hoverTimer = null
  hovered.value = false
  if (document.activeElement?.blur) document.activeElement.blur()
  stopDrag()
  drag.moved = false
  wantedExpanded = false
  expanded.value = false
  if (layout.visible) {
    centerPosition.value = { x: layout.centerX, y: layout.centerY }
    screenEdge.value = layout.edge || ""
    pluginApi
      .badges()
      .then(applyPluginBadges)
      .catch(() => {})
  }
  windowVisible.value = layout.visible
}

// 每五秒轮换中心内容，查看或拖动时暂停，手动切换仍保留。
function rotateCenterPage() {
  if (
    !props.ready ||
    !windowVisible.value ||
    desktopPet.value ||
    hovered.value ||
    drag.active ||
    disposed ||
    document.hidden
  )
    return
  const pages = centerPages.value
  const index = pages.findIndex((page) => page.id === selectedPage.value)
  selectedPage.value = pages[(index + 1) % pages.length].id
}

const USAGE_CACHE_TTL_MS = 30000
const usageCache = new Map()

// 主状态仅带最近 200 条记录，今日汇总复用统计接口并按 CLI 短期缓存，避免轮播频繁扫库拖慢整机。
async function loadTodayUsage(force = false) {
  if (!props.ready || !windowVisible.value || desktopPet.value || disposed)
    return
  const sequence = ++usageSequence
  const start = new Date()
  start.setHours(0, 0, 0, 0)
  const end = new Date(start)
  end.setDate(end.getDate() + 1)
  const nextKey = `service:${activeCli.value?.id || "all"}:${start.getTime()}`
  const cached = usageCache.get(nextKey)
  if (cached && !force && Date.now() - cached.at < USAGE_CACHE_TTL_MS) {
    usageKey = nextKey
    usageSummary.value = cached.summary
    usageError.value = ""
    return
  }
  if (usageKey !== nextKey) usageSummary.value = cached?.summary || null
  usageKey = nextKey
  usageError.value = ""
  try {
    // 与 Usage 页面共用查询，模式切换前后的今日用量连续显示。
    const query = {
      appType: activeCli.value?.id || "all",
      startAt: start.getTime(),
      endAt: end.getTime() - 1,
      logPageSize: 1
    }
    const result = await usageApi.getUsageStats(query)
    const summary = result.data.summary
    usageCache.set(nextKey, { summary, at: Date.now() })
    if (!disposed && sequence === usageSequence) usageSummary.value = summary
  } catch (error) {
    if (!disposed && sequence === usageSequence)
      usageError.value = `今日用量加载失败：${error.message || error}`
  }
}

watch(cliTargets, () => {
  if (!centerPages.value.some((page) => page.id === selectedPage.value))
    selectedPage.value = "home"
})
watch(visibleTools, () => {
  if (!visibleTools.value.length && !desktopChatVisible.value)
    setExpanded(false)
})
const AI_BUSY_STATUSES = new Set(["thinking", "working", "replying"])
watch(
  () => activePetContext.value?.status,
  (nextStatus, prevStatus) => {
    if (
      desktopPet.value &&
      AI_BUSY_STATUSES.has(prevStatus) &&
      !AI_BUSY_STATUSES.has(nextStatus) &&
      !["cancelling", "cancelled", "error", "failed"].includes(nextStatus)
    ) {
      desktopPetRef.value?.triggerReaction?.("ai_done", 2600)
    }
  }
)

watch([assistantEnabled, desktopPet], () => {
  if (!assistantEnabled.value || !desktopPet.value) closeDesktopChat()
})
watch(windowVisible, async (visible) => {
  if (!visible) return
  const version = assistantStateVersion
  const noteVersion = noteStateVersion
  try {
    const [snapshot, notes] = await Promise.all([
      assistantApi.getState(),
      quickNotesApi.invoke("assistant-state")
    ])
    if (!disposed && version === assistantStateVersion && windowVisible.value)
      applyAssistantState(snapshot)
    if (!disposed && noteVersion === noteStateVersion && windowVisible.value)
      applyNoteState(notes)
  } catch {
    // 预热中的窗口等待后续助手事件，不阻塞桌宠。
  }
})
watch(desktopReply, () =>
  nextTick(() => {
    if (desktopReplyElement.value)
      desktopReplyElement.value.$el.scrollTop =
        desktopReplyElement.value.$el.scrollHeight
  })
)
// 初始化同步保存的屏幕位置和贴边状态，配置和布局就绪后才显示主节点。
watch(
  () => props.ready,
  async (ready) => {
    if (!ready) {
      layoutReady.value = false
      return
    }
    try {
      if (!unsubscribeVisibility) {
        const unsubscribe = await appApi.onQuickSwitchVisibilityChanged(
          handleVisibilityChange
        )
        if (disposed) {
          unsubscribe()
          return
        }
        unsubscribeVisibility = unsubscribe
      }
      // 启动前先尝试热加载工作区外部桌宠包，确保重启后仍能找到自定义桌宠。
      await refreshCustomDesktopPets().catch(() => {})
      if (disposed || !props.ready) return
      // 配置和 DOM 就绪不代表素材已加载；提前缓存动作，避免首次显示或敬礼切换时空白。
      if (desktopPet.value) {
        if (desktopPet.value.renderer === "rive") {
          if (desktopPet.value.previewUrl) {
            await new Promise((resolve) => {
              const image = new Image()
              image.onload = resolve
              image.onerror = resolve
              image.src = desktopPet.value.previewUrl
            })
          }
        } else if (desktopPet.value.renderer === "pet-rig") {
          const urls = new Set()
          const collectBoneUrls = (bones = []) => {
            for (const bone of bones) {
              if (bone?.src) urls.add(bone.src)
              if (bone?.slots && typeof bone.slots === "object") {
                for (const slotUrl of Object.values(bone.slots)) {
                  if (slotUrl) urls.add(slotUrl)
                }
              }
              if (Array.isArray(bone?.children)) collectBoneUrls(bone.children)
            }
          }
          collectBoneUrls(desktopPet.value.bones)
          for (const animation of desktopPet.value.animations || []) {
            if (animation?.poseSrc) urls.add(animation.poseSrc)
            if (animation?.staticOverlaySrc)
              urls.add(animation.staticOverlaySrc)
          }
          await Promise.allSettled(
            [...urls].map(
              (src) =>
                new Promise((resolve) => {
                  const image = new Image()
                  image.onload = resolve
                  image.onerror = resolve
                  image.src = src
                })
            )
          )
        } else {
          await Promise.all(
            desktopPet.value.animations.map((animation) => {
              return new Promise((resolve, reject) => {
                const image = new Image()
                image.onload = resolve
                image.onerror = () =>
                  reject(new Error(`桌宠动作素材加载失败：${animation.name}`))
                image.src = animation.url
              })
            })
          )
        }
        if (disposed || !props.ready) return
      }
      const layout = await appApi.setQuickSwitchCollapsed({
        collapsed: !expanded.value
      })
      if (disposed || !props.ready) return
      if (Number.isFinite(layout?.centerX) && Number.isFinite(layout?.centerY))
        centerPosition.value = { x: layout.centerX, y: layout.centerY }
      screenEdge.value = layout?.edge || ""
      layoutReady.value = true
      // 先提交首帧节点并等一帧透明合成（附超时兜底，防止隐藏窗口节流 rAF），再允许原生窗口显示。
      await nextTick()
      await new Promise((resolve) => {
        const timer = window.setTimeout(resolve, 64)
        window.requestAnimationFrame(() =>
          window.requestAnimationFrame(() => {
            window.clearTimeout(timer)
            resolve()
          })
        )
      })
      if (!disposed && props.ready) {
        const sequence = visibilitySequence
        const status = await appApi.markQuickSwitchReady()
        // 已显示窗口重载时没有新显示事件；较新的可见性事件仍优先。
        if (!disposed && props.ready && sequence === visibilitySequence)
          windowVisible.value = status.visible
      }
    } catch (error) {
      if (!disposed) createMessage.error(error.message || String(error))
    }
  },
  { immediate: true }
)
watch(
  () => [
    props.ready,
    windowVisible.value,
    desktopPet.value,
    activeCli.value?.id,
    props.state.serviceProviders,
    props.state.usage
  ],
  () => loadTodayUsage(),
  {
    immediate: true
  }
)
// 跨日和后台更新时刷新今日统计，不额外触发全量扫描。
const usageTimer = setInterval(() => loadTodayUsage(true), 60000)
const pageTimer = setInterval(rotateCenterPage, 5000)

onBeforeUnmount(() => {
  disposed = true
  usageSequence += 1
  clearTimeout(hoverTimer)
  clearTimeout(desktopReplyTimer)
  clearInterval(usageTimer)
  clearInterval(pageTimer)
  window.removeEventListener("blur", handleWindowBlur)
  unsubscribeVisibility?.()
  unsubscribePluginBadges?.()
  unsubscribeAssistant?.()
  unsubscribeNotes?.()
  stopDrag()
})

onMounted(async () => {
  window.addEventListener("blur", handleWindowBlur)
  try {
    const version = noteStateVersion
    const unsubscribe = await quickNotesApi.onAssistant((snapshot) => {
      if (disposed) return
      noteStateVersion += 1
      applyNoteState(snapshot)
    })
    if (disposed) {
      unsubscribe()
      return
    }
    unsubscribeNotes = unsubscribe
    const snapshot = await quickNotesApi.invoke("assistant-state")
    if (!disposed && version === noteStateVersion) applyNoteState(snapshot)
  } catch {
    // 速记尚未运行时保持原有聊天和桌宠功能。
  }
  // 悬浮窗监听插件徽标，主窗口隐藏时仍可显示未读提示。
  unsubscribePluginBadges = await pluginApi.onBadges(applyPluginBadges)
  pluginApi
    .badges()
    .then(applyPluginBadges)
    .catch(() => {})
  try {
    let updated = false
    const unsubscribe = await assistantApi.onEvent((event) => {
      if (disposed) return
      if (event.type === "state") {
        updated = true
        assistantStateVersion += 1
        applyAssistantState(event.state)
      } else if (
        event.type === "text-delta" &&
        event.runId === desktopRunId.value &&
        chatWaiting.value
      ) {
        desktopReply.value += event.text || ""
      }
    })
    if (disposed) {
      unsubscribe()
      return
    }
    unsubscribeAssistant = unsubscribe
    const snapshot = await assistantApi.getState()
    if (!disposed && !updated) applyAssistantState(snapshot)
  } catch {
    // 助手尚未启动时不干扰悬浮窗既有功能。
  }
})
</script>

<style scoped lang="less">
.quick-switch-panel {
  position: relative;
  width: 100vw;
  height: 100vh;
  overflow: hidden;
  color: var(--color-text);
  user-select: none;

  .quick-switch-chat {
    position: absolute;
    z-index: 2;
    display: flex;
    flex-direction: column;
    align-items: center;
    font-size: var(--font-size-sm);
    user-select: text;

    .quick-switch-speech {
      position: relative;
      display: flex;
      flex-direction: column;
      gap: 6px;
      box-sizing: border-box;
      width: max-content;
      min-width: 200px;
      max-width: 100%;
      min-height: 60px;
      max-height: var(--chat-height);
      padding: 12px 16px;
      border: 1px solid var(--color-line);
      border-radius: 16px;
      background: var(--color-panel);
      box-shadow: 0 5px 18px rgba(29, 71, 129, 0.12);
      line-height: 1.8;
      animation: quick-switch-speech-enter 180ms ease-out both;

      &::before,
      &::after {
        position: absolute;
        box-sizing: border-box;
        background: var(--color-panel);
        pointer-events: none;
      }

      &::before {
        width: 14px;
        height: 14px;
        transform: rotate(45deg);
        content: "";
      }

      .quick-switch-speech-text {
        min-height: 0;
        overflow: auto;
        overflow-wrap: anywhere;
        white-space: normal;
        scrollbar-width: thin;

        &.quick-switch-speech-text-streaming::after {
          display: inline-block;
          width: 3px;
          height: 13px;
          margin-left: 4px;
          border-radius: 2px;
          background: var(--color-primary);
          vertical-align: -1px;
          animation: quick-switch-thinking 1.2s ease-in-out infinite;
          content: "";
        }
      }

      .quick-switch-speech-error-text {
        overflow: auto;
        color: var(--color-danger);
        overflow-wrap: anywhere;
      }

      .quick-switch-thought {
        display: flex;
        align-items: center;
        gap: 4px;
        color: var(--color-text-muted);

        .quick-switch-thinking-dots {
          display: inline-flex;
          align-items: center;
          gap: 3px;

          .quick-switch-thinking-dot {
            width: 3px;
            height: 3px;
            border-radius: 50%;
            background: currentColor;
            animation: quick-switch-thinking 1.2s ease-in-out infinite;

            &:nth-child(2) {
              animation-delay: 150ms;
            }

            &:nth-child(3) {
              animation-delay: 300ms;
            }
          }
        }
      }

      .quick-switch-speech-actions {
        position: absolute;
        top: -10px;
        right: 8px;
        display: flex;
        gap: 4px;
        opacity: 0;
        pointer-events: none;
        transition: opacity 120ms;

        .quick-switch-speech-button {
          display: flex;
          width: 22px;
          height: 22px;
          align-items: center;
          justify-content: center;
          padding: 0;
          border: 1px solid var(--color-line);
          border-radius: 50%;
          background: var(--color-panel);
          color: var(--color-text-muted);
          cursor: pointer;

          &:hover,
          &:focus-visible {
            color: var(--color-primary);
          }

          &:disabled {
            opacity: 0.45;
            cursor: default;
          }

          &.quick-switch-speech-link {
            flex: none;
            width: auto;
            padding: 0 9px;
            border-radius: 11px;
            white-space: nowrap;
            font: inherit;
            font-size: 11px;
            line-height: 1;
          }
        }
      }

      &:hover,
      &:focus-within {
        .quick-switch-speech-actions {
          opacity: 1;
          pointer-events: auto;
        }
      }

      &.quick-switch-speech-thinking {
        border-radius: 30px;

        &::before,
        &::after {
          border: 1px solid var(--color-line);
          border-radius: 50%;
          transform: none;
          content: "";
        }

        &::before {
          width: 10px;
          height: 10px;
        }

        &::after {
          width: 5px;
          height: 5px;
        }
      }
    }

    &[data-side="right"] {
      align-items: flex-start;

      .quick-switch-speech {
        &::before {
          top: calc(var(--speech-tail-y) - 7px);
          left: -7px;
          border-bottom: 1px solid var(--color-line);
          border-left: 1px solid var(--color-line);
        }

        &.quick-switch-speech-thinking {
          &::before {
            top: calc(var(--speech-tail-y) - 2px);
            left: -15px;
          }

          &::after {
            top: calc(var(--speech-tail-y) + 9px);
            left: -25px;
          }
        }
      }
    }

    &[data-side="left"] {
      align-items: flex-end;

      .quick-switch-speech {
        &::before {
          top: calc(var(--speech-tail-y) - 7px);
          right: -7px;
          border-top: 1px solid var(--color-line);
          border-right: 1px solid var(--color-line);
        }

        &.quick-switch-speech-thinking {
          &::before {
            top: calc(var(--speech-tail-y) - 2px);
            right: -15px;
          }

          &::after {
            top: calc(var(--speech-tail-y) + 9px);
            right: -25px;
          }
        }
      }
    }

    &[data-side="top"] {
      .quick-switch-speech {
        &::before {
          bottom: -7px;
          left: calc(50% - 7px);
          border-right: 1px solid var(--color-line);
          border-bottom: 1px solid var(--color-line);
        }

        &.quick-switch-speech-thinking {
          &::before {
            bottom: -15px;
            left: calc(50% + 2px);
          }

          &::after {
            bottom: -25px;
            left: calc(50% - 7px);
          }
        }
      }
    }

    &[data-side="bottom"] {
      .quick-switch-speech {
        &::before {
          top: -7px;
          left: calc(50% - 7px);
          border-top: 1px solid var(--color-line);
          border-left: 1px solid var(--color-line);
        }

        &.quick-switch-speech-thinking {
          &::before {
            top: -15px;
            left: calc(50% + 2px);
          }

          &::after {
            top: -25px;
            left: calc(50% - 7px);
          }
        }
      }
    }
  }

  .quick-switch-connections {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    pointer-events: none;
    stroke: rgba(81, 148, 235, 0.14);
    stroke-width: 1;
  }

  .quick-switch-orbit-ring {
    position: absolute;
    top: var(--center-y);
    left: var(--center-x);
    width: 410px;
    height: 410px;
    border: 1px solid rgba(81, 148, 235, 0.22);
    border-radius: 50%;
    transform: translate(-50%, -50%);
    pointer-events: none;
  }

  .quick-switch-tools {
    position: absolute;
    inset: 0;
    .quick-switch-tool {
      --tool-color: #448bea;
      position: absolute;
      top: var(--tool-top);
      left: var(--tool-left);
      display: flex;
      width: 90px;
      height: 82px;
      align-items: center;
      justify-content: center;
      flex-direction: column;
      gap: 7px;
      padding: 8px 3px;
      border: 1px solid rgba(122, 164, 219, 0.38);
      border-radius: 21px;
      background: color-mix(in srgb, var(--color-panel) 96%, transparent);
      box-shadow:
        0 4px 16px rgba(29, 71, 129, 0.11),
        inset 0 1px 0 rgba(255, 255, 255, 0.65);
      color: var(--color-text);
      cursor: pointer;
      transform: translate(-50%, -50%);
      animation: quick-switch-tool-enter 280ms cubic-bezier(0.2, 0.72, 0.3, 1)
        both;
      animation-delay: calc(var(--tool-order) * 16ms);
      transition:
        transform 180ms ease,
        border-color 140ms,
        box-shadow 180ms ease;
      &.quick-switch-tool-green {
        --tool-color: #29876c;
      }
      &.quick-switch-tool-orange {
        --tool-color: #c08332;
      }
      &.quick-switch-tool-purple,
      &.quick-switch-tool-violet {
        --tool-color: #8d6bb7;
      }
      &.quick-switch-tool-rose {
        --tool-color: #c27382;
      }
      &:hover,
      &:focus-visible {
        transform: translate(-50%, -50%) scale(1.08);
        border-color: var(--tool-color);
        box-shadow: 0 5px 22px rgba(43, 103, 180, 0.2);
        outline: none;
      }
      .quick-switch-tool-icon {
        display: flex;
        width: 34px;
        height: 34px;
        align-items: center;
        justify-content: center;
        border-radius: 11px;
        background: color-mix(
          in srgb,
          var(--tool-color) 10%,
          var(--color-panel)
        );
        color: var(--tool-color);
        transition:
          transform 180ms ease,
          background-color 180ms ease;
      }
      &:hover .quick-switch-tool-icon,
      &:focus-visible .quick-switch-tool-icon {
        transform: translateY(-2px) scale(1.06);
      }
      .quick-switch-tool-name {
        font-size: 11px;
        line-height: 16px;
        white-space: nowrap;
      }
    }

    &.quick-switch-tools-adaptive {
      inset: auto;
      top: var(--tray-top);
      left: var(--tray-left);
      width: var(--tray-width);
      height: var(--tray-height);
      box-sizing: border-box;
      border: 1px solid rgba(122, 164, 219, 0.3);
      border-radius: 20px;
      background: color-mix(in srgb, var(--color-panel) 97%, transparent);
      box-shadow: 0 6px 20px rgba(29, 71, 129, 0.14);

      .quick-switch-tool {
        top: calc(var(--tool-top) - var(--tray-top));
        left: calc(var(--tool-left) - var(--tray-left));
        width: 84px;
        height: 70px;
        gap: 4px;
        padding: 4px 2px;
        border-color: transparent;
        border-radius: 14px;
        background: transparent;
        box-shadow: none;

        &:hover,
        &:focus-visible {
          border-color: transparent;
          background: color-mix(
            in srgb,
            var(--tool-color) 8%,
            var(--color-panel)
          );
          box-shadow: none;
        }

        .quick-switch-tool-icon {
          width: 28px;
          height: 28px;
          border-radius: 9px;
        }

        .quick-switch-tool-name {
          font-size: 10px;
        }
      }
    }
  }

  &.quick-switch-panel-dragging {
    .quick-switch-tools {
      pointer-events: none;

      .quick-switch-tool,
      .quick-switch-tool:hover,
      .quick-switch-tool:focus-visible {
        pointer-events: none;
        opacity: 1;
        transform: translate(-50%, -50%);
        border-color: rgba(122, 164, 219, 0.38);
        box-shadow:
          0 4px 16px rgba(29, 71, 129, 0.11),
          inset 0 1px 0 rgba(255, 255, 255, 0.65);
        animation: none;
        transition: none;
        outline: none;

        .quick-switch-tool-icon {
          transform: none;
          transition: none;
        }
      }

      &.quick-switch-tools-adaptive {
        .quick-switch-tool {
          border-color: transparent;
          background: transparent;
          box-shadow: none;
        }
      }
    }
  }

  .quick-switch-center {
    position: absolute;
    top: var(--center-y);
    left: var(--center-x);
    display: flex;
    box-sizing: border-box;
    align-items: center;
    justify-content: center;
    flex-direction: column;
    gap: 5px;
    transform: translate(-50%, -50%);
    cursor: grab;
    touch-action: none;

    &:active {
      cursor: grabbing;
    }

    &.quick-switch-center-pet {
      width: 88px;
      height: 88px;
      gap: 0;
      transform: translate(calc(-50% + var(--pet-offset-x)), -50%);
    }

    .quick-switch-pet-button {
      width: 100%;
      height: 100%;
      padding: 0;
      border: 0;
      border-radius: inherit;
      background: transparent;
      cursor: inherit;

      &.quick-switch-pet-mirrored {
        transform: scaleX(-1);
      }

      &:focus-visible {
        outline: 1px solid #448bea;
        outline-offset: -3px;
      }
    }

    .quick-switch-card {
      position: relative;
      display: flex;
      box-sizing: border-box;
      width: 120px;
      height: 94px;
      align-items: stretch;
      justify-content: space-between;
      flex-direction: column;
      padding: 9px 10px 6px;
      border: 1px solid var(--color-line);
      border-radius: 16px;
      background: var(--color-panel);
      box-shadow: 0 8px 20px rgba(15, 23, 42, 0.14);
      transition:
        border-color 160ms ease,
        box-shadow 160ms ease;

      &:hover {
        border-color: var(--color-info-line);
        box-shadow: 0 10px 24px rgba(15, 23, 42, 0.18);
      }

      .quick-switch-main {
        display: flex;
        width: 100%;
        min-width: 0;
        flex: 1;
        align-items: stretch;
        justify-content: flex-start;
        flex-direction: column;
        gap: 6px;
        padding: 0;
        border: 0;
        background: transparent;
        color: inherit;
        cursor: inherit;
        text-align: left;

        &:focus-visible {
          outline: 1px solid var(--color-primary);
          outline-offset: 2px;
          border-radius: 8px;
        }

        .quick-switch-head {
          display: flex;
          width: 100%;
          min-width: 0;
          align-items: center;
          gap: 6px;
          padding-bottom: 6px;
          border-bottom: 1px solid var(--color-line);

          .quick-switch-avatar {
            display: flex;
            width: 20px;
            height: 20px;
            flex: none;
            align-items: center;
            justify-content: center;
            border: 1px solid var(--color-line);
            border-radius: 6px;
            background: var(--color-panel-soft);

            .quick-switch-logo {
              width: 15px;
              height: 15px;
              object-fit: contain;
            }

            :deep(.quick-switch-cli-icon) {
              width: 13px;
              height: 13px;
              object-fit: contain;
            }
          }

          .quick-switch-name {
            overflow: hidden;
            min-width: 0;
            flex: 1;
            color: var(--color-text);
            font-size: 11px;
            line-height: 16px;
            text-overflow: ellipsis;
            white-space: nowrap;
          }
        }

        .quick-switch-metrics {
          display: flex;
          width: 100%;
          min-width: 0;
          flex-direction: column;
          gap: 3px;

          .quick-switch-metric-row {
            display: flex;
            width: 100%;
            min-width: 0;
            align-items: center;
            justify-content: space-between;
            gap: 6px;

            .quick-switch-metric-label {
              flex: none;
              color: var(--color-text-muted);
              font-size: 10px;
              line-height: 14px;
            }

            .quick-switch-metric-value {
              overflow: hidden;
              color: var(--color-text);
              font-size: 11px;
              line-height: 14px;
              font-variant-numeric: tabular-nums;
              text-align: right;
              text-overflow: ellipsis;
              white-space: nowrap;
            }
          }
        }
      }

      .quick-switch-pages {
        display: flex;
        flex: none;
        align-items: center;
        justify-content: center;
        gap: 3px;
        margin-top: 4px;

        .quick-switch-page {
          display: flex;
          width: 10px;
          height: 6px;
          align-items: center;
          justify-content: center;
          padding: 0;
          border: 0;
          background: transparent;
          cursor: pointer;

          &::after {
            width: 4px;
            height: 3px;
            border-radius: 999px;
            background: color-mix(
              in srgb,
              var(--color-text-muted) 35%,
              transparent
            );
            content: "";
            transition:
              width 140ms ease,
              background-color 140ms ease;
          }

          &.quick-switch-page-active::after {
            width: 12px;
            background: var(--color-primary);
          }

          &:focus-visible {
            outline: 1px solid var(--color-primary);
            border-radius: 4px;
          }
        }
      }
    }

    .quick-switch-unread-badge {
      position: absolute;
      top: -6px;
      right: -6px;
      min-width: 20px;
      height: 20px;
      box-sizing: border-box;
      padding: 0 5px;
      border: 2px solid var(--color-panel);
      border-radius: 10px;
      background: #ef4444;
      color: #ffffff;
      cursor: pointer;
      font-size: 10px;
      line-height: 16px;
      text-align: center;
      box-shadow: 0 2px 8px rgba(185, 28, 28, 0.28);

      &:hover,
      &:focus-visible {
        background: #dc2626;
        outline: none;
      }

      &.quick-switch-unread-badge-right {
        right: 1px;
        left: auto;
      }

      &.quick-switch-unread-badge-left {
        right: auto;
        left: 1px;
      }
    }
  }
}

@keyframes quick-switch-tool-enter {
  from {
    opacity: 0;
    transform: translate(-50%, -50%) scale(0.72);
  }
  to {
    opacity: 1;
    transform: translate(-50%, -50%) scale(1);
  }
}

@keyframes quick-switch-speech-enter {
  from {
    opacity: 0;
    transform: translateY(4px) scale(0.97);
  }
  to {
    opacity: 1;
    transform: translateY(0) scale(1);
  }
}

@keyframes quick-switch-thinking {
  0%,
  70%,
  100% {
    opacity: 0.3;
  }
  35% {
    opacity: 1;
  }
}
</style>
