<template>
  <section class="zhishu-workspace">
    <header class="work-toolbar">
      <div class="work-title" aria-label="工作模式">
        <MessagesSquare :size="19" aria-hidden="true" />
        <button
          type="button"
          :aria-pressed="mode === 'consultation'"
          :disabled="working || opening"
          @click="switchMode('consultation')"
        >
          情报阁
        </button>
        <button
          type="button"
          :aria-pressed="mode === 'council'"
          :disabled="working || opening"
          @click="switchMode('council')"
        >
          政事堂
        </button>
      </div>
      <div class="connection-tools">
        <label for="zhishu-profile">Chrome</label>
        <select
          id="zhishu-profile"
          v-model="profile"
          :disabled="working || linking || opening"
        >
          <option value="" disabled>选择浏览器配置</option>
          <option v-for="item in profiles" :key="item.id" :value="item.id">
            {{ item.name || item.id }}
          </option>
        </select>
        <button
          v-if="!connected"
          type="button"
          :disabled="!profile || linking"
          @click="connectProfile"
        >
          {{
            linking
              ? "正在连接…"
              : activeProfile?.installed
                ? "配对智枢扩展"
                : "安装智枢扩展"
          }}
        </button>
        <button
          type="button"
          :disabled="refreshing || working"
          @click="refresh"
        >
          <RefreshCw :size="15" aria-hidden="true" />刷新连接
        </button>
      </div>
    </header>

    <div class="work-body">
      <aside class="session-rail" aria-label="咨询历史">
        <button
          class="new-session"
          type="button"
          :disabled="working || opening"
          @click="newSession"
        >
          <Plus :size="16" aria-hidden="true" />{{
            mode === "council" ? "新议题" : "新咨询"
          }}
        </button>
        <p v-if="!history.length" class="rail-empty">暂无记录</p>
        <button
          v-for="item in history"
          :key="item.id"
          class="history-item"
          :class="{ current: activeId === item.id }"
          :title="item.title"
          type="button"
          :disabled="working || opening"
          @click="selectSession(item)"
        >
          {{ item.title }}
        </button>
      </aside>

      <main class="conversation">
        <div class="preset-toolbar">
          <label for="zhishu-preset">{{
            mode === "consultation" ? "咨询组织" : "官员组织"
          }}</label>
          <select
            id="zhishu-preset"
            v-model="presetId"
            :disabled="working || opening || Boolean(council)"
            @change="choosePreset"
          >
            <option value="">选择已保存的组织</option>
            <option
              v-for="preset in currentPresets"
              :key="preset.id"
              :value="preset.id"
            >
              {{ preset.name }}
            </option>
          </select>
          <button
            type="button"
            :disabled="working || opening || Boolean(council)"
            @click="editPreset()"
          >
            新建组织
          </button>
          <button
            v-if="presetId && !council"
            type="button"
            :disabled="working || opening"
            @click="editPreset(presetId)"
          >
            编辑
          </button>
          <button
            v-if="scopeMembers.length"
            type="button"
            :disabled="!connected || working || opening"
            @click="openModels(scopeMembers)"
          >
            打开组织网页
          </button>
          <span v-if="council" class="stage-label">{{
            councilStages[council.stage]
          }}</span>
        </div>
        <section
          v-if="scopeMembers.length"
          class="model-toolbar"
          aria-label="组织成员网页"
        >
          <div
            v-for="member in scopeMembers"
            :key="member.id"
            class="model-item"
            :class="{ chosen: selected.includes(member.id) }"
          >
            <label class="model-choice">
              <input
                v-if="mode === 'consultation'"
                v-model="selected"
                type="checkbox"
                :aria-label="`选择 ${modelName(member.provider)}`"
                :value="member.id"
                :disabled="working"
              />
              <span
                >{{ member.role ? `${memberName(member.role)} · ` : ""
                }}{{ modelName(member.provider) }}</span
              >
            </label>
            <div class="model-access">
              <span :class="{ online: states[member.id]?.status === 'ready' }">
                {{
                  connected ? statusLabel(states[member.id]?.status) : "待连接"
                }}
              </span>
              <button
                type="button"
                :aria-label="`打开 ${member.role ? memberName(member.role) : modelName(member.provider)} 网页`"
                title="打开网页"
                :disabled="!connected || working || opening"
                @click="openModels([member])"
              >
                <ExternalLink :size="13" aria-hidden="true" />
              </button>
            </div>
          </div>
        </section>

        <p v-if="notice" class="work-notice" role="status">{{ notice }}</p>
        <div
          class="transcript"
          :aria-label="mode === 'council' ? '议事记录' : '咨询记录'"
        >
          <div v-if="!turns.length" class="empty-work">
            <PanelTop :size="29" aria-hidden="true" />
            <p>{{ emptyMessage }}</p>
          </div>
          <article v-for="turn in turns" :key="turn.id" class="question-round">
            <p class="question-text">
              {{
                turn.stage
                  ? `${councilStages[turn.stage]} · ${turn.question}`
                  : turn.question
              }}
            </p>
            <div class="answer-grid">
              <section
                v-for="answer in turn.answers"
                :key="answer.id"
                class="answer-card"
              >
                <header class="answer-title">
                  <span
                    >{{ answer.role ? `${memberName(answer.role)} · ` : ""
                    }}{{ modelName(answer.provider) }}</span
                  >
                  <span class="answer-state">{{
                    answerLabel(answer.status)
                  }}</span>
                </header>
                <div
                  v-if="answer.text"
                  class="answer-text"
                  v-html="renderMarkdown(answer.text)"
                />
                <p v-else-if="answer.status === 'running'" class="answer-wait">
                  正在等待网页回答…
                </p>
                <p v-if="answer.error" class="answer-error">
                  {{ answer.error }}
                </p>
                <footer
                  v-if="answer.text || answer.binding"
                  class="answer-actions"
                >
                  <button
                    v-if="answer.text"
                    type="button"
                    @click="copyAnswer(answer.text)"
                  >
                    复制
                  </button>
                  <button
                    v-if="answer.binding && mode === 'consultation'"
                    type="button"
                    :disabled="working || !connected"
                    @click="prepareFollowup(answer)"
                  >
                    追问
                  </button>
                  <button
                    v-if="answer.status === 'running'"
                    type="button"
                    @click="stopAnswer(answer)"
                  >
                    停止
                  </button>
                </footer>
              </section>
            </div>
          </article>
        </div>

        <div v-if="council" class="question-form council-actions">
          <p
            v-if="council.review"
            :class="{ 'review-note': council.review.verdict === 'revise' }"
          >
            {{ council.review.verdict === "pass" ? "审核通过" : "审核退回" }} ·
            {{ council.review.reason }}
          </p>
          <p v-if="council.stage === 'approved'">
            议决书已批准 · {{ new Date(council.approvedAt).toLocaleString() }}
          </p>
          <div class="composer-actions">
            <span>{{ councilStages[council.stage] }}</span>
            <button
              v-if="working"
              class="primary-action"
              type="button"
              @click="stopAll"
            >
              停止等待
            </button>
            <button
              v-else-if="council.stage === 'approval'"
              type="button"
              @click="returnDecision"
            >
              退回修改
            </button>
            <button
              v-if="
                !working &&
                council.stage === 'approval' &&
                council.review?.verdict === 'pass'
              "
              class="primary-action"
              type="button"
              @click="approveDecision"
            >
              批准议决书
            </button>
            <button
              v-else-if="
                !working && !['approval', 'approved'].includes(council.stage)
              "
              class="primary-action"
              type="button"
              :disabled="!connected"
              @click="continueCouncil"
            >
              执行{{ councilStages[council.stage] }}
            </button>
          </div>
        </div>
        <form v-else class="question-form" @submit.prevent="sendQuestion">
          <div v-if="followup" class="followup-title">
            <span>追问 {{ modelName(followup.provider) }}</span>
            <button type="button" @click="followup = null">
              改为向所选模型提问
            </button>
          </div>
          <textarea
            ref="composer"
            v-model="question"
            rows="2"
            :maxlength="mode === 'council' ? 6000 : 24000"
            aria-label="咨询问题"
            :placeholder="mode === 'council' ? '输入待议事项' : '输入一个问题'"
            @keydown.ctrl.enter.prevent="sendQuestion"
          />
          <div class="composer-actions">
            <span>{{
              mode === "council"
                ? "官员分别在各自的网页会话中作答"
                : followup
                  ? "沿用所选回答的网页会话"
                  : `已勾选 ${selected.length} 人，${readyMembers.length} 人就绪 · Ctrl + Enter 发送`
            }}</span>
            <button
              v-if="working"
              class="primary-action"
              type="button"
              @click="stopAll"
            >
              停止等待
            </button>
            <button
              v-else
              class="primary-action"
              type="submit"
              :disabled="!canSend"
            >
              <Send :size="15" aria-hidden="true" />{{
                mode === "council"
                  ? "开始独立奏议"
                  : followup
                    ? "发送追问"
                    : "发送问题"
              }}
            </button>
          </div>
        </form>
      </main>
    </div>
    <ElDialog
      :model-value="Boolean(presetDraft)"
      title="编辑组织"
      width="520px"
      append-to-body
      @close="presetDraft = null"
    >
      <form v-if="presetDraft" class="preset-form" @submit.prevent="savePreset">
        <label for="zhishu-organization-name"
          >组织名称<input
            id="zhishu-organization-name"
            v-model.trim="presetDraft.name"
            required
            maxlength="64"
        /></label>
        <template v-if="mode === 'council'">
          <div class="roster-header">
            <span>官员 · {{ presetDraft.members.length }}/5</span>
            <button
              type="button"
              :disabled="presetDraft.members.length >= 5"
              @click="addOfficer"
            >
              添加官员
            </button>
          </div>
          <div
            v-for="(member, index) in presetDraft.members"
            :key="member.id"
            class="roster-row"
          >
            <select
              v-model="member.role"
              :aria-label="`第 ${index + 1} 名官员的职位`"
              required
            >
              <option value="" disabled>选择职位</option>
              <option
                v-for="role in councilRoles"
                :key="role.id"
                :value="role.id"
              >
                {{ role.name }}
              </option>
            </select>
            <select
              v-model="member.provider"
              :aria-label="`第 ${index + 1} 名官员的模型`"
              required
            >
              <option value="" disabled>选择模型</option>
              <option v-for="model in models" :key="model.id" :value="model.id">
                {{ model.name }}
              </option>
            </select>
            <button
              type="button"
              :aria-label="`移除第 ${index + 1} 名官员`"
              :disabled="presetDraft.members.length <= 3"
              @click="presetDraft.members.splice(index, 1)"
            >
              移除
            </button>
          </div>
          <p class="roster-hint">
            可安排 3–5
            名官员，三个核心官职各一名。同一模型担任多个职位时，每个席位使用独立网页。
          </p>
        </template>
        <label
          v-else
          v-for="model in models"
          :key="model.id"
          class="preset-choice"
        >
          <input
            v-model="presetDraft.providers"
            type="checkbox"
            :value="model.id"
          />{{ model.name }}
        </label>
        <p v-if="presetError" role="alert">{{ presetError }}</p>
        <footer>
          <button v-if="presetDraft.id" type="button" @click="deletePreset">
            删除组织
          </button>
          <button
            v-if="presetDraft.id"
            type="button"
            @click="
              presetDraft = {
                ...presetDraft,
                id: '',
                name: `${presetDraft.name} 副本`
              }
            "
          >
            复制组织
          </button>
          <button type="submit">保存组织</button>
        </footer>
      </form>
    </ElDialog>
  </section>
</template>

<script setup>
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue"
import { invoke } from "@tauri-apps/api/core"
import {
  ExternalLink,
  MessagesSquare,
  PanelTop,
  Plus,
  RefreshCw,
  Send
} from "lucide-vue-next"
import { ElDialog } from "element-plus"
import "element-plus/es/components/dialog/style/css"
import { micromark } from "micromark"
import { gfm, gfmHtml } from "micromark-extension-gfm"
import { subscribeReady } from "@/api/request"
import {
  councilMessages,
  councilRoles,
  councilStages,
  memberName,
  readAssignments,
  readReview
} from "./council"

const models = [
  { id: "chatgpt", name: "ChatGPT" },
  { id: "claude", name: "Claude" },
  { id: "gemini", name: "Gemini" },
  { id: "grok", name: "Grok" },
  { id: "deepseek", name: "DeepSeek" },
  { id: "doubao", name: "豆包" }
]
const historyKey = "zhishu:web-consultations"
const presetsKey = "zhishu:web-presets"
const markdownOptions = { extensions: [gfm()], htmlExtensions: [gfmHtml()] }
const profiles = ref([])
const onlineProfiles = ref([])
const profile = ref("")
const states = ref({})
const openedTabs = new Map()
const selected = ref([])
const activeId = ref(crypto.randomUUID())
const mode = ref("consultation")
const records = ref([])
const presets = ref([])
const presetId = ref("")
const presetDraft = ref(null)
const presetError = ref("")
const council = ref(null)
const turns = ref([])
const question = ref("")
const followup = ref(null)
const composer = ref(null)
const notice = ref("")
const refreshing = ref(false)
const linking = ref(false)
const working = ref(false)
const opening = ref(false)
const activeRequests = new Map()
let unlisten
let interval
let disposed = false
let refreshQueued = false

const activeProfile = computed(() =>
  profiles.value.find((item) => item.id === profile.value)
)
const connected = computed(() => onlineProfiles.value.includes(profile.value))
const history = computed(() =>
  records.value.filter((item) => (item.mode || "consultation") === mode.value)
)
const currentPresets = computed(() =>
  presets.value.filter((item) => item.mode === mode.value)
)
const activePreset = computed(() =>
  currentPresets.value.find((item) => item.id === presetId.value)
)
const scopeMembers = computed(() => {
  if (mode.value === "council") {
    return (council.value?.members || activePreset.value?.members || []).map(
      (member) => ({ ...member, id: member.role })
    )
  }
  return (activePreset.value?.providers || []).map((provider) => ({
    id: provider,
    provider
  }))
})
const readyMembers = computed(() =>
  scopeMembers.value.filter(
    (member) =>
      selected.value.includes(member.id) &&
      states.value[member.id]?.status === "ready"
  )
)
const membersReady = computed(
  () =>
    scopeMembers.value.length >= 3 &&
    scopeMembers.value.every(
      (member) => states.value[member.id]?.status === "ready"
    )
)
const canSend = computed(
  () =>
    connected.value &&
    !working.value &&
    !opening.value &&
    Boolean(question.value.trim()) &&
    (mode.value === "council"
      ? membersReady.value
      : followup.value
        ? states.value[followup.value.provider]?.status === "ready"
        : selected.value.length > 0 &&
          readyMembers.value.length === selected.value.length)
)
const emptyMessage = computed(() => {
  if (!connected.value) return "连接 Chrome，并打开你要使用的 AI 网页。"
  if (mode.value === "council")
    return "选择已保存的官员组织，待所有官员就绪后输入议题。"
  return "选择已保存的组织，勾选要参与问答的成员。"
})

function browser(action, params) {
  return invoke("dispatch_api", {
    channel: `zhishu:${action}`,
    payload: params
  })
}

function modelName(id) {
  return models.find((model) => model.id === id)?.name || id
}

function statusLabel(status) {
  return (
    {
      ready: "就绪",
      closed: "网页未打开",
      checking: "检查中",
      "login-required": "请在网页登录",
      unavailable: "网页不可用"
    }[status] || "待探测"
  )
}

function answerLabel(status) {
  return (
    { running: "生成中", done: "已完成", error: "失败", interrupted: "已中断" }[
      status
    ] || ""
  )
}

function renderMarkdown(text) {
  const template = document.createElement("template")
  template.innerHTML = micromark(text, markdownOptions)
  // 回复只作为文本阅读。图片和链接由原网页负责展示与打开。
  for (const image of template.content.querySelectorAll("img"))
    image.replaceWith(image.alt)
  for (const link of template.content.querySelectorAll("a"))
    link.removeAttribute("href")
  return template.innerHTML
}

async function refresh() {
  if (disposed) return
  if (refreshing.value) {
    refreshQueued = true
    return
  }
  refreshing.value = true
  try {
    const [available, online] = await Promise.all([
      browser("profiles"),
      browser("web-profiles")
    ])
    if (disposed) return
    profiles.value = available
    onlineProfiles.value = online
    if (!available.some((item) => item.id === profile.value)) {
      profile.value = online[0] || available[0]?.id || ""
    }
    if (!connected.value || !scopeMembers.value.length) {
      states.value = {}
      return
    }
    const current = profile.value
    const members = scopeMembers.value
    const result = await browser("web-status", {
      profile: current,
      members: members.map(({ id, provider, binding }) => ({
        id,
        provider,
        tabId: binding?.tabId || openedTabs.get(id) || states.value[id]?.tabId
      }))
    })
    if (disposed || current !== profile.value || members !== scopeMembers.value)
      return
    states.value = Object.fromEntries(
      result.map((item) => [item.memberId, item])
    )
  } catch (error) {
    if (!disposed) notice.value = String(error?.message || error)
  } finally {
    refreshing.value = false
    if (refreshQueued) {
      refreshQueued = false
      void refresh()
    }
  }
}

async function connectProfile() {
  if (linking.value || !activeProfile.value) return
  linking.value = true
  notice.value = ""
  try {
    await browser(activeProfile.value.installed ? "pair" : "setup", {
      profile: profile.value
    })
    notice.value = "请在 Chrome 打开的页面完成智枢扩展配对。"
    await refresh()
  } catch (error) {
    notice.value = String(error?.message || error)
  } finally {
    linking.value = false
  }
}

async function openModels(members) {
  if (opening.value || !connected.value) return
  opening.value = true
  notice.value = ""
  const reserved = new Map(
    scopeMembers.value.map((member) => [
      member.id,
      member.binding?.tabId ||
        openedTabs.get(member.id) ||
        states.value[member.id]?.tabId
    ])
  )
  try {
    // 同一模型担任不同官职时，每个席位打开独立标签页。
    for (const member of members) {
      const { tabId } = await browser("web-open", {
        profile: profile.value,
        provider: member.provider,
        tabId: reserved.get(member.id),
        excludeTabIds: [...reserved]
          .filter(([id, tab]) => id !== member.id && tab)
          .map(([, tab]) => tab)
      })
      reserved.set(member.id, tabId)
      openedTabs.set(member.id, tabId)
    }
    await refresh()
  } catch (error) {
    notice.value = String(error?.message || error)
  } finally {
    opening.value = false
  }
}

function newSession() {
  activeId.value = crypto.randomUUID()
  turns.value = []
  question.value = ""
  followup.value = null
  council.value = null
  selected.value = []
  notice.value = ""
  composer.value?.focus()
}

function selectSession(item) {
  activeId.value = item.id
  turns.value = JSON.parse(JSON.stringify(item.turns))
  council.value = item.council ? JSON.parse(JSON.stringify(item.council)) : null
  if (council.value) {
    presetId.value = council.value.presetId
    choosePreset()
  } else {
    selected.value = []
  }
  question.value = ""
  followup.value = null
  notice.value = ""
}

function saveHistory() {
  if (!turns.value.length) return
  const id = activeId.value
  const title = turns.value[0].question.slice(0, 48)
  const current = {
    id,
    title,
    mode: mode.value,
    turns: turns.value.slice(-20),
    council: council.value
  }
  const retained = [
    current,
    ...records.value.filter((item) => item.id !== id)
  ].slice(0, 20)
  records.value = JSON.parse(JSON.stringify(retained))
  try {
    let saved = JSON.stringify(records.value)
    while (saved.length > 1500000 && records.value.length > 1) {
      records.value = records.value.slice(0, -1)
      saved = JSON.stringify(records.value)
    }
    localStorage.setItem(historyKey, saved)
  } catch {
    notice.value = "无法保存本地记录，本轮回答仍可复制。"
  }
}

function switchMode(next) {
  if (mode.value === next || working.value) return
  mode.value = next
  presetId.value = ""
  newSession()
}

function choosePreset() {
  selected.value = []
  followup.value = null
  states.value = {}
  openedTabs.clear()
  void refresh()
}

function editPreset(id) {
  const existing = currentPresets.value.find((item) => item.id === id)
  presetError.value = ""
  presetDraft.value = {
    id: existing?.id || "",
    name: existing?.name || "",
    members: (
      existing?.members ||
      councilRoles
        .filter((role) => role.required)
        .map((role) => ({
          role: role.id,
          provider: ""
        }))
    ).map((member) => ({ ...member, id: crypto.randomUUID() })),
    providers: existing?.providers?.slice() || []
  }
}

function addOfficer() {
  const members = presetDraft.value.members
  const next = councilRoles.find(
    (role) => !members.some((member) => member.role === role.id)
  )
  if (members.length < 5 && next) {
    members.push({ id: crypto.randomUUID(), role: next.id, provider: "" })
  }
}

function persistPresets(next) {
  try {
    localStorage.setItem(presetsKey, JSON.stringify(next))
    presets.value = next
    presetDraft.value = null
    return true
  } catch {
    presetError.value = "无法保存本地组合。"
    return false
  }
}

function savePreset() {
  const draft = presetDraft.value
  if (!draft?.name) return
  const members = draft.members.map(({ role, provider }) => ({
    role,
    provider
  }))
  if (mode.value === "council") {
    const roles = new Set(members.map((member) => member.role))
    if (
      members.length < 3 ||
      members.length > 5 ||
      councilRoles.some((role) => role.required && !roles.has(role.id))
    ) {
      presetError.value =
        "请安排 3–5 名官员，并保留宰相、中书主议官和谏议大夫。"
      return
    }
    if (
      roles.size !== members.length ||
      members.some(
        (member) =>
          !councilRoles.some((role) => role.id === member.role) ||
          !models.some((model) => model.id === member.provider)
      )
    ) {
      presetError.value = "每个席位需要一个有效模型和一个不同的职位。"
      return
    }
  } else if (!draft.providers.length) {
    presetError.value = "请至少选择一个模型。"
    return
  }
  const previous = currentPresets.value.find((item) => item.id === draft.id)
  const item = {
    id: draft.id || crypto.randomUUID(),
    name: draft.name,
    version: (previous?.version || 0) + 1,
    mode: mode.value,
    ...(mode.value === "council"
      ? { members }
      : { providers: draft.providers.slice() })
  }
  if (
    persistPresets([
      item,
      ...presets.value.filter((existing) => existing.id !== item.id)
    ])
  ) {
    presetId.value = item.id
    choosePreset()
  }
}

function deletePreset() {
  const id = presetDraft.value?.id
  if (
    id &&
    persistPresets(presets.value.filter((item) => item.id !== id)) &&
    presetId.value === id
  ) {
    presetId.value = ""
    choosePreset()
  }
}

function prepareFollowup(answer) {
  const state = states.value[answer.provider]
  if (
    profile.value !== answer.binding.profile ||
    state?.tabId !== answer.binding.tabId ||
    state.documentId !== answer.binding.documentId ||
    state.pathname !== answer.binding.pathname
  ) {
    notice.value =
      "原浏览器会话已切换或重新加载。打开原对话后可通过新的提问继续。"
    return
  }
  followup.value = answer
  notice.value = ""
  composer.value?.focus()
}

async function sendQuestion() {
  if (!canSend.value) return
  const text = question.value
  if (mode.value === "council") {
    const preset = activePreset.value
    council.value = {
      issue: text,
      presetId: preset.id,
      presetVersion: preset.version,
      members: preset.members.map((member) => ({
        ...member,
        binding: bindingFor(member.role)
      })),
      stage: "memorial",
      stageOutputs: {}
    }
    question.value = ""
    await continueCouncil()
    return
  }
  const providerIds = followup.value
    ? [followup.value.provider]
    : readyMembers.value.map((member) => member.provider)
  notice.value = ""
  if (followup.value) {
    const binding = followup.value.binding
    const state = states.value[followup.value.provider]
    if (
      binding.profile !== profile.value ||
      binding.tabId !== state.tabId ||
      binding.documentId !== state.documentId ||
      binding.pathname !== state.pathname
    ) {
      notice.value = "原浏览器会话已切换，请重新选择模型。"
      return
    }
  }
  working.value = true
  question.value = ""
  followup.value = null
  try {
    await runRound(
      text,
      providerIds.map((provider) => ({
        provider,
        text,
        binding: bindingFor(provider)
      }))
    )
  } finally {
    finishRound()
  }
}

function bindingFor(provider) {
  const state = states.value[provider]
  return {
    profile: profile.value,
    tabId: state.tabId,
    documentId: state.documentId,
    pathname: state.pathname
  }
}

async function runRound(title, messages, stage) {
  const answers = messages.map(({ provider, role, binding }) => ({
    id: crypto.randomUUID(),
    provider,
    role,
    text: "",
    error: "",
    status: "running",
    binding: { ...binding }
  }))
  turns.value.push({ id: crypto.randomUUID(), question: title, stage, answers })
  const turn = turns.value.at(-1)
  await Promise.all(
    turn.answers.map(async (answer, index) => {
      activeRequests.set(answer.id, answer)
      try {
        const result = await browser("web-send", {
          ...answer.binding,
          provider: answer.provider,
          requestId: answer.id,
          text: messages[index].text
        })
        answer.text = result.text
        answer.status = "done"
        if (typeof result.pathname === "string")
          answer.binding.pathname = result.pathname
        if (result.truncated)
          answer.error = "本地显示已截断，完整回答可在网页查看。"
      } catch (error) {
        answer.status = "error"
        answer.error = String(error?.message || error)
      } finally {
        activeRequests.delete(answer.id)
      }
    })
  )
  return turn.answers
}

function finishRound() {
  working.value = false
  saveHistory()
  if (!disposed) void refresh()
}

async function continueCouncil() {
  const session = council.value
  if (!session || working.value || !connected.value) return
  const messages = councilMessages(session).filter(
    (item) => !session.stageOutputs[item.role]
  )
  if (!messages.length) return
  if (
    messages.some((item) => {
      const state = states.value[item.role]
      return (
        state?.status !== "ready" ||
        profile.value !== item.binding.profile ||
        state.tabId !== item.binding.tabId ||
        state.documentId !== item.binding.documentId ||
        state.pathname !== item.binding.pathname
      )
    })
  ) {
    notice.value = "议事网页会话已切换或暂不可用，请核对浏览器里的议事标签页。"
    return
  }
  working.value = true
  notice.value = ""
  try {
    const answers = await runRound(session.issue, messages, session.stage)
    for (const answer of answers) {
      if (answer.status !== "done") continue
      const member = session.members.find((item) => item.role === answer.role)
      member.binding = { ...answer.binding }
      session.stageOutputs[answer.role] = answer.text
    }
    if (answers.some((answer) => answer.status !== "done")) {
      notice.value = "本环节仍有官员未完成。核对网页后可重试未完成的任务。"
      return
    }
    if (session.stage === "memorial") {
      session.memorials = session.stageOutputs
      session.stage = "assignment"
    } else if (session.stage === "assignment") {
      session.tasks = readAssignments(
        session.stageOutputs.chair,
        session.members
      )
      session.stage = "debate"
    } else if (session.stage === "debate") {
      session.debates = session.stageOutputs
      session.stage = "deliberation"
    } else if (session.stage === "deliberation") {
      session.decision = session.stageOutputs.chair
      session.stage = "review"
    } else if (session.stage === "review") {
      session.review = readReview(Object.values(session.stageOutputs)[0])
      session.stage = "approval"
    }
    session.stageOutputs = {}
  } catch (error) {
    session.stageOutputs = {}
    notice.value = String(error?.message || error)
  } finally {
    finishRound()
  }
}

function returnDecision() {
  if (council.value?.stage !== "approval") return
  council.value.stage = "deliberation"
  saveHistory()
}

function approveDecision() {
  if (
    council.value?.stage !== "approval" ||
    council.value.review?.verdict !== "pass"
  )
    return
  council.value.stage = "approved"
  council.value.approvedAt = Date.now()
  saveHistory()
}

async function stopAnswer(answer) {
  try {
    await browser("web-stop", {
      profile: answer.binding.profile,
      requestId: answer.id
    })
  } catch (error) {
    if (!disposed) notice.value = String(error?.message || error)
  }
}

function stopAll() {
  for (const answer of activeRequests.values()) void stopAnswer(answer)
}

async function copyAnswer(text) {
  try {
    await navigator.clipboard.writeText(text)
  } catch {
    notice.value = "无法访问剪贴板，可手动选中回答复制。"
  }
}

watch(profile, () => {
  choosePreset()
})

onMounted(async () => {
  try {
    const savedRecords = JSON.parse(localStorage.getItem(historyKey) || "[]")
    const savedPresets = JSON.parse(localStorage.getItem(presetsKey) || "[]")
    if (Array.isArray(savedRecords)) records.value = savedRecords
    if (Array.isArray(savedPresets)) presets.value = savedPresets
  } catch {
    notice.value = "无法读取本地记录。"
  }
  try {
    unlisten = await subscribeReady(
      "zhishu:web-progress",
      ({ requestId, data }) => {
        const answer = activeRequests.get(requestId)
        if (answer && typeof data?.text === "string") answer.text = data.text
      }
    )
    if (disposed) {
      unlisten()
      return
    }
    void refresh()
    interval = setInterval(() => {
      if (!working.value && !document.hidden) void refresh()
    }, 4500)
  } catch (error) {
    notice.value = String(error?.message || error)
  }
})

onBeforeUnmount(() => {
  disposed = true
  clearInterval(interval)
  unlisten?.()
  stopAll()
})
</script>

<style scoped lang="less">
.zhishu-workspace {
  display: flex;
  min-height: 0;
  flex: 1;
  flex-direction: column;
  margin: 0 1px 2px;
  overflow: hidden;
  border: 1px solid var(--color-line);
  border-radius: 8px;
  background: var(--color-panel);
  color: var(--color-text);

  button,
  select,
  textarea {
    font: inherit;
    color: inherit;
  }
  button,
  select {
    min-height: 30px;
    border: 1px solid var(--color-line);
    border-radius: 5px;
    background: var(--color-panel);
  }
  button {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 3px 8px;
    cursor: pointer;
    &:hover:not(:disabled) {
      background: var(--color-primary-soft);
    }
    &:disabled {
      opacity: 0.5;
      cursor: default;
    }
  }
  select {
    padding: 0 6px;
    max-width: 155px;
  }
  .work-toolbar {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    align-items: center;
    gap: 5px 18px;
    padding: 8px 12px;
    border-bottom: 1px solid var(--color-line);
    background: var(--color-panel-soft);

    .work-title,
    .connection-tools {
      display: flex;
      align-items: center;
      gap: 8px;
    }
    .work-title {
      color: var(--color-primary);
      font-size: 14px;
      button[aria-pressed="true"] {
        border-color: var(--color-info-line);
        background: var(--color-primary-soft);
      }
    }
    .connection-tools {
      flex-wrap: wrap;
      font-size: 12px;
    }
  }
  .work-body {
    display: grid;
    min-height: 0;
    flex: 1;
    grid-template-columns: minmax(116px, 154px) minmax(0, 1fr);

    .session-rail {
      display: flex;
      flex-direction: column;
      overflow: auto;
      padding: 10px 8px;
      gap: 5px;
      border-right: 1px solid var(--color-line);
      background: var(--color-panel-soft);
      font-size: 12px;

      .new-session {
        justify-content: center;
        margin-bottom: 5px;
        color: var(--color-primary);
      }
      .rail-empty {
        margin: 6px;
        color: var(--color-text-muted);
      }
      .history-item {
        display: block;
        overflow: hidden;
        border-color: transparent;
        background: transparent;
        text-align: left;
        text-overflow: ellipsis;
        white-space: nowrap;
        &.current {
          border-color: var(--color-line);
          background: var(--color-primary-soft);
        }
      }
    }
    .conversation {
      display: flex;
      min-height: 0;
      flex-direction: column;
      overflow: hidden;

      .model-toolbar {
        display: grid;
        grid-template-columns: repeat(auto-fit, minmax(92px, 1fr));
        gap: 6px;
        padding: 10px;
        border-bottom: 1px solid var(--color-line);
        font-size: 12px;

        .model-item {
          min-width: 0;
          padding: 3px 6px;
          border: 1px solid var(--color-line);
          border-radius: 5px;
          &.chosen {
            border-color: var(--color-info-line);
            background: var(--color-primary-soft);
          }

          .model-choice,
          .model-access {
            display: flex;
            align-items: center;
            gap: 3px;
          }
          .model-choice {
            min-height: 22px;
          }
          .model-choice input {
            accent-color: var(--color-primary-solid);
          }
          .model-access {
            min-height: 20px;
            justify-content: space-between;
            padding-left: 3px;
            color: var(--color-text-muted);
            font-size: 11px;
            .online {
              color: var(--color-success);
            }
            button {
              min-height: 21px;
              padding: 1px 3px;
              border-color: transparent;
              background: transparent;
            }
          }
        }
      }
      .preset-toolbar {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 6px;
        padding: 5px 10px;
        border-bottom: 1px solid var(--color-line);
        font-size: 12px;

        .stage-label {
          margin-left: auto;
          color: var(--color-primary);
        }
      }
      .work-notice {
        margin: 0;
        padding: 5px 10px;
        background: var(--color-warning-soft);
        color: var(--color-warning);
        font-size: 12px;
      }
      .transcript {
        min-height: 0;
        flex: 1;
        overflow: auto;
        padding: 10px;

        .empty-work {
          display: grid;
          height: 100%;
          place-content: center;
          justify-items: center;
          color: var(--color-text-muted);
          font-size: 13px;
        }
        .question-round {
          padding-bottom: 13px;
          .question-text {
            margin: 0 0 7px;
            padding: 8px 10px;
            border-left: 2px solid var(--color-primary);
            background: var(--color-panel-soft);
            white-space: pre-wrap;
            overflow-wrap: anywhere;
          }
          .answer-grid {
            display: grid;
            grid-template-columns: repeat(
              auto-fit,
              minmax(min(100%, 210px), 1fr)
            );
            align-items: start;
            gap: 7px;
            .answer-card {
              min-width: 0;
              border: 1px solid var(--color-line);
              border-radius: 5px;
              .answer-title {
                display: flex;
                justify-content: space-between;
                gap: 6px;
                padding: 6px 8px;
                border-bottom: 1px solid var(--color-line);
                background: var(--color-panel-soft);
                font-size: 12px;
              }
              .answer-state {
                color: var(--color-text-muted);
              }
              .answer-text {
                padding: 7px 9px;
                font-size: 13px;
                overflow-wrap: anywhere;
                :deep(p) {
                  margin: 0 0 7px;
                }
                :deep(pre) {
                  overflow: auto;
                  padding: 6px;
                  background: var(--color-panel-soft);
                }
              }
              .answer-wait,
              .answer-error {
                margin: 7px 8px;
                font-size: 12px;
              }
              .answer-wait {
                color: var(--color-text-muted);
              }
              .answer-error {
                color: var(--color-danger);
              }
              .answer-actions {
                display: flex;
                gap: 4px;
                padding: 4px 7px;
                button {
                  min-height: 25px;
                  font-size: 12px;
                }
              }
            }
          }
        }
      }
      .question-form {
        display: grid;
        gap: 5px;
        padding: 8px 10px;
        border-top: 1px solid var(--color-line);
        background: var(--color-panel-soft);

        textarea {
          min-height: 49px;
          max-height: 155px;
          resize: vertical;
          padding: 6px 8px;
          border: 1px solid var(--color-line);
          border-radius: 5px;
          background: var(--color-panel);
        }
        .followup-title,
        .composer-actions {
          display: flex;
          justify-content: space-between;
          align-items: center;
          gap: 5px;
          color: var(--color-text-muted);
          font-size: 12px;
        }
        .composer-actions .primary-action {
          border-color: var(--color-primary-solid);
          background: var(--color-primary-solid);
          color: white;
        }
      }
      .council-actions {
        p {
          margin: 0;
          overflow-wrap: anywhere;
        }
        .review-note {
          color: var(--color-warning);
        }
      }
    }
  }
}

.preset-form {
  display: grid;
  gap: 8px;

  label {
    display: grid;
    grid-template-columns: 96px minmax(0, 1fr);
    align-items: center;
    gap: 6px;
  }
  .preset-choice {
    display: flex;
  }
  .roster-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }
  .roster-row {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr) auto;
    gap: 6px;
  }
  .roster-hint {
    color: var(--color-text-muted);
    font-size: 12px;
  }
  input:not([type="checkbox"]),
  select,
  button {
    min-height: 30px;
    padding: 3px 7px;
    border: 1px solid var(--color-line);
    border-radius: 5px;
    background: var(--color-panel);
    color: var(--color-text);
    font: inherit;
  }
  p {
    margin: 0;
    color: var(--color-danger);
  }
  footer {
    display: flex;
    justify-content: flex-end;
    gap: 6px;
  }
}
</style>
