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
          aria-haspopup="dialog"
          @click="openConnectionStatus"
        >
          网页 AI 连接状态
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
              <CouncilCostume v-if="member.role" :role="member.role" />
              <input
                v-if="mode === 'consultation'"
                v-model="selected"
                type="checkbox"
                :aria-label="`选择 ${modelName(member.provider)}`"
                :value="member.id"
                :disabled="working || !isModelReady(member.provider)"
              />
              <span
                >{{
                  member.role
                    ? `${memberName(member.role, council ? council.protocol || 1 : councilVersion)} · `
                    : ""
                }}{{ modelName(member.provider) }}</span
              >
            </label>
            <div
              v-if="mode === 'council' && rosterDuties.length"
              class="duty-summary"
            >
              <span
                v-for="duty in rosterDuties.filter(
                  (item) => item.owner === member.role
                )"
                :key="duty.id"
                :title="duty.detail"
              >
                {{ duty.id === member.role ? "本职" : "兼任" }} ·
                {{ duty.name }}
              </span>
            </div>
            <div class="model-access">
              <span :class="{ online: memberStatus(member) === 'ready' }">
                {{ statusLabel(memberStatus(member)) }}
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
        <p
          v-else-if="
            mode === 'council' &&
            !council &&
            activePreset &&
            !validCouncilRoster(scopeMembers)
          "
          class="work-notice"
          role="status"
        >
          请编辑这个组织，重新分配旧版专项职位后开始议事。
        </p>
        <div
          class="transcript"
          :aria-label="mode === 'council' ? '议事记录' : '咨询记录'"
        >
          <div v-if="!turns.length" class="empty-work">
            <PanelTop :size="29" aria-hidden="true" />
            <p>{{ emptyMessage }}</p>
          </div>
          <div
            v-if="
              council?.protocol === councilVersion &&
              (council.revisions.length || council.ruling)
            "
            class="council-records"
          >
            <details v-if="council.revisions.length" class="council-record">
              <summary>历次调整（{{ council.revisions.length }}）</summary>
              <ul>
                <li v-for="(revision, index) in council.revisions" :key="index">
                  {{ revision.reason
                  }}{{
                    revision.version ? ` · 组织第 ${revision.version} 版` : ""
                  }}{{ revision.note ? ` · ${revision.note}` : "" }}
                </li>
              </ul>
            </details>
            <details v-if="council.ruling" class="council-record">
              <summary>
                {{
                  council.ruling.verdict === "approved"
                    ? "批准记录与执行交付物"
                    : "驳回记录"
                }}
              </summary>
              <p>
                {{ new Date(council.ruling.at).toLocaleString()
                }}{{ council.ruling.note ? ` · ${council.ruling.note}` : "" }}
              </p>
              <article
                v-for="result in council.execution.results"
                :key="result.id"
              >
                <p>
                  {{
                    council.ruling.tasks.find((task) => task.id === result.id)
                      ?.title
                  }}
                  · {{ result.status === "skipped" ? "已跳过" : "已提交" }}
                </p>
                <div
                  v-if="result.delivery"
                  v-html="renderMarkdown(result.delivery)"
                />
              </article>
            </details>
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
                    >{{
                      answer.role
                        ? `${memberName(answer.role, council ? council.protocol || 1 : councilVersion)} · `
                        : ""
                    }}{{ modelName(answer.provider) }}</span
                  >
                  <span class="answer-state">{{
                    answerLabel(answer.status)
                  }}</span>
                </header>
                <div
                  v-if="answer.text"
                  class="answer-text"
                  v-html="renderMarkdown(answer.document || answer.text)"
                />
                <p v-else-if="answer.status === 'running'" class="answer-wait">
                  正在等待网页回答…
                </p>
                <p v-if="answer.error" class="answer-error">
                  {{ answer.error }}
                </p>
                <footer
                  v-if="
                    answer.text || answer.binding || answer.status === 'running'
                  "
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
                    v-if="answer.binding?.sessionId"
                    type="button"
                    @click="openAnswerSession(answer)"
                  >
                    打开会话
                  </button>
                  <button
                    v-if="answer.binding?.sessionId && mode === 'consultation'"
                    type="button"
                    :disabled="
                      working ||
                      !connected ||
                      profile !== answer.binding.profile
                    "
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
          <template v-if="council.protocol === councilVersion">
            <ol class="council-steps" aria-label="议事流程">
              <li
                v-for="([id, label], index) in councilSteps"
                :key="id"
                :aria-current="id === council.stage ? 'step' : undefined"
                :class="{
                  completed:
                    index < activeStep &&
                    (id !== 'execution' ||
                      council.ruling?.verdict !== 'rejected'),
                  current: id === council.stage
                }"
              >
                {{ label
                }}{{
                  id === "execution" && council.ruling?.verdict === "rejected"
                    ? "（跳过）"
                    : ""
                }}
              </li>
            </ol>
            <p
              v-if="councilReview"
              :class="{ 'review-note': councilReview.verdict === 'revise' }"
            >
              {{
                councilReview.verdict === "pass" ? "门下审核通过" : "门下退回"
              }}
              · {{ councilReview.reason }}
            </p>
            <p v-if="council.stage === 'archived'">{{ archiveStatus }}</p>
            <label
              v-if="
                !working &&
                (council.stage === 'approval' ||
                  councilReview?.verdict === 'revise')
              "
              class="ruling-note"
            >
              裁决或修改意见
              <input v-model.trim="decisionNote" maxlength="2000" />
            </label>
            <div v-if="council.stage === 'execution'" class="execution-list">
              <details
                v-for="task in council.ruling.tasks"
                :key="task.id"
                class="execution-task"
              >
                <summary>
                  {{ task.title }} ·
                  {{ task.kind === "text" ? "文本交付物" : "外部执行" }} ·
                  {{
                    council.execution.results.some(
                      (result) => result.id === task.id
                    )
                      ? "已登记"
                      : "待执行"
                  }}
                </summary>
                <p>范围 {{ task.scope }}</p>
                <p>验收 {{ task.acceptance }}</p>
                <template
                  v-if="
                    !council.execution.results.some(
                      (result) => result.id === task.id
                    )
                  "
                >
                  <label v-if="task.kind === 'external'"
                    >实际交付物或执行日志
                    <textarea
                      v-model="executionNotes[task.id]"
                      rows="2"
                      maxlength="12000"
                      :disabled="working"
                    />
                  </label>
                  <button
                    type="button"
                    :disabled="
                      working ||
                      (task.kind === 'text'
                        ? !connected
                        : !executionNotes[task.id]?.trim())
                    "
                    @click="executeCouncilTask(task)"
                  >
                    {{
                      task.kind === "text" ? "授权并执行此项" : "提交执行记录"
                    }}
                  </button>
                  <button
                    type="button"
                    :disabled="working"
                    @click="skipCouncilTask(task)"
                  >
                    不执行此项
                  </button>
                </template>
              </details>
            </div>
            <div class="composer-actions">
              <span>{{
                council.paused ? "议事已暂停" : councilStages[council.stage]
              }}</span>
              <div class="council-buttons">
                <button v-if="working" type="button" @click="stopAll">
                  停止等待
                </button>
                <template v-else-if="council.paused">
                  <button type="button" @click="editPreset(council.presetId)">
                    编辑本次组织
                  </button>
                  <button
                    v-if="pendingRoster"
                    type="button"
                    class="primary-action"
                    @click="resumeCouncil(true)"
                  >
                    应用第 {{ pendingRoster.version }} 版并恢复
                  </button>
                  <button type="button" @click="resumeCouncil(false)">
                    恢复议事
                  </button>
                </template>
                <template v-else-if="council.stage === 'approval'">
                  <button type="button" @click="returnDecision">
                    退回修改
                  </button>
                  <button type="button" @click="rejectDecision">
                    驳回并归档
                  </button>
                  <button
                    v-if="councilReview?.verdict === 'pass'"
                    class="primary-action"
                    type="button"
                    @click="approveDecision"
                  >
                    批准议决书
                  </button>
                </template>
                <button
                  v-else-if="
                    council.stage === 'review' &&
                    councilReview?.verdict === 'revise'
                  "
                  type="button"
                  @click="returnDecision"
                >
                  按封驳意见修订
                </button>
                <button
                  v-else-if="council.stage === 'execution'"
                  type="button"
                  :disabled="!executionComplete"
                  @click="beginArchive"
                >
                  提交复核
                </button>
                <button
                  v-else-if="council.stage !== 'archived'"
                  class="primary-action"
                  type="button"
                  :disabled="!connected"
                  @click="continueCouncil"
                >
                  {{
                    council.stage === "review" &&
                    !council.artifacts.reviewChecks
                      ? "开始风险和合规复核"
                      : `执行${councilStages[council.stage]}`
                  }}
                </button>
                <button
                  v-if="
                    !working &&
                    council.stage === 'execution' &&
                    !executionComplete
                  "
                  type="button"
                  @click="skipRemainingCouncilTasks"
                >
                  跳过待执行项
                </button>
                <button
                  v-if="
                    !working &&
                    !council.paused &&
                    activeStep > 0 &&
                    activeStep < 9
                  "
                  type="button"
                  @click="pauseCouncil"
                >
                  暂停调整
                </button>
              </div>
            </div>
          </template>
          <p v-else>旧版议事记录 · {{ councilStages[council.stage] }}</p>
        </div>
        <form v-else class="question-form" @submit.prevent="sendQuestion">
          <div v-if="mode === 'council'" class="decree-fields">
            <label
              >目标
              <input
                v-model.trim="decreeGoal"
                maxlength="1200"
                placeholder="期望达成的结果"
            /></label>
            <label
              >约束
              <input
                v-model.trim="decreeConstraints"
                maxlength="1200"
                placeholder="范围、时间、资源等"
            /></label>
          </div>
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
                  ? "下旨立题"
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
      v-model="connectionStatusOpen"
      title="网页 AI 连接状态"
      width="480px"
      append-to-body
    >
      <div class="connection-status">
        <div class="connection-status-header">
          <div>
            <span>{{ activeProfile?.name || "尚未选择 Chrome 配置" }}</span>
            <span class="connection-summary" aria-live="polite">
              {{
                connected
                  ? `${onlineModelCount}/${models.length} 个模型就绪`
                  : "智枢扩展未连接"
              }}
            </span>
          </div>
          <button
            type="button"
            :disabled="refreshing || opening"
            @click="refresh"
          >
            <RefreshCw :size="14" aria-hidden="true" />{{
              refreshing ? "正在检查…" : "刷新状态"
            }}
          </button>
        </div>
        <p class="connection-hint">连接状态取自智枢专用的 Chrome 窗口。</p>
        <ul class="connection-status-list">
          <li
            v-for="model in models"
            :key="model.id"
            class="connection-status-row"
          >
            <label class="connection-choice">
              <input
                v-model="connectionProviders"
                type="checkbox"
                :value="model.id"
                :disabled="opening"
              />
              {{ model.name }}
            </label>
            <span
              class="connection-state"
              :class="{ ready: isModelReady(model.id) }"
            >
              {{ statusLabel(modelStatus(model.id)) }}
            </span>
          </li>
        </ul>
        <footer class="connection-actions">
          <button
            type="button"
            :disabled="!connected || opening || !connectionProviders.length"
            @click="openConnectionPages"
          >
            <ExternalLink :size="14" aria-hidden="true" />打开所选网页
          </button>
        </footer>
        <p v-if="connectionStatusError" role="alert">
          {{ connectionStatusError }}
        </p>
      </div>
    </ElDialog>
    <ElDialog
      :model-value="Boolean(presetDraft)"
      title="编辑组织"
      width="520px"
      append-to-body
      @close="presetDraft = null"
    >
      <form
        v-if="presetDraft"
        class="preset-form"
        :inert="savingPreset"
        @submit.prevent="savePreset"
      >
        <label for="zhishu-organization-name"
          >组织名称<input
            id="zhishu-organization-name"
            v-model.trim="presetDraft.name"
            required
            maxlength="64"
        /></label>
        <div class="model-picker">
          <div v-for="model in models" :key="model.id" class="picker-row">
            <label v-if="mode === 'consultation'" class="preset-choice">
              <input
                v-model="presetDraft.providers"
                type="checkbox"
                :value="model.id"
                :disabled="
                  !isModelReady(model.id) &&
                  !presetDraft.providers.includes(model.id)
                "
              />
              {{ model.name }}
            </label>
            <span v-else>{{ model.name }}</span>
            <span :class="{ 'picker-ready': isModelReady(model.id) }">{{
              statusLabel(modelStatus(model.id))
            }}</span>
            <button
              v-if="!isModelReady(model.id)"
              type="button"
              :disabled="!connected || opening"
              @click="openModelPage(model.id)"
            >
              打开网页
            </button>
          </div>
          <button
            type="button"
            :disabled="refreshing || opening"
            @click="refresh"
          >
            刷新模型状态
          </button>
        </div>
        <template v-if="mode === 'council'">
          <div class="roster-header">
            <label>
              人数
              <select
                aria-label="官员人数"
                :value="presetDraft.members.length"
                @change="setOfficerCount(Number($event.target.value))"
              >
                <option
                  v-for="count in [3, 4, 5, 6, 7, 8, 9]"
                  :key="count"
                  :value="count"
                >
                  {{ count }} 人
                </option>
              </select>
            </label>
            <span>职能覆盖 {{ draftDuties.length }}/9</span>
            <button
              type="button"
              :disabled="presetDraft.members.length >= 9"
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
            <CouncilCostume :role="member.role" />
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
              <option
                v-for="model in models"
                :key="model.id"
                :value="model.id"
                :disabled="!isModelReady(model.id)"
              >
                {{ model.name }} · {{ statusLabel(modelStatus(model.id)) }}
              </option>
            </select>
            <button
              type="button"
              :aria-label="`移除第 ${index + 1} 名官员`"
              :disabled="
                presetDraft.members.length <= 3 ||
                councilRoles.some(
                  (role) => role.id === member.role && role.required
                )
              "
              @click="presetDraft.members.splice(index, 1)"
            >
              移除
            </button>
            <div class="roster-duties">
              <span
                v-for="duty in draftDuties.filter(
                  (item) => item.owner === member.role
                )"
                :key="duty.id"
              >
                {{ duty.id === member.role ? "本职" : "兼任" }} ·
                {{ duty.name }}
              </span>
            </div>
          </div>
          <p class="roster-hint">
            可安排 3–9
            名官员，缺席的六部职责自动由三省兼任。每个席位使用独立会话。
          </p>
        </template>
        <p v-if="presetError" role="alert">{{ presetError }}</p>
        <footer>
          <button
            v-if="presetDraft.id && !council"
            type="button"
            @click="deletePreset"
          >
            删除组织
          </button>
          <button
            v-if="presetDraft.id && !council"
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
          <button type="submit" :disabled="savingPreset">
            {{ savingPreset ? "正在核对模型状态…" : "保存组织" }}
          </button>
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
  advanceCouncil,
  assignDuties,
  councilArtifactText,
  councilMessages,
  councilRoles,
  councilStages,
  councilSteps,
  councilVersion,
  memberName,
  readCouncilArtifact,
  validCouncilRoster
} from "./council"
import { loadCouncilRecords, saveCouncilRecord } from "./council-records"
import CouncilCostume from "./CouncilCostume.vue"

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
const modelStates = ref({})
const connectionStatusOpen = ref(false)
const connectionStatusError = ref("")
const connectionProviders = ref([])
const openedTabs = new Map()
const selected = ref([])
const activeId = ref(crypto.randomUUID())
const mode = ref("consultation")
const records = ref([])
const presets = ref([])
const presetId = ref("")
const presetDraft = ref(null)
const presetError = ref("")
const savingPreset = ref(false)
const council = ref(null)
const decreeGoal = ref("")
const decreeConstraints = ref("")
const decisionNote = ref("")
const executionNotes = ref({})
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
const onlineModelCount = computed(
  () => models.filter((model) => isModelReady(model.id)).length
)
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
const rosterDuties = computed(() =>
  council.value ? council.value.duties || [] : assignDuties(scopeMembers.value)
)
const draftDuties = computed(() =>
  assignDuties(presetDraft.value?.members || [])
)
const councilReview = computed(() => council.value?.artifacts?.review?.critic)
const activeStep = computed(() =>
  council.value?.stage === "archived"
    ? councilSteps.length
    : councilSteps.findIndex(([id]) => id === council.value?.stage)
)
const pendingRoster = computed(() => {
  const session = council.value
  if (!session?.paused) return null
  const preset = currentPresets.value.find(
    (item) => item.id === session.presetId
  )
  return preset?.version > session.presetVersion &&
    validCouncilRoster(preset.members)
    ? preset
    : null
})
const executionComplete = computed(() => {
  const session = council.value
  return session?.ruling?.tasks.every((task) =>
    session.execution.results.some((result) => result.id === task.id)
  )
})
const archiveStatus = computed(() => {
  const session = council.value
  if (session?.ruling?.verdict === "rejected") return "议题已驳回并归档。"
  const review = Object.values(session?.artifacts?.archive || {})
  if (review.some((item) => item.verdict === "incomplete"))
    return "已归档。复核报告列出了待补验收项。"
  return "已完成复核归档。"
})
const selectedMembers = computed(() =>
  scopeMembers.value.filter((member) => selected.value.includes(member.id))
)
const readyMembers = computed(() =>
  selectedMembers.value.filter((member) => isModelReady(member.provider))
)
const canSend = computed(
  () =>
    connected.value &&
    !working.value &&
    !opening.value &&
    Boolean(question.value.trim()) &&
    (mode.value === "council"
      ? validCouncilRoster(scopeMembers.value) &&
        scopeMembers.value.every((member) => isModelReady(member.provider))
      : followup.value
        ? followup.value.binding.profile === profile.value
        : selectedMembers.value.length > 0 &&
          readyMembers.value.length === selectedMembers.value.length)
)
const emptyMessage = computed(() => {
  if (!connected.value) return "连接 Chrome，并打开你要使用的 AI 网页。"
  if (mode.value === "council")
    return "选择官员组织并输入议题，智枢会在连接窗口中为每名官员开启新会话。"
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
      disconnected: "扩展未连接",
      closed: "网页未打开",
      checking: "检查中",
      "login-required": "请在网页登录",
      unavailable: "网页不可用"
    }[status] || "待探测"
  )
}

function modelStatus(provider) {
  return connected.value ? modelStates.value[provider] : "disconnected"
}

function isModelReady(provider) {
  return modelStatus(provider) === "ready"
}

function memberStatus(member) {
  if (connected.value && member.binding) return states.value[member.id]?.status
  return modelStatus(member.provider)
}

async function fetchModelStates(profileId, providers) {
  if (!providers.length) return {}
  const result = await browser("web-status", {
    profile: profileId,
    availabilityOnly: true,
    members: providers.map((provider) => ({ id: provider, provider }))
  })
  return Object.fromEntries(result.map((item) => [item.provider, item.status]))
}

function openConnectionStatus() {
  connectionStatusError.value = ""
  connectionProviders.value = []
  connectionStatusOpen.value = true
  void refresh()
}

function openConnectionPages() {
  // 连接窗口只打开本次勾选的站点，不给组织席位分配标签页。
  return openModels(
    connectionProviders.value.map((provider) => ({ id: provider, provider })),
    false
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
    if (!connected.value) {
      states.value = {}
      modelStates.value = {}
      selected.value = []
      connectionStatusError.value = ""
      return
    }
    const current = profile.value
    const members = scopeMembers.value
    const providers =
      presetDraft.value || connectionStatusOpen.value
        ? models.map((model) => model.id)
        : [...new Set(members.map((member) => member.provider))]
    const [result, availability] = await Promise.all([
      members.length
        ? browser("web-status", {
            profile: current,
            members: members.map(({ id, provider, binding }) => ({
              id,
              provider,
              tabId:
                binding?.tabId || openedTabs.get(id) || states.value[id]?.tabId,
              sessionId: binding?.sessionId
            }))
          })
        : [],
      fetchModelStates(current, providers)
    ])
    if (disposed || current !== profile.value) return
    modelStates.value = availability
    connectionStatusError.value = ""
    if (members === scopeMembers.value) {
      states.value = Object.fromEntries(
        result.map((item) => [item.memberId, item])
      )
      selected.value = selectedMembers.value
        .filter((member) => isModelReady(member.provider))
        .map((member) => member.id)
    }
  } catch (error) {
    if (!disposed) {
      modelStates.value = {}
      states.value = {}
      selected.value = []
      if (connectionStatusOpen.value)
        connectionStatusError.value = String(error?.message || error)
      else notice.value = String(error?.message || error)
    }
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

function openModelPage(provider) {
  // 状态列表只有模型标识，打开网页时明确传入扩展使用的 provider。
  return openModels([{ id: provider, provider }], false)
}

async function openModels(members, trackSeats = true) {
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
        sessionId: member.binding?.sessionId,
        tabId: trackSeats ? reserved.get(member.id) : undefined,
        excludeTabIds: trackSeats
          ? [...reserved]
              .filter(([id, tab]) => id !== member.id && tab)
              .map(([, tab]) => tab)
          : []
      })
      if (trackSeats) {
        reserved.set(member.id, tabId)
        openedTabs.set(member.id, tabId)
      }
    }
    await refresh()
  } catch (error) {
    if (connectionStatusOpen.value)
      connectionStatusError.value = String(error?.message || error)
    else if (presetDraft.value)
      presetError.value = String(error?.message || error)
    else notice.value = String(error?.message || error)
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
  decreeGoal.value = ""
  decreeConstraints.value = ""
  decisionNote.value = ""
  executionNotes.value = {}
  selected.value = []
  notice.value = ""
  composer.value?.focus()
}

function selectSession(item) {
  activeId.value = item.id
  turns.value = JSON.parse(JSON.stringify(item.turns))
  council.value = item.council ? JSON.parse(JSON.stringify(item.council)) : null
  decisionNote.value = ""
  executionNotes.value = {}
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
  if (!turns.value.length && !council.value) return
  const id = activeId.value
  const title = (council.value?.issue || turns.value[0].question).slice(0, 48)
  const previousVersion =
    records.value.find((item) => item.id === id)?.storageVersion || 0
  const current = JSON.parse(
    JSON.stringify({
      id,
      title,
      mode: mode.value,
      turns: council.value ? turns.value : turns.value.slice(-20),
      council: council.value,
      updatedAt: Date.now(),
      storageVersion: previousVersion + 1
    })
  )
  let consultationCount = 0
  const retained = [
    current,
    ...records.value.filter((item) => item.id !== id)
  ].filter((item) => item.council || ++consultationCount <= 20)
  records.value = retained
  if (current.council?.protocol === councilVersion) {
    void saveCouncilRecord(current, previousVersion).catch((error) => {
      if (!disposed && activeId.value === id)
        notice.value =
          error?.message || "史馆保存失败，本次议事仍可在页面查看。"
    })
    return
  }
  try {
    localStorage.setItem(
      historyKey,
      JSON.stringify(
        retained.filter((item) => item.council?.protocol !== councilVersion)
      )
    )
  } catch {
    notice.value = "本地记录保存失败，本次议事仍可在页面查看。"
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
      councilRoles.slice(0, 5).map((role) => ({
        role: role.id,
        provider: ""
      }))
    ).map((member) => ({
      ...member,
      role: councilRoles.some((role) => role.id === member.role)
        ? member.role
        : "",
      id: crypto.randomUUID()
    })),
    providers: existing?.providers?.slice() || []
  }
  void refresh()
}

function addOfficer() {
  const members = presetDraft.value.members
  const next = councilRoles.find(
    (role) => !members.some((member) => member.role === role.id)
  )
  if (members.length < councilRoles.length && next) {
    members.push({ id: crypto.randomUUID(), role: next.id, provider: "" })
  }
}

function setOfficerCount(count) {
  const members = presetDraft.value.members
  while (members.length < count) {
    const previous = members.length
    addOfficer()
    if (members.length === previous) break
  }
  while (members.length > count) {
    // 缩编优先移除最后一个专项席位，已有核心官员设置始终保留。
    const index = members.findLastIndex(
      (member) =>
        !councilRoles.some((role) => role.id === member.role && role.required)
    )
    if (index === -1) break
    members.splice(index, 1)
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

async function savePreset() {
  const draft = presetDraft.value
  if (!draft?.name || savingPreset.value) return
  const members = draft.members.map(({ role, provider }) => ({
    role,
    provider
  }))
  if (mode.value === "council") {
    if (
      !validCouncilRoster(members) ||
      members.some(
        (member) => !models.some((model) => model.id === member.provider)
      )
    ) {
      presetError.value =
        "请为 3–9 个不同职位绑定模型，并保留中书令、侍中、尚书令。"
      return
    }
  } else if (!draft.providers.length) {
    presetError.value = "请至少选择一个模型。"
    return
  }
  const previous = currentPresets.value.find((item) => item.id === draft.id)
  // 保存前只复核新绑定，已有离线席位仍可被编辑或移除。
  const changed =
    mode.value === "council"
      ? members
          .filter(
            (member) =>
              !previous?.members.some(
                (item) =>
                  item.role === member.role && item.provider === member.provider
              )
          )
          .map((member) => member.provider)
      : draft.providers.filter(
          (provider) => !previous?.providers.includes(provider)
        )
  const changedProviders = [...new Set(changed)]
  if (changedProviders.length) {
    if (!connected.value) {
      presetError.value = "请连接智枢扩展后添加在线模型。"
      return
    }
    savingPreset.value = true
    try {
      const profileId = profile.value
      const availability = await fetchModelStates(profileId, changedProviders)
      if (
        draft !== presetDraft.value ||
        profileId !== profile.value ||
        disposed
      )
        return
      modelStates.value = { ...modelStates.value, ...availability }
      const offline = changedProviders.filter(
        (provider) => availability[provider] !== "ready"
      )
      if (offline.length) {
        presetError.value = `请先让这些模型就绪再保存：${offline.map(modelName).join("、")}。`
        return
      }
    } catch (error) {
      if (draft === presetDraft.value)
        presetError.value = String(error?.message || error)
      return
    } finally {
      savingPreset.value = false
    }
  }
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
    if (council.value?.paused) {
      notice.value = `组织第 ${item.version} 版已保存，确认应用后将重新立题。`
    } else {
      presetId.value = item.id
      choosePreset()
    }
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

async function openAnswerSession(answer) {
  try {
    await browser("web-open", {
      profile: answer.binding.profile,
      provider: answer.provider,
      sessionId: answer.binding.sessionId
    })
  } catch (error) {
    notice.value = String(error?.message || error)
  }
}

function prepareFollowup(answer) {
  if (profile.value !== answer.binding.profile) {
    notice.value = "请切换到本任务使用的 Chrome 配置后追问。"
    return
  }
  if (!connected.value) return
  followup.value = answer
  notice.value = ""
  composer.value?.focus()
}

async function sendQuestion() {
  if (!canSend.value) return
  const text = question.value
  if (mode.value === "council") {
    const preset = activePreset.value
    if (!preset || !validCouncilRoster(preset.members)) return
    const decree = {
      issue: text.trim(),
      goal: decreeGoal.value,
      constraints: decreeConstraints.value
    }
    council.value = {
      protocol: councilVersion,
      issue: text,
      decree,
      taskId: crypto.randomUUID(),
      presetId: preset.id,
      presetVersion: preset.version,
      members: preset.members.map((member) => ({ ...member, binding: null })),
      duties: assignDuties(preset.members),
      stage: "framing",
      stageOutputs: {},
      artifacts: { decree },
      revisions: [],
      execution: { results: [] }
    }
    question.value = ""
    saveHistory()
    await continueCouncil()
    return
  }
  const messages = followup.value
    ? [
        {
          provider: followup.value.provider,
          text,
          binding: followup.value.binding
        }
      ]
    : selectedMembers.value.map(({ provider }) => ({ provider, text }))
  notice.value = ""
  working.value = true
  question.value = ""
  followup.value = null
  try {
    await runRound(text, messages)
  } finally {
    finishRound()
  }
}

async function runRound(
  title,
  messages,
  stage,
  taskId = messages[0]?.binding?.taskId || crypto.randomUUID()
) {
  const profileId = profile.value
  const answers = messages.map(({ provider, role, binding }) => ({
    id: crypto.randomUUID(),
    provider,
    role,
    text: "",
    error: "",
    status: "running",
    binding: binding ? { ...binding } : null
  }))
  turns.value.push({ id: crypto.randomUUID(), question: title, stage, answers })
  const turn = turns.value.at(-1)
  await Promise.all(
    turn.answers.map(async (answer, index) => {
      activeRequests.set(answer.id, { answer, profile: profileId })
      try {
        const memberId = answer.role || answer.provider
        const result = await browser("web-send", {
          ...answer.binding,
          profile: profileId,
          taskId,
          startNew: !answer.binding,
          tabId:
            answer.binding?.tabId ||
            openedTabs.get(memberId) ||
            states.value[memberId]?.tabId,
          provider: answer.provider,
          requestId: answer.id,
          text: messages[index].text
        })
        if (!result.session?.sessionId)
          throw new Error("网页未返回任务会话，请重新加载智枢扩展")
        answer.binding = { ...result.session, profile: profileId }
        answer.text = result.text
        answer.status = "done"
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
  if (
    session?.protocol !== councilVersion ||
    session.paused ||
    working.value ||
    !connected.value
  )
    return
  const scheduled = councilMessages(session)
  const messages = scheduled.filter((item) => !session.stageOutputs[item.role])
  if (!messages.length) return
  if (
    messages.some(({ binding }) => binding && binding.profile !== profile.value)
  ) {
    notice.value = "请切换到本任务使用的 Chrome 配置后继续议事。"
    return
  }
  working.value = true
  notice.value = ""
  try {
    const answers = await runRound(
      session.issue,
      messages,
      session.stage,
      session.taskId
    )
    for (const [index, answer] of answers.entries()) {
      if (answer.status !== "done") continue
      const member = session.members.find((item) => item.role === answer.role)
      member.binding = { ...answer.binding }
      try {
        session.stageOutputs[answer.role] = readCouncilArtifact(
          session,
          messages[index],
          answer.text
        )
        answer.document = councilArtifactText(session.stageOutputs[answer.role])
      } catch (error) {
        answer.status = "error"
        answer.error = String(error?.message || error)
      }
    }
    if (scheduled.some((item) => !session.stageOutputs[item.role])) {
      notice.value = "本环节有产物待提交。再次执行将只联系待提交的官员。"
      return
    }
    advanceCouncil(session, scheduled[0].phase)
    if (session.stage === "archived") session.archivedAt = Date.now()
  } catch (error) {
    notice.value = String(error?.message || error)
  } finally {
    finishRound()
  }
}

function pauseCouncil() {
  const session = council.value
  if (!session || working.value) return
  session.paused = true
  saveHistory()
}

function resumeCouncil(applyVersion) {
  const session = council.value
  if (!session?.paused || working.value) return
  if (applyVersion) {
    const preset = pendingRoster.value
    if (!preset) return
    session.revisions.push({
      reason: "调整官员组织",
      version: session.presetVersion,
      stage: session.stage,
      members: session.members,
      duties: session.duties,
      artifacts: session.artifacts,
      pending: session.stageOutputs
    })
    session.presetVersion = preset.version
    session.members = preset.members.map((member) => ({
      ...member,
      binding: null
    }))
    session.duties = assignDuties(session.members)
    session.stage = "framing"
    session.stageOutputs = {}
    session.artifacts = { decree: session.decree }
    notice.value = `已应用第 ${preset.version} 版组织，可以重新立题。`
  }
  session.paused = false
  saveHistory()
  void refresh()
}

function returnDecision() {
  const session = council.value
  if (
    !session ||
    working.value ||
    !["approval", "review"].includes(session.stage)
  )
    return
  const { deliberation, reviewChecks, review, planning, decision } =
    session.artifacts
  session.revisions.push({
    reason: "退回修改",
    note: decisionNote.value,
    deliberation,
    reviewChecks,
    review,
    planning,
    decision
  })
  session.revisionNotes = {
    user: decisionNote.value,
    reviewer: review?.critic?.reason
  }
  for (const key of [
    "deliberation",
    "reviewChecks",
    "review",
    "planning",
    "decision"
  ])
    delete session.artifacts[key]
  session.stage = "deliberation"
  session.stageOutputs = {}
  decisionNote.value = ""
  saveHistory()
}

function approveDecision() {
  const session = council.value
  if (
    session?.stage !== "approval" ||
    councilReview.value?.verdict !== "pass" ||
    working.value
  )
    return
  session.ruling = {
    verdict: "approved",
    at: Date.now(),
    note: decisionNote.value,
    version: session.presetVersion,
    decision: session.artifacts.decision.chair,
    tasks: session.artifacts.planning.planner.tasks.map((task) => ({ ...task }))
  }
  session.artifacts.approval = {
    verdict: session.ruling.verdict,
    at: session.ruling.at,
    note: session.ruling.note
  }
  session.stage = "execution"
  decisionNote.value = ""
  saveHistory()
}

function rejectDecision() {
  const session = council.value
  if (session?.stage !== "approval" || working.value) return
  session.ruling = {
    verdict: "rejected",
    at: Date.now(),
    note: decisionNote.value,
    decision: session.artifacts.decision.chair
  }
  session.artifacts.approval = session.ruling
  session.artifacts.archive = { reason: "用户驳回议决书，议事结束" }
  session.archivedAt = Date.now()
  session.stage = "archived"
  decisionNote.value = ""
  saveHistory()
}

async function executeCouncilTask(task) {
  const session = council.value
  if (
    session?.stage !== "execution" ||
    session.ruling?.verdict !== "approved" ||
    working.value ||
    !session.ruling.tasks.includes(task) ||
    session.execution.results.some((result) => result.id === task.id)
  )
    return
  if (task.kind === "external") {
    const delivery = executionNotes.value[task.id]?.trim()
    if (!delivery) return
    session.execution.results.push({
      id: task.id,
      status: "delivered",
      by: "user",
      at: Date.now(),
      delivery
    })
    saveHistory()
    return
  }
  session.execution.authorized ??= []
  session.execution.authorized.push({ id: task.id, at: Date.now() })
  session.execution.activeId = task.id
  await continueCouncil()
}

function skipCouncilTask(task) {
  const session = council.value
  if (
    session?.stage !== "execution" ||
    working.value ||
    session.execution.results.some((result) => result.id === task.id)
  )
    return
  session.execution.results.push({
    id: task.id,
    status: "skipped",
    by: "user",
    at: Date.now()
  })
  session.execution.activeId = null
  saveHistory()
}

function beginArchive() {
  const session = council.value
  if (
    session?.stage !== "execution" ||
    !executionComplete.value ||
    working.value
  )
    return
  session.artifacts.execution = session.execution.results.map((result) => ({
    ...result
  }))
  session.stage = "archive"
  saveHistory()
}

function skipRemainingCouncilTasks() {
  const session = council.value
  if (session?.stage !== "execution" || working.value) return
  const recorded = new Set(session.execution.results.map((result) => result.id))
  for (const task of session.ruling.tasks) {
    if (!recorded.has(task.id)) {
      session.execution.results.push({
        id: task.id,
        status: "skipped",
        by: "user",
        at: Date.now()
      })
    }
  }
  session.execution.activeId = null
  beginArchive()
}

async function stopAnswer(answer) {
  try {
    await browser("web-stop", {
      profile: activeRequests.get(answer.id)?.profile || profile.value,
      requestId: answer.id
    })
  } catch (error) {
    if (!disposed) notice.value = String(error?.message || error)
  }
}

function stopAll() {
  for (const { answer } of activeRequests.values()) void stopAnswer(answer)
}

async function copyAnswer(text) {
  try {
    await navigator.clipboard.writeText(text)
  } catch {
    notice.value = "无法访问剪贴板，可手动选中回答复制。"
  }
}

watch(profile, () => {
  modelStates.value = {}
  connectionProviders.value = []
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
  void loadCouncilRecords()
    .then((saved) => {
      if (disposed) return
      const existingIds = new Set(records.value.map((item) => item.id))
      records.value = [
        ...records.value,
        ...saved.filter((item) => !existingIds.has(item.id))
      ].sort((a, b) => (b.updatedAt || 0) - (a.updatedAt || 0))
    })
    .catch(() => {
      if (!disposed) notice.value = "史馆读取失败，请重试打开智枢。"
    })
  try {
    unlisten = await subscribeReady(
      "zhishu:web-progress",
      ({ requestId, data }) => {
        const answer = activeRequests.get(requestId)?.answer
        if (answer && typeof data?.text === "string") answer.text = data.text
      }
    )
    if (disposed) {
      unlisten()
      return
    }
    void refresh()
    interval = setInterval(() => {
      if ((!working.value || connectionStatusOpen.value) && !document.hidden)
        void refresh()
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
          .duty-summary {
            display: flex;
            flex-wrap: wrap;
            gap: 2px 6px;
            color: var(--color-text-muted);
            font-size: 11px;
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
        .council-records {
          display: grid;
          gap: 4px;
          margin-bottom: 10px;
          .council-record {
            padding: 4px 7px;
            border: 1px solid var(--color-line);
            border-radius: 4px;
            background: var(--color-panel-soft);
            summary {
              cursor: pointer;
            }
            p {
              margin: 4px 0;
              overflow-wrap: anywhere;
            }
            article {
              padding-top: 3px;
              border-top: 1px solid var(--color-line);
            }
          }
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
        .decree-fields {
          display: grid;
          grid-template-columns: repeat(2, minmax(0, 1fr));
          gap: 6px;
          label {
            display: flex;
            align-items: center;
            gap: 5px;
          }
          input {
            min-width: 0;
            flex: 1;
            padding: 3px 6px;
            border: 1px solid var(--color-line);
            border-radius: 5px;
            background: var(--color-panel);
          }
        }
      }
      .council-actions {
        max-height: 45%;
        overflow: auto;
        p {
          margin: 0;
          overflow-wrap: anywhere;
        }
        .review-note {
          color: var(--color-warning);
        }
        .council-steps {
          display: flex;
          flex-wrap: wrap;
          gap: 3px 5px;
          padding: 0;
          margin: 0;
          list-style: none;
          li {
            padding: 2px 4px;
            border-radius: 4px;
            color: var(--color-text-muted);
            font-size: 11px;
          }
          .completed {
            color: var(--color-success);
          }
          .current {
            color: var(--color-primary);
            background: var(--color-primary-soft);
          }
        }
        .ruling-note {
          display: flex;
          align-items: center;
          gap: 6px;
          input {
            min-width: 0;
            flex: 1;
            padding: 3px 6px;
            border: 1px solid var(--color-line);
            border-radius: 5px;
            background: var(--color-panel);
          }
        }
        .execution-list {
          display: grid;
          gap: 4px;
          .execution-task {
            padding: 4px 6px;
            border: 1px solid var(--color-line);
            border-radius: 4px;
            background: var(--color-panel);
            summary {
              cursor: pointer;
            }
            label {
              display: grid;
              margin: 4px 0;
            }
            button {
              margin: 4px 4px 0 0;
            }
          }
        }
        .composer-actions {
          align-items: flex-start;
          .council-buttons {
            display: flex;
            flex-wrap: wrap;
            gap: 4px;
            justify-content: flex-end;
          }
        }
      }
    }
  }
}

.connection-status {
  display: grid;
  gap: 8px;
  color: var(--color-text);

  button {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 3px 7px;
    border: 1px solid var(--color-line);
    border-radius: 5px;
    background: var(--color-panel);
    color: var(--color-text);
    font: inherit;
    cursor: pointer;
    &:disabled {
      opacity: 0.55;
      cursor: default;
    }
  }
  .connection-status-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    .connection-summary {
      display: block;
      color: var(--color-text-muted);
      font-size: 12px;
    }
  }
  .connection-hint {
    margin: 0;
    color: var(--color-text-muted);
    font-size: 12px;
  }
  .connection-status-list {
    margin: 0;
    padding: 0;
    list-style: none;
    border-top: 1px solid var(--color-line);

    .connection-status-row {
      display: grid;
      grid-template-columns: minmax(0, 1fr) minmax(90px, 1fr);
      align-items: center;
      gap: 8px;
      min-height: 36px;
      border-bottom: 1px solid var(--color-line);

      .connection-choice {
        display: inline-flex;
        align-items: center;
        gap: 8px;

        input {
          margin: 0;
        }
      }
      .connection-state {
        color: var(--color-text-muted);
        font-size: 12px;
        &.ready {
          color: var(--color-success);
        }
      }
    }
  }
  .connection-actions {
    display: flex;
    justify-content: flex-end;
  }
  p {
    margin: 0;
    color: var(--color-danger);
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
  .model-picker {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 4px 8px;
    margin-bottom: 4px;

    .picker-row {
      display: flex;
      min-width: 0;
      align-items: center;
      flex-wrap: wrap;
      gap: 3px 6px;
      color: var(--color-text-muted);
      font-size: 12px;

      .preset-choice,
      span:first-child {
        color: var(--color-text);
      }
      .picker-ready {
        color: var(--color-success);
      }
      button {
        min-height: 23px;
      }
    }
    > button {
      justify-self: start;
      grid-column: 1 / -1;
    }
  }
  .roster-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    label {
      display: flex;
    }
  }
  .roster-row {
    display: grid;
    grid-template-columns: 24px minmax(0, 1fr) minmax(0, 1fr) auto;
    align-items: center;
    gap: 6px;
    .roster-duties {
      display: flex;
      flex-wrap: wrap;
      grid-column: 1 / -1;
      gap: 3px 7px;
      color: var(--color-text-muted);
      font-size: 12px;
    }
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
