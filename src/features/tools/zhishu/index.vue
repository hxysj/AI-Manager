<template>
  <section class="zhishu-workspace">
    <aside class="sidebar" aria-label="智枢工作区">
      <template v-for="item in pages" :key="item.id">
        <div v-if="item.group" class="side-caption">{{ item.group }}</div>
        <button
          type="button"
          class="nav-item"
          :class="{ active: page === item.id }"
          :title="item.label"
          :aria-label="item.label"
          :aria-current="page === item.id ? 'page' : undefined"
          :disabled="working || opening || linking"
          @click="openWorkspacePage(item.id)"
        >
          <span class="nav-icon" aria-hidden="true">{{ item.icon }}</span>
          <span class="nav-label">{{ item.label }}</span>
          <span v-if="item.id === 'council'" class="nav-count"
            >{{ councilSeatCount }}人</span
          >
          <span v-if="item.id === 'archive'" class="nav-count">{{
            councilRecordCount
          }}</span>
          <span v-if="item.id === 'execution'" class="nav-count">{{
            pendingExecutionCount
          }}</span>
        </button>
      </template>
      <button
        class="nav-bottom"
        type="button"
        aria-label="网页 AI 连接状态"
        :disabled="working || opening || linking"
        @click="openWorkspacePage('connections')"
      >
        <span class="connection-mini"
          ><span
            ><i class="dot" :class="{ off: !connected }" />网页 AI 连接</span
          >{{ onlineModelCount }}/{{ models.length }}</span
        >
      </button>
    </aside>

    <main
      class="main"
      :class="{ academy: page === 'consultation' }"
      :aria-label="activePage.label"
    >
      <header v-if="page !== 'execution'" class="page-head">
        <div v-if="isWorkPage" class="row preset-toolbar">
          <span
            v-if="mode === 'consultation'"
            class="academy-seal"
            aria-hidden="true"
            >贤</span
          >
          <div class="row preset-group">
            <select
              id="zhishu-preset"
              class="org-select"
              v-model="presetId"
              :aria-label="mode === 'consultation' ? '咨询组合' : '官员组合'"
              :disabled="working || opening || Boolean(council)"
              @change="choosePreset"
            >
              <option :value="defaultPresetId">默认组</option>
              <option v-if="council && !activePreset" :value="presetId">
                本次议事（组合已删除）
              </option>
              <option
                v-for="preset in currentPresets"
                :key="preset.id"
                :value="preset.id"
              >
                {{ preset.name }}
              </option>
            </select>
            <button
              class="btn small"
              type="button"
              :disabled="working || opening || Boolean(council)"
              @click="editPreset()"
            >
              新建组合
            </button>
            <button
              v-if="
                presetId !== defaultPresetId && activePreset && !council?.paused
              "
              class="btn small"
              type="button"
              :disabled="working || opening"
              @click="editPreset(presetId)"
            >
              编辑组合
            </button>
            <button
              v-if="scopeMembers.length"
              class="btn small"
              type="button"
              :disabled="!connected || working || opening"
              @click="openModels(scopeMembers)"
            >
              打开组合网页
            </button>
            <span v-if="mode === 'council'" class="pill ok">
              职能 {{ rosterDuties.length }}/9
            </span>
          </div>
        </div>
        <div v-if="isWorkPage" class="head-actions">
          <template v-if="mode === 'consultation'">
            <button
              class="btn small"
              type="button"
              :aria-pressed="Boolean(comparedTurn)"
              :disabled="!turns.length"
              @click="comparisonId = comparedTurn ? '' : turns.at(-1).id"
            >
              <Scale :size="14" aria-hidden="true" />策论比勘
            </button>
            <button
              class="btn small"
              type="button"
              :disabled="
                working ||
                opening ||
                linking ||
                (!question.trim() && !turns.length)
              "
              @click="presentConsultation"
            >
              转呈政事堂<ArrowUpRight :size="14" aria-hidden="true" />
            </button>
          </template>
          <button
            type="button"
            class="btn small"
            :class="{ 'academy-primary': mode === 'consultation' }"
            :disabled="working || opening"
            @click="newSession"
          >
            <Plus :size="15" aria-hidden="true" />{{
              mode === "council" ? "新议题" : "新策问"
            }}
          </button>
        </div>
        <div v-else-if="page === 'connections'" class="head-actions">
          <template v-if="presets.length">
            <select
              v-model="connectionPresetId"
              class="org-select"
              aria-label="选择要打开的组合"
              :disabled="opening"
            >
              <option value="" disabled>选择已保存的组合</option>
              <option v-for="item in presets" :key="item.id" :value="item.id">
                {{ item.name }} ·
                {{ item.mode === "council" ? "政事堂" : "集贤院" }}
              </option>
            </select>
            <button
              class="btn small"
              type="button"
              :disabled="!connected || opening || !connectionPresetId"
              @click="openConnectionPreset"
            >
              <ExternalLink :size="14" aria-hidden="true" />打开组合网页
            </button>
          </template>
          <button
            class="btn small"
            type="button"
            :disabled="refreshing || opening"
            @click="refresh()"
          >
            <RefreshCw :size="14" aria-hidden="true" />{{
              refreshing ? "正在检查…" : "刷新状态"
            }}
          </button>
        </div>
        <div
          v-else-if="page === 'archive'"
          class="view-toggle"
          role="group"
          aria-label="记录类型"
        >
          <button
            type="button"
            :aria-pressed="archiveFilter === 'council'"
            @click="archiveFilter = 'council'"
          >
            议事记录
          </button>
          <button
            type="button"
            :aria-pressed="archiveFilter === 'consultation'"
            @click="archiveFilter = 'consultation'"
          >
            咨询记录
          </button>
        </div>
      </header>
      <div
        v-if="isWorkPage"
        class="conversation"
        :class="mode === 'council' ? 'council-content' : 'intel-shell'"
      >
        <section
          v-if="mode === 'consultation'"
          class="intel-toolbar"
          aria-label="组合成员网页"
        >
          <div class="combo-strip">
            <div
              v-for="member in scopeMembers"
              :key="member.id"
              class="model-chip"
              :class="{ selected: selected.includes(member.id) }"
            >
              <label class="model-choice">
                <input
                  v-model="selected"
                  type="checkbox"
                  :aria-label="`选择 ${modelName(member.provider)}`"
                  :value="member.id"
                  :disabled="
                    working || opening || !isModelReady(member.provider)
                  "
                />
                <ScholarPortrait :provider="member.provider" />
                <span class="model-name">{{ modelName(member.provider) }}</span>
                <span class="scholar-alias">{{
                  scholarName(member.provider)
                }}</span>
                <span
                  class="model-status connection-state"
                  :data-connection-state="memberStatus(member)"
                >
                  {{ statusLabel(memberStatus(member)) }}
                </span>
              </label>
              <button
                class="model-open"
                type="button"
                :aria-label="`打开 ${modelName(member.provider)} 网页`"
                title="打开网页"
                :disabled="!connected || working || opening"
                @click="openModels([member])"
              >
                <ExternalLink :size="14" aria-hidden="true" />
              </button>
            </div>
          </div>
          <div class="row academy-view-controls">
            <button
              class="btn small"
              type="button"
              :disabled="working || opening"
              @click="historyOpen = true"
            >
              策问历史
            </button>
            <div class="view-toggle" role="group" aria-label="切换并列列数">
              <button
                v-for="columns in [1, 2, 3]"
                :key="columns"
                type="button"
                :aria-pressed="answerColumns === columns"
                @click="answerColumns = columns"
              >
                {{ columns }}列
              </button>
            </div>
          </div>
        </section>
        <p v-if="notice" class="work-notice" role="status">{{ notice }}</p>
        <p
          v-else-if="
            mode === 'council' &&
            !council &&
            !usingDefaultPreset &&
            activePreset &&
            !validCouncilRoster(scopeMembers)
          "
          class="work-notice"
          role="status"
        >
          请在编辑组合中移除旧版职位，再添加需要的席位。
        </p>
        <ol
          v-if="mode === 'council'"
          class="council-steps stepper-track"
          aria-label="议事流程"
        >
          <li
            v-for="([id, label], index) in councilSteps"
            :key="id"
            class="step-node"
            :aria-current="
              id === (council?.stage || 'decree') ? 'step' : undefined
            "
            :class="{
              done:
                index < activeStep &&
                (id !== 'execution' || council?.ruling?.verdict !== 'rejected'),
              active: id === (council?.stage || 'decree'),
              decision: id === 'review' || id === 'approval'
            }"
          >
            <span class="step-number">{{ index + 1 }}</span>
            <span
              >{{ label
              }}{{
                id === "execution" && council?.ruling?.verdict === "rejected"
                  ? "（跳过）"
                  : ""
              }}</span
            >
          </li>
        </ol>
        <div :class="mode === 'council' ? 'council-layout' : 'intel-workspace'">
          <CouncilHall
            v-if="mode === 'council'"
            :seats="officerSeats"
            :active-seat="currentOfficer?.id"
            :topic="council?.issue || question"
            @select="selectedOfficerId = $event"
          />
          <section :class="mode === 'council' ? 'right-rail' : 'intel-docket'">
            <header v-if="mode === 'council'" class="rail-head">
              <span class="rail-head-title"
                >📜 实时奏议
                <small class="pill blue">{{
                  visibleTurns.reduce((n, turn) => n + turn.answers.length, 0)
                }}</small></span
              >
              <div class="rail-filter" aria-label="奏议范围">
                <button
                  type="button"
                  class="filter-chip"
                  :class="{ active: transcriptFilter === 'all' }"
                  :aria-pressed="transcriptFilter === 'all'"
                  @click="transcriptFilter = 'all'"
                >
                  全部
                </button>
                <button
                  type="button"
                  class="filter-chip"
                  :class="{ active: transcriptFilter === 'officer' }"
                  :aria-pressed="transcriptFilter === 'officer'"
                  :disabled="!currentOfficer"
                  @click="transcriptFilter = 'officer'"
                >
                  当前官员
                </button>
              </div>
            </header>
            <details
              v-if="mode === 'council' && currentOfficer"
              class="selected-off-drawer"
              open
            >
              <summary class="off-hero-compact">
                <span class="off-hero-portrait">
                  <CouncilCostume :role="currentOfficer.role" />
                </span>
                <span class="off-title">
                  {{ currentOfficer.name }}
                  <small>
                    绑定模型：{{ currentOfficer.model }} ·
                    <span
                      class="connection-state"
                      :data-connection-state="memberStatus(currentOfficer)"
                      >{{ currentOfficer.status }}</span
                    >
                  </small>
                </span>
                <span class="btn small drawer-toggle" />
              </summary>
              <div class="off-duties-body">
                <span
                  v-for="duty in currentOfficer.duties"
                  :key="duty.id"
                  class="duty-tag"
                  :class="
                    duty.id === currentOfficer.role ? 'primary' : 'inherited'
                  "
                  :title="duty.detail"
                  >{{ duty.id === currentOfficer.role ? "本职" : "兼任" }} ·
                  {{ duty.name }}</span
                >
                <button
                  class="btn small"
                  type="button"
                  title="打开网页"
                  :aria-label="`打开 ${currentOfficer.name} 网页`"
                  :disabled="!connected || working || opening"
                  @click="openModels([currentOfficer])"
                >
                  <ExternalLink :size="13" aria-hidden="true" />
                </button>
              </div>
            </details>
            <div
              class="transcript"
              :class="mode === 'council' ? 'rail-feed-body' : 'intel-scroll'"
              :aria-label="mode === 'council' ? '议事记录' : '咨询记录'"
            >
              <div
                v-if="!visibleTurns.length && mode === 'consultation'"
                class="academy-empty"
              >
                <span class="academy-seal" aria-hidden="true">贤</span>
                <p class="academy-empty-title">同题策问</p>
                <p v-if="!selected.length">{{ emptyMessage }}</p>
                <div class="row academy-prompts">
                  <button
                    v-for="example in promptExamples"
                    :key="example.label"
                    class="btn small"
                    type="button"
                    @click="draftQuestion(example.text)"
                  >
                    {{ example.label }}
                  </button>
                </div>
              </div>
              <div v-else-if="!visibleTurns.length" class="empty-work">
                <span
                  v-if="mode === 'council'"
                  class="empty-scroll"
                  aria-hidden="true"
                  >📜</span
                >
                <p>
                  {{
                    transcriptFilter === "officer" && turns.length
                      ? "当前官员暂无奏议"
                      : mode === "council"
                        ? "尚无奏议记录"
                        : emptyMessage
                  }}
                </p>
              </div>
              <section
                v-if="mode === 'consultation' && comparedTurn"
                class="academy-compare"
              >
                <header class="spread">
                  <div class="row">
                    <span class="academy-seal" aria-hidden="true">勘</span
                    >策论比勘
                  </div>
                  <button
                    class="btn small"
                    type="button"
                    @click="comparisonId = ''"
                  >
                    收起
                  </button>
                </header>
                <p>{{ comparedTurn.question }}</p>
                <div class="academy-matrix">
                  <table>
                    <thead>
                      <tr>
                        <th scope="col">模型</th>
                        <th scope="col">回答节选</th>
                        <th scope="col">采纳</th>
                      </tr>
                    </thead>
                    <tbody>
                      <tr
                        v-for="answer in comparedTurn.answers"
                        :key="answer.id"
                      >
                        <th scope="row">{{ modelName(answer.provider) }}</th>
                        <td>
                          {{
                            answer.text
                              ? answer.text.slice(0, 140) +
                                (answer.text.length > 140 ? "…" : "")
                              : answerLabel(answer.status)
                          }}
                        </td>
                        <td>{{ answer.adopted ? "已采纳" : "未采纳" }}</td>
                      </tr>
                    </tbody>
                  </table>
                </div>
              </section>
              <div
                v-if="
                  transcriptFilter === 'all' &&
                  council?.protocol === councilVersion &&
                  (council.revisions.length || council.ruling)
                "
                class="council-records"
              >
                <details v-if="council.revisions.length" class="council-record">
                  <summary>历次调整（{{ council.revisions.length }}）</summary>
                  <ul>
                    <li
                      v-for="(revision, index) in council.revisions"
                      :key="index"
                    >
                      {{ revision.reason
                      }}{{
                        revision.version
                          ? ` · 组合第 ${revision.version} 版`
                          : ""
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
                    }}{{
                      council.ruling.note ? ` · ${council.ruling.note}` : ""
                    }}
                  </p>
                  <article
                    v-for="result in council.execution.results"
                    :key="result.id"
                  >
                    <p>
                      {{
                        council.ruling.tasks.find(
                          (task) => task.id === result.id
                        )?.title
                      }}
                      · {{ result.status === "skipped" ? "已跳过" : "已提交" }}
                    </p>
                    <MarkdownContent
                      v-if="result.delivery"
                      :text="result.delivery"
                      disable-external-content
                    />
                  </article>
                </details>
              </div>
              <article
                v-for="(turn, index) in visibleTurns"
                :key="turn.id"
                class="question-round"
              >
                <header v-if="mode === 'consultation'" class="academy-decree">
                  <span class="academy-seal" aria-hidden="true">问</span>
                  <div class="academy-question">
                    <p>{{ turn.question }}</p>
                    <small
                      >第 {{ index + 1 }} 轮 ·
                      {{ turn.answers.length }} 位学士</small
                    >
                  </div>
                  <div class="row academy-decree-actions">
                    <button
                      class="btn small"
                      type="button"
                      @click="copyAnswer(turn.question)"
                    >
                      复制
                    </button>
                    <button
                      class="btn small"
                      type="button"
                      :disabled="working"
                      @click="draftQuestion(turn.question)"
                    >
                      再问
                    </button>
                    <button
                      class="btn small"
                      type="button"
                      @click="comparisonId = turn.id"
                    >
                      比勘
                    </button>
                  </div>
                </header>
                <p v-else class="turn-q">
                  {{
                    turn.stage
                      ? `${councilStages[turn.stage]} · ${turn.question}`
                      : turn.question
                  }}
                </p>
                <div
                  class="answers"
                  :class="
                    mode === 'council'
                      ? 'cols-1'
                      : `cols-${Math.min(answerColumns, turn.answers.length)}`
                  "
                >
                  <section
                    v-for="answer in turn.answers"
                    :key="answer.id"
                    :class="
                      mode === 'council' ? 'feed-card' : 'panel answer-card'
                    "
                    :aria-busy="answer.status === 'running'"
                    :data-adopted="
                      mode === 'consultation' && answer.adopted ? '' : undefined
                    "
                  >
                    <span
                      v-if="answer.status === 'running'"
                      class="answer-progress"
                      aria-hidden="true"
                    />
                    <header
                      :class="
                        mode === 'council' ? 'feed-card-head' : 'answer-head'
                      "
                    >
                      <div v-if="mode === 'consultation'" class="scholar-brand">
                        <ScholarPortrait :provider="answer.provider" />
                        <span>{{ modelName(answer.provider) }}</span>
                        <span class="scholar-alias">{{
                          scholarName(answer.provider)
                        }}</span>
                      </div>
                      <span v-else
                        >{{
                          answer.role
                            ? `${memberName(answer.role, council ? council.protocol || 1 : councilVersion)} · `
                            : ""
                        }}{{ modelName(answer.provider) }}</span
                      >
                      <span
                        v-if="answer.status !== 'running'"
                        class="pill answer-status"
                        :class="answer.status"
                      >
                        {{ answerLabel(answer.status) }}
                      </span>
                    </header>
                    <AcademyAnswerPreview
                      v-if="mode === 'consultation' && answer.text"
                      class="answer-text answer-body"
                      :text="answer.document || answer.text"
                      @open-details="detailTurn = turn"
                    />
                    <MarkdownContent
                      v-else-if="answer.text"
                      class="answer-text"
                      :class="
                        mode === 'council' ? 'feed-card-body' : 'answer-body'
                      "
                      :text="answer.document || answer.text"
                      disable-external-content
                    />
                    <p
                      v-else-if="answer.status === 'running'"
                      class="answer-wait"
                    >
                      <span
                        v-if="mode === 'consultation'"
                        class="academy-skeleton"
                        aria-hidden="true"
                      >
                        <i /><i /><i />
                      </span>
                      正在等待网页回答…
                    </p>
                    <p
                      v-if="answer.error"
                      class="answer-error"
                      :class="{ failed: answer.status === 'error' }"
                    >
                      {{ answer.error.replace(/^系统调用失败[：:]\s*/, "") }}
                    </p>
                    <footer
                      v-if="
                        answer.text ||
                        answer.binding ||
                        answer.status === 'running'
                      "
                      class="answer-foot"
                    >
                      <button
                        v-if="answer.text"
                        class="btn small"
                        type="button"
                        @click="copyAnswer(answer.text)"
                      >
                        复制
                      </button>
                      <button
                        v-if="answer.binding?.sessionId"
                        class="btn small"
                        type="button"
                        @click="openAnswerSession(answer)"
                      >
                        打开会话
                      </button>
                      <button
                        v-if="
                          answer.binding?.sessionId && mode === 'consultation'
                        "
                        class="btn small"
                        :aria-pressed="followup?.id === answer.id"
                        type="button"
                        :disabled="
                          working ||
                          !connected ||
                          profile !== answer.binding.profile
                        "
                        @click="prepareFollowup(answer)"
                      >
                        单独追问
                      </button>
                      <button
                        v-if="answer.status === 'running'"
                        class="btn small"
                        type="button"
                        @click="stopAnswer(answer)"
                      >
                        {{ mode === "consultation" ? "止笔" : "停止" }}
                      </button>
                      <div
                        v-if="
                          mode === 'consultation' &&
                          answer.status === 'done' &&
                          answer.text
                        "
                        class="row academy-adoption"
                      >
                        <button
                          v-if="answer.adopted"
                          class="btn small"
                          type="button"
                          :aria-pressed="Boolean(answer.carryNext)"
                          :disabled="working"
                          @click="toggleCarry(answer)"
                        >
                          {{ answer.carryNext ? "已携至下问" : "携至下问" }}
                        </button>
                        <button
                          class="btn small"
                          type="button"
                          :aria-pressed="Boolean(answer.adopted)"
                          :disabled="working"
                          @click="toggleAdoption(answer)"
                        >
                          {{ answer.adopted ? "朱批采纳" : "采纳" }}
                        </button>
                      </div>
                    </footer>
                  </section>
                </div>
              </article>
            </div>
          </section>
          <div v-if="council" class="hall-composer council-actions">
            <template v-if="council.protocol === councilVersion">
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
                    <button
                      type="button"
                      @click="
                        editPreset(council.pendingPresetId || council.presetId)
                      "
                    >
                      编辑本次组合
                    </button>
                    <button
                      v-if="pendingRoster"
                      type="button"
                      class="btn primary"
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
                      class="btn primary"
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
                    class="btn primary"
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
          <form
            v-else
            :class="
              mode === 'council' ? 'hall-composer' : 'intel-composer-wrap'
            "
            @submit.prevent="sendQuestion"
          >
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
            <div class="composer-card">
              <div
                v-if="mode === 'consultation' && adoptedAnswers.length"
                class="academy-carry"
              >
                <span>下问携带</span>
                <button
                  v-for="answer in adoptedAnswers"
                  :key="answer.id"
                  class="btn small"
                  type="button"
                  :aria-pressed="Boolean(answer.carryNext)"
                  :title="(answer.document || answer.text).slice(0, 160)"
                  :disabled="working"
                  @click="toggleCarry(answer)"
                >
                  {{ modelName(answer.provider) }}
                </button>
              </div>
              <div v-if="followup" class="followup-title">
                <span class="pill blue"
                  >追问 {{ modelName(followup.provider) }}</span
                >
                <button class="btn small" type="button" @click="cancelFollowup">
                  取消追问
                </button>
              </div>
              <textarea
                ref="composer"
                v-model="question"
                rows="2"
                :maxlength="mode === 'council' ? 6000 : 24000"
                aria-label="咨询问题"
                :placeholder="
                  mode === 'council'
                    ? '输入待议事项'
                    : followup
                      ? `向 ${modelName(followup.provider)} 追问`
                      : '请输入策问议题'
                "
                @keydown.enter="sendOnEnter"
              />
              <div class="composer-actions">
                <div
                  v-if="mode === 'consultation'"
                  class="row academy-composer-selection"
                >
                  <div class="row academy-mini-portraits" aria-hidden="true">
                    <ScholarPortrait
                      v-for="provider in composingProviders"
                      :key="provider"
                      :provider="provider"
                    />
                  </div>
                  <span>{{
                    followup
                      ? `追问 ${modelName(followup.provider)}`
                      : `已点卯 ${selected.length} 位学士`
                  }}</span>
                </div>
                <button
                  v-if="working"
                  class="btn primary"
                  type="button"
                  @click="stopAll"
                >
                  停止等待
                </button>
                <button
                  v-else
                  class="btn primary"
                  type="submit"
                  :disabled="!canSend"
                >
                  <Send :size="15" aria-hidden="true" />{{
                    mode === "council"
                      ? "下旨立题"
                      : followup
                        ? "发送追问"
                        : "发题策问"
                  }}
                </button>
              </div>
            </div>
          </form>
        </div>
      </div>
      <section
        v-else-if="page === 'connections'"
        class="content connection-status"
        aria-label="网页 AI 连接状态"
      >
        <div class="stats">
          <div class="panel stat">
            <div class="tiny muted">接入网站</div>
            <div class="value">{{ models.length }}</div>
          </div>
          <div class="panel stat">
            <div class="tiny muted">登录可用</div>
            <div class="value state-good">{{ onlineModelCount }}</div>
          </div>
          <div class="panel stat">
            <div class="tiny muted">需要处理</div>
            <div class="value state-warn">
              {{ models.length - onlineModelCount }}
            </div>
          </div>
        </div>
        <div class="panel bridge-strip">
          <div class="row">
            <div class="bridge-symbol" aria-hidden="true">◉</div>
            <span>统一 Chrome 浏览器通道</span>
          </div>
          <div class="row connection-tools">
            <select
              id="zhishu-profile"
              v-model="profile"
              aria-label="Chrome 配置"
              :disabled="linking || opening"
            >
              <option value="" disabled>选择浏览器配置</option>
              <option v-for="item in profiles" :key="item.id" :value="item.id">
                {{ item.name || item.id }}
              </option>
            </select>
            <span v-if="connected" class="pill ok"
              ><i class="dot" />桥接已连接</span
            >
            <button
              v-else
              class="btn small"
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
          </div>
        </div>
        <p v-if="notice" class="work-notice" role="status">{{ notice }}</p>
        <div class="site-grid">
          <article
            v-for="model in models"
            :key="model.id"
            class="panel site-card"
          >
            <div class="spread">
              <label class="row connection-choice">
                <span class="model-avatar" aria-hidden="true">{{
                  model.name[0]
                }}</span>
                <span
                  >{{ model.name
                  }}<small class="site-domain muted">{{
                    model.site
                  }}</small></span
                >
                <input
                  v-model="connectionProviders"
                  type="checkbox"
                  :value="model.id"
                  :disabled="opening"
                  :aria-label="`选择 ${model.name}`"
                />
              </label>
              <span
                class="pill connection-state"
                :data-connection-state="modelStatus(model.id)"
                >{{ statusLabel(modelStatus(model.id)) }}</span
              >
            </div>
            <div class="site-state-grid">
              <div class="site-state">
                <span>浏览器通道</span>
                <div :class="connected ? 'state-good' : 'state-bad'">
                  {{ connected ? "Chrome 已连接" : "扩展未连接" }}
                </div>
              </div>
              <div class="site-state">
                <span>网站账号</span>
                <div
                  class="connection-state"
                  :data-connection-state="modelStatus(model.id)"
                >
                  {{ statusLabel(modelStatus(model.id)) }}
                </div>
              </div>
            </div>
            <div class="site-actions">
              <button
                type="button"
                class="btn small"
                :disabled="!connected || opening"
                @click="openModelPage(model.id)"
              >
                打开网站
              </button>
              <button
                type="button"
                class="btn small"
                :disabled="!connected || refreshing || opening"
                @click="refresh(model.id)"
              >
                检测状态
              </button>
            </div>
          </article>
        </div>
        <footer class="connection-actions">
          <button
            type="button"
            class="btn primary"
            :disabled="!connected || opening || !connectionProviders.length"
            @click="openConnectionPages(connectionProviders)"
          >
            <ExternalLink :size="14" aria-hidden="true" />打开所选网页
          </button>
        </footer>
      </section>
      <section
        v-else-if="page === 'archive'"
        class="content"
        aria-label="史馆记录"
      >
        <ConsultationHistory
          v-if="archiveFilter === 'consultation'"
          :records="consultationRecords"
          :active-id="activeId"
          :disabled="working || opening || linking"
          @select="openWorkRecord"
          @delete="deleteConsultation"
        />
        <div v-else-if="!archiveRecords.length" class="page-empty">
          <Archive :size="30" aria-hidden="true" />
          <p>暂无议事记录</p>
        </div>
        <ul v-else class="record-list">
          <li v-for="item in archiveRecords" :key="item.id">
            <button
              type="button"
              class="panel record-card record-open"
              @click="openWorkRecord(item)"
            >
              <span class="record-title"
                >{{ item.title
                }}<small>{{
                  item.updatedAt
                    ? new Date(item.updatedAt).toLocaleString()
                    : ""
                }}</small></span
              >
              <span v-if="item.council" class="pill blue">{{
                councilStages[item.council.stage] || "议事记录"
              }}</span>
              <span v-else class="record-tag">{{ item.turns.length }} 轮</span>
              <ChevronRight :size="16" aria-hidden="true" />
            </button>
          </li>
        </ul>
      </section>
      <section v-else class="content" aria-label="批准的执行方案">
        <div v-if="!executionRecords.length" class="page-empty">
          <ClipboardList :size="30" aria-hidden="true" />
          <p>暂无已批准的执行方案</p>
        </div>
        <ul v-else class="record-list">
          <li
            v-for="item in executionRecords"
            :key="item.id"
            class="panel record-card"
          >
            <div class="spread plan-header">
              <span class="record-title"
                >{{ item.title
                }}<small>{{
                  item.council.stage === "archived" ? "已归档" : "执行记录"
                }}</small></span
              >
              <span class="record-tag"
                >{{ item.council.execution.results.length }} /
                {{ item.council.ruling.tasks.length }} 已登记</span
              >
              <button type="button" @click="openWorkRecord(item)">
                {{ item.council.stage === "execution" ? "进入执行" : "查看议事"
                }}<ChevronRight :size="14" aria-hidden="true" />
              </button>
            </div>
            <ul class="plan-tasks">
              <li
                v-for="task in item.council.ruling.tasks"
                :key="task.id"
                class="task-item"
              >
                <span>{{ task.title }}</span>
                <span>{{ executionTaskStatus(item, task) }}</span>
              </li>
            </ul>
          </li>
        </ul>
      </section>
    </main>
    <ElDialog
      v-model="historyOpen"
      title="策问历史"
      class="zhishu-history-dialog"
      width="min(560px, calc(100vw - 24px))"
      append-to-body
      align-center
      destroy-on-close
    >
      <p v-if="historyError" class="history-error" role="alert">
        {{ historyError }}
      </p>
      <ConsultationHistory
        :records="consultationRecords"
        :active-id="activeId"
        @select="openConsultation"
        @delete="deleteConsultation"
      />
    </ElDialog>
    <ElDialog
      :model-value="Boolean(detailTurn)"
      title="本轮策问详情"
      class="zhishu-answer-dialog"
      width="min(1200px, calc(100vw - 32px))"
      append-to-body
      align-center
      destroy-on-close
      @close="detailTurn = null"
    >
      <div v-if="detailTurn" class="round-details">
        <p class="round-details-question">{{ detailTurn.question }}</p>
        <div
          class="round-details-grid"
          :style="{ '--reply-count': detailTurn.answers.length }"
        >
          <section
            v-for="answer in detailTurn.answers"
            :key="answer.id"
            class="round-details-card"
          >
            <header>
              <ScholarPortrait :provider="answer.provider" />
              <span>{{ modelName(answer.provider) }}</span>
              <small>{{ scholarName(answer.provider) }}</small>
            </header>
            <div
              class="round-details-content"
              role="region"
              tabindex="0"
              :aria-label="`${modelName(answer.provider)} 的完整回答`"
            >
              <MarkdownContent
                v-if="answer.text"
                :text="answer.document || answer.text"
                disable-external-content
              />
              <p v-if="answer.error" class="round-details-error">
                {{ answer.error.replace(/^系统调用失败[：:]\s*/, "") }}
              </p>
              <p v-else-if="!answer.text">{{ answerLabel(answer.status) }}</p>
            </div>
          </section>
        </div>
      </div>
    </ElDialog>
    <ElDialog
      :model-value="Boolean(presetDraft)"
      :title="presetDraft?.id ? '编辑组合' : '新建组合'"
      class="zhishu-organization-dialog"
      width="min(620px, calc(100vw - 24px))"
      append-to-body
      align-center
      @close="presetDraft = null"
    >
      <form
        v-if="presetDraft"
        id="zhishu-organization-form"
        class="preset-form"
        :inert="savingPreset"
        @submit.prevent="savePreset"
      >
        <label class="org-name-row">
          <span>组合名称</span>
          <input
            v-model.trim="presetDraft.name"
            placeholder="输入组合名称"
            required
            maxlength="64"
          />
        </label>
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
            <span
              >职能覆盖
              <span class="coverage">{{ draftDuties.length }}/9</span></span
            >
            <button
              type="button"
              :disabled="presetDraft.members.length >= 9"
              @click="addOfficer"
            >
              添加官员
            </button>
          </div>
          <div class="roster-rows">
            <div
              v-for="member in presetDraft.members"
              :key="member.role"
              class="roster-row"
            >
              <span class="roster-avatar"
                ><CouncilCostume :role="member.role"
              /></span>
              <span class="roster-role">{{ memberName(member.role) }}</span>
              <select
                :value="isModelReady(member.provider) ? member.provider : ''"
                :aria-label="`${memberName(member.role)}的模型`"
                @change="member.provider = $event.target.value"
              >
                <option value="" disabled>
                  {{
                    member.provider
                      ? `${modelName(member.provider)}暂不可用`
                      : "选择就绪模型"
                  }}
                </option>
                <option
                  v-for="model in readyModels"
                  :key="model.id"
                  :value="model.id"
                >
                  {{ model.name }}
                </option>
              </select>
              <button
                type="button"
                :aria-label="`移除 ${memberName(member.role)}`"
                :disabled="
                  presetDraft.members.length <= 3 ||
                  councilRoles.some(
                    (role) => role.id === member.role && role.required
                  )
                "
                @click="
                  presetDraft.members.splice(
                    presetDraft.members.indexOf(member),
                    1
                  )
                "
              >
                移除
              </button>
              <div class="roster-duties">
                <span
                  v-for="duty in draftDuties.filter(
                    (item) => item.owner === member.role
                  )"
                  :key="duty.id"
                  :class="{ primary: duty.id === member.role }"
                >
                  {{ duty.id === member.role ? "本职" : "兼任" }} ·
                  {{ duty.name }}
                </span>
              </div>
            </div>
          </div>
        </template>
        <div v-else class="model-picker">
          <label v-for="model in readyModels" :key="model.id">
            <input
              v-model="presetDraft.providers"
              :value="model.id"
              type="checkbox"
            />{{ model.name }}
          </label>
          <button
            v-for="provider in presetDraft.providers.filter(
              (id) => !isModelReady(id)
            )"
            :key="provider"
            type="button"
            @click="
              presetDraft.providers = presetDraft.providers.filter(
                (id) => id !== provider
              )
            "
          >
            移除 {{ modelName(provider) }}
          </button>
        </div>
        <p v-if="!readyModels.length" class="model-hint">
          请在通政司打开网页并完成登录，再来绑定模型。
        </p>
        <p v-if="presetError" role="alert">{{ presetError }}</p>
      </form>
      <template v-if="presetDraft" #footer>
        <div class="preset-footer">
          <div class="preset-foot-note">
            {{
              mode === "council"
                ? "缺席的六部职能由三省兼任"
                : "选择要加入组合的模型"
            }}
          </div>
          <div class="preset-foot-actions">
            <button
              v-if="presetDraft.id"
              class="delete-preset"
              type="button"
              :disabled="savingPreset"
              @click="deletePreset"
            >
              删除组合
            </button>
            <button
              v-if="presetDraft.id && !council"
              type="button"
              :disabled="savingPreset"
              @click="
                presetDraft = {
                  ...presetDraft,
                  id: '',
                  name: `${presetDraft.name} 副本`
                }
              "
            >
              复制
            </button>
            <button
              type="button"
              :disabled="savingPreset"
              @click="presetDraft = null"
            >
              取消
            </button>
            <button
              type="submit"
              form="zhishu-organization-form"
              class="save"
              :disabled="savingPreset"
            >
              {{ savingPreset ? "正在核对…" : "保存组合" }}
            </button>
          </div>
        </div>
      </template>
    </ElDialog>
  </section>
</template>

<script setup>
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue"
import { invoke } from "@tauri-apps/api/core"
import {
  Archive,
  ArrowUpRight,
  ChevronRight,
  ClipboardList,
  ExternalLink,
  Plus,
  RefreshCw,
  Scale,
  Send
} from "lucide-vue-next"
import { ElDialog } from "element-plus"
import "element-plus/es/components/dialog/style/css"
import MarkdownContent from "@/components/MarkdownContent.vue"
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
import CouncilHall from "./CouncilHall.vue"
import ScholarPortrait from "./ScholarPortrait.vue"
import AcademyAnswerPreview from "./AcademyAnswerPreview.vue"
import ConsultationHistory from "./ConsultationHistory.vue"

const models = [
  { id: "chatgpt", name: "ChatGPT", site: "chatgpt.com", scholar: "翰林学士" },
  { id: "claude", name: "Claude", site: "claude.ai", scholar: "经史学士" },
  {
    id: "gemini",
    name: "Gemini",
    site: "gemini.google.com",
    scholar: "博物学士"
  },
  { id: "grok", name: "Grok", site: "grok.com", scholar: "典籍学士" },
  {
    id: "deepseek",
    name: "DeepSeek",
    site: "chat.deepseek.com",
    scholar: "算学博士"
  },
  { id: "doubao", name: "豆包", site: "www.doubao.com", scholar: "词章学士" },
  { id: "kimi", name: "Kimi", site: "www.kimi.com", scholar: "校书学士" }
]
const promptExamples = [
  {
    label: "架构选型比勘",
    text: "对比三种主流前端状态管理方案在桌面端应用中的取舍"
  },
  { label: "风控要点策问", text: "梳理浏览器扩展接入第三方 AI 网页时的风险点" },
  {
    label: "迭代排期拟策",
    text: "给出一份两周内可交付的多模型协作 MVP 迭代计划"
  }
]
const pages = [
  {
    id: "consultation",
    label: "集贤院",
    group: "工作模式",
    icon: "▤"
  },
  {
    id: "council",
    label: "政事堂",
    icon: "▦"
  },
  {
    id: "connections",
    label: "通政司",
    group: "机构管理",
    icon: "⌘"
  },
  {
    id: "archive",
    label: "史馆",
    group: "档案与执行",
    icon: "▣"
  },
  {
    id: "execution",
    label: "尚书执行台",
    icon: "☷"
  }
]
const historyKey = "zhishu:web-consultations"
const presetsKey = "zhishu:web-presets"
const defaultPresetId = "__default__"
const extensionUpdateNotice =
  "Chrome 正在运行旧版智枢扩展，请在 chrome://extensions 重新加载智枢 1.3.0。"
const profiles = ref([])
const onlineProfiles = ref([])
const profile = ref("")
const states = ref({})
const modelStates = ref({})
const readyModels = computed(() =>
  models.filter((model) => isModelReady(model.id))
)
const connectionProviders = ref([])
const connectionPresetId = ref("")
const openedTabs = new Map()
const selected = ref([])
const activeId = ref(crypto.randomUUID())
const historyOpen = ref(false)
const historyError = ref("")
const mode = ref("consultation")
const page = ref("consultation")
const answerColumns = ref(3)
const comparisonId = ref("")
const detailTurn = ref(null)
const archiveFilter = ref("council")
const transcriptFilter = ref("all")
const selectedOfficerId = ref("")
const records = ref([])
const presets = ref([])
const presetId = ref(defaultPresetId)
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
const activePage = computed(() => pages.find((item) => item.id === page.value))
const isWorkPage = computed(() =>
  ["consultation", "council"].includes(page.value)
)
const archiveRecords = computed(() =>
  records.value.filter(
    (item) =>
      (item.mode || (item.council ? "council" : "consultation")) ===
      archiveFilter.value
  )
)
const executionRecords = computed(() =>
  records.value.filter((item) => item.council?.ruling?.verdict === "approved")
)
const pendingExecutionCount = computed(
  () =>
    executionRecords.value.filter((item) => item.council.stage === "execution")
      .length
)
const currentPresets = computed(() =>
  presets.value.filter((item) => item.mode === mode.value)
)
const usingDefaultPreset = computed(() => presetId.value === defaultPresetId)
const activePreset = computed(() => {
  if (!usingDefaultPreset.value)
    return currentPresets.value.find((item) => item.id === presetId.value)
  const providers = readyModels.value.map((model) => model.id)
  const members = providers.length
    ? councilRoles
        .slice(0, Math.max(3, providers.length))
        .map(({ id }, index) => ({
          role: id,
          provider: providers[index % providers.length]
        }))
    : []
  return { id: defaultPresetId, version: 0, providers, members }
})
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
const councilSeatCount = computed(() =>
  mode.value === "council" ? scopeMembers.value.length : 0
)
const councilRecordCount = computed(
  () =>
    records.value.filter((item) => item.council?.stage === "archived").length
)
const rosterDuties = computed(() =>
  council.value ? council.value.duties || [] : assignDuties(scopeMembers.value)
)
const officerSeats = computed(() => {
  const speaking = new Set(
    turns.value
      .at(-1)
      ?.answers.filter((answer) => answer.status === "running")
      .map((answer) => answer.role)
  )
  return scopeMembers.value.map((member) => ({
    ...member,
    name: memberName(
      member.role,
      council.value ? council.value.protocol || 1 : councilVersion
    ),
    model: modelName(member.provider),
    status: statusLabel(memberStatus(member)),
    speaking: speaking.has(member.role),
    duties: rosterDuties.value.filter((duty) => duty.owner === member.role)
  }))
})
const currentOfficer = computed(
  () =>
    officerSeats.value.find((seat) => seat.id === selectedOfficerId.value) ||
    officerSeats.value[0]
)
const visibleTurns = computed(() => {
  if (mode.value !== "council" || transcriptFilter.value === "all")
    return turns.value
  return turns.value.flatMap((turn) => {
    const answers = turn.answers.filter(
      (answer) => answer.role === currentOfficer.value?.role
    )
    return answers.length ? [{ ...turn, answers }] : []
  })
})
const consultationRecords = computed(() =>
  records.value.filter((item) => !item.council)
)
const comparedTurn = computed(() =>
  turns.value.find((turn) => turn.id === comparisonId.value)
)
const adoptedAnswers = computed(() =>
  turns.value.flatMap((turn) =>
    turn.answers.filter((answer) => answer.adopted && answer.text)
  )
)
const composingProviders = computed(() =>
  followup.value ? [followup.value.provider] : selected.value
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
    (item) => item.id === (session.pendingPresetId || session.presetId)
  )
  return preset &&
    (preset.id !== session.presetId ||
      preset.version > session.presetVersion) &&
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
  if (usingDefaultPreset.value && !readyModels.value.length)
    return "请在通政司打开并登录要使用的网页 AI。"
  if (mode.value === "council") return "输入待议事项，下旨立题。"
  return "输入问题，向勾选的模型发起咨询。"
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

function scholarName(provider) {
  return models.find((model) => model.id === provider)?.scholar || "学士"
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

function memberTab(id, provider, binding) {
  const opened = openedTabs.get(id)
  const state = states.value[id]
  return (
    binding?.tabId ||
    (opened?.provider === provider ? opened.tabId : undefined) ||
    (state?.provider === provider ? state.tabId : undefined)
  )
}

async function fetchModelStates(profileId, providers) {
  if (!providers.length) return {}
  const result = await browser("web-status", {
    profile: profileId,
    availabilityOnly: true,
    members: providers.map((provider) => ({ id: provider, provider }))
  })
  if (
    result.some((item) => item.workspaceProtocol !== 2) ||
    (providers.includes("kimi") &&
      !result.some((item) => item.provider === "kimi"))
  ) {
    throw new Error(extensionUpdateNotice)
  }
  return Object.fromEntries(result.map((item) => [item.provider, item.status]))
}

function openWorkspacePage(next) {
  if (working.value || opening.value || linking.value) return
  if (page.value !== next) notice.value = ""
  page.value = next
  if (isWorkPage.value && mode.value !== next) {
    mode.value = next
    presetId.value = defaultPresetId
    newSession()
  }
  if (next === "connections" || isWorkPage.value) void refresh()
}

function openWorkRecord(item) {
  openWorkspacePage(item.mode || (item.council ? "council" : "consultation"))
  selectSession(item)
}

function openConsultation(item) {
  historyOpen.value = false
  historyError.value = ""
  selectSession(item)
}

function draftQuestion(text) {
  followup.value = null
  question.value = text
  if (!historyOpen.value) composer.value?.focus()
}

function toggleAdoption(answer) {
  answer.adopted = !answer.adopted
  answer.carryNext = answer.adopted
  saveHistory()
}

function toggleCarry(answer) {
  answer.carryNext = !answer.carryNext
  saveHistory()
}

function presentConsultation() {
  const issue = question.value.trim() || turns.value.at(-1)?.question
  if (!issue) return
  const references = adoptedAnswers.value
    .map(
      (answer) => `${modelName(answer.provider)}：${answer.text.slice(0, 300)}`
    )
    .join("\n")
  openWorkspacePage("council")
  question.value = issue.slice(0, 6000)
  decreeGoal.value = references.slice(0, 1200)
}

function executionTaskStatus(item, task) {
  const result = item.council.execution.results.find(
    (record) => record.id === task.id
  )
  if (!result) return "待执行"
  return result.status === "skipped" ? "已跳过" : "已登记"
}

function openConnectionPages(providers) {
  // 通政司按网站打开页面，同一模型分给多个席位时只连接一次。
  return openModels(
    [...new Set(providers)].map((provider) => ({ id: provider, provider })),
    false
  )
}

function openConnectionPreset() {
  const preset = presets.value.find(
    (item) => item.id === connectionPresetId.value
  )
  const providers =
    preset.mode === "council"
      ? preset.members.map((member) => member.provider)
      : preset.providers
  return openConnectionPages(providers)
}

function answerLabel(status) {
  return (
    { running: "生成中", done: "已完成", error: "失败", interrupted: "已中断" }[
      status
    ] || ""
  )
}

async function refresh(provider) {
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
      return
    }
    const current = profile.value
    const members = scopeMembers.value
    const providers = provider
      ? [provider]
      : presetDraft.value ||
          page.value === "connections" ||
          (usingDefaultPreset.value && !council.value)
        ? models.map((model) => model.id)
        : [...new Set(members.map((member) => member.provider))]
    const [result, availability] = await Promise.all([
      members.length
        ? browser("web-status", {
            profile: current,
            members: members.map(({ id, provider, binding }) => ({
              id,
              provider,
              tabId: memberTab(id, provider, binding),
              sessionId: binding?.sessionId
            }))
          })
        : [],
      fetchModelStates(current, providers)
    ])
    if (disposed || current !== profile.value) return
    Object.assign(modelStates.value, availability)
    if (providers.length && notice.value.endsWith(extensionUpdateNotice))
      notice.value = ""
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
      notice.value = String(error?.message || error)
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
      memberTab(member.id, member.provider, member.binding)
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
        openedTabs.set(member.id, { provider: member.provider, tabId })
      }
    }
    await refresh()
  } catch (error) {
    if (presetDraft.value) presetError.value = String(error?.message || error)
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
  if (council.value && !activePreset.value) presetId.value = defaultPresetId
  council.value = null
  decreeGoal.value = ""
  decreeConstraints.value = ""
  decisionNote.value = ""
  executionNotes.value = {}
  selected.value = usingDefaultPreset.value
    ? activePreset.value.providers.slice()
    : []
  selectedOfficerId.value = ""
  transcriptFilter.value = "all"
  comparisonId.value = ""
  notice.value = ""
  composer.value?.focus()
}

function selectSession(item) {
  activeId.value = item.id
  turns.value = JSON.parse(JSON.stringify(item.turns))
  council.value = item.council ? JSON.parse(JSON.stringify(item.council)) : null
  decisionNote.value = ""
  executionNotes.value = {}
  selectedOfficerId.value = ""
  transcriptFilter.value = "all"
  comparisonId.value = ""
  if (council.value) {
    presetId.value = council.value.presetId
    choosePreset()
  } else {
    presetId.value = currentPresets.value.some(
      (preset) => preset.id === item.presetId
    )
      ? item.presetId
      : defaultPresetId
    choosePreset()
  }
  question.value = ""
  followup.value = null
  notice.value = ""
}

function saveHistory() {
  if (!turns.value.length && !council.value) return
  const id = activeId.value
  const title = (council.value?.issue || turns.value[0].question).slice(0, 48)
  const previous = records.value.find((item) => item.id === id)
  const previousVersion = previous?.storageVersion || 0
  const current = JSON.parse(
    JSON.stringify({
      id,
      title,
      mode: mode.value,
      presetId: presetId.value,
      turns: council.value ? turns.value : turns.value.slice(-20),
      council: council.value,
      lastMessageAt: council.value
        ? undefined
        : (turns.value.at(-1)?.lastMessageAt ??
          previous?.lastMessageAt ??
          previous?.updatedAt),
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
    persistConsultationHistory(retained)
  } catch {
    notice.value = "本地记录保存失败，本次议事仍可在页面查看。"
  }
}

function persistConsultationHistory(items) {
  localStorage.setItem(
    historyKey,
    JSON.stringify(
      items.filter((item) => item.council?.protocol !== councilVersion)
    )
  )
}

function deleteConsultation(id) {
  const retained = records.value.filter(
    (item) => item.council || item.id !== id
  )
  try {
    persistConsultationHistory(retained)
    records.value = retained
    historyError.value = ""
    if (activeId.value === id) newSession()
  } catch (error) {
    if (historyOpen.value) historyError.value = "无法删除本地策问记录。"
    else notice.value = "无法删除本地策问记录。"
  }
}

function choosePreset() {
  selected.value = usingDefaultPreset.value
    ? activePreset.value.providers.slice()
    : []
  followup.value = null
  states.value = {}
  openedTabs.clear()
  void refresh()
}

function editPreset(id) {
  const existing = currentPresets.value.find((item) => item.id === id)
  const fromSnapshot = !existing && id && council.value?.presetId === id
  presetError.value = ""
  presetDraft.value = {
    id: existing?.id || "",
    name:
      existing?.name ||
      (fromSnapshot
        ? id === defaultPresetId
          ? "默认组副本"
          : "本次组合副本"
        : ""),
    members: (
      existing?.members ||
      (fromSnapshot ? council.value.members : null) ||
      councilRoles.slice(0, 5).map(({ id }) => ({ role: id, provider: "" }))
    ).map((member) => ({ ...member })),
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
    members.push({ role: next.id, provider: "" })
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
      if (council.value.presetId !== item.id) {
        council.value.pendingPresetId = item.id
        saveHistory()
      }
      notice.value = `组合第 ${item.version} 版已保存，确认应用后将重新立题。`
    } else {
      presetId.value = item.id
      choosePreset()
    }
  }
}

function deletePreset() {
  const id = presetDraft.value?.id
  if (!id || !persistPresets(presets.value.filter((item) => item.id !== id)))
    return
  if (connectionPresetId.value === id) connectionPresetId.value = ""
  if (council.value?.pendingPresetId === id) {
    delete council.value.pendingPresetId
    saveHistory()
  }
  if (presetId.value === id && !council.value) {
    presetId.value = defaultPresetId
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
  followup.value = followup.value?.id === answer.id ? null : answer
  notice.value = ""
  composer.value?.focus()
}

function cancelFollowup() {
  followup.value = null
  composer.value?.focus()
}

function sendOnEnter(event) {
  // 输入法确认候选词和 Shift+Enter 都交给输入框处理。
  if (event.shiftKey || event.isComposing || event.currentTarget.composing)
    return
  event.preventDefault()
  void sendQuestion()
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
  // 只携带勾选的回答节选，并保留本次问题及网页字数上限。
  const references = adoptedAnswers.value
    .filter((answer) => answer.carryNext)
    .map(
      (answer) =>
        `【${modelName(answer.provider)}】\n${answer.text.slice(0, 1200)}`
    )
    .join("\n\n")
  const referenceHeading = "\n\n以下为用户采纳的观点节选，仅作为参考：\n"
  const referenceSpace = 24000 - text.length - referenceHeading.length
  const prompt =
    references && referenceSpace > 0
      ? text + referenceHeading + references.slice(0, referenceSpace)
      : text
  const messages = followup.value
    ? [
        {
          provider: followup.value.provider,
          text: prompt,
          binding: followup.value.binding
        }
      ]
    : selectedMembers.value.map(({ provider }) => ({ provider, text: prompt }))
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
  turns.value.push({
    id: crypto.randomUUID(),
    question: title,
    stage,
    answers,
    lastMessageAt: Date.now()
  })
  const turn = turns.value.at(-1)
  await Promise.all(
    turn.answers.map(async (answer, index) => {
      activeRequests.set(answer.id, { answer, profile: profileId, turn })
      try {
        const memberId = answer.role || answer.provider
        const result = await browser("web-send", {
          ...answer.binding,
          profile: profileId,
          mode: mode.value,
          role: answer.role,
          taskId,
          startNew: !answer.binding,
          tabId: memberTab(memberId, answer.provider, answer.binding),
          provider: answer.provider,
          requestId: answer.id,
          text: messages[index].text
        })
        if (!result.session?.sessionId)
          throw new Error("网页未返回任务会话，请重新加载智枢扩展")
        answer.binding = { ...result.session, profile: profileId }
        answer.text = result.text
        if (answer.text) turn.lastMessageAt = Date.now()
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
      reason: "调整官员组合",
      version: session.presetVersion,
      stage: session.stage,
      members: session.members,
      duties: session.duties,
      artifacts: session.artifacts,
      pending: session.stageOutputs
    })
    session.presetVersion = preset.version
    session.presetId = preset.id
    presetId.value = preset.id
    delete session.pendingPresetId
    session.members = preset.members.map((member) => ({
      ...member,
      binding: null
    }))
    session.duties = assignDuties(session.members)
    session.stage = "framing"
    session.stageOutputs = {}
    session.artifacts = { decree: session.decree }
    notice.value = `已应用第 ${preset.version} 版组合，可以重新立题。`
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

watch(readyModels, (current, previous) => {
  if (mode.value !== "consultation" || !usingDefaultPreset.value) return
  // 默认组选中刚就绪的模型，保留用户对仍在线模型的勾选选择。
  const previousIds = new Set(previous.map((model) => model.id))
  selected.value = current
    .filter(({ id }) => selected.value.includes(id) || !previousIds.has(id))
    .map(({ id }) => id)
})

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
        const request = activeRequests.get(requestId)
        if (
          request &&
          typeof data?.text === "string" &&
          request.answer.text !== data.text
        ) {
          request.answer.text = data.text
          if (data.text) request.turn.lastMessageAt = Date.now()
        }
      }
    )
    if (disposed) {
      unlisten()
      return
    }
    void refresh()
    interval = setInterval(() => {
      if ((!working.value || page.value === "connections") && !document.hidden)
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

<style scoped lang="less" src="./workspace.less"></style>
<style scoped lang="less" src="./academy.less"></style>

<style lang="less">
.zhishu-history-dialog.el-dialog {
  .el-dialog__body {
    max-height: 64dvh;
    overflow: auto;

    .history-error {
      margin: 0 0 8px;
      color: var(--color-danger);
    }
  }
}

.zhishu-answer-dialog.el-dialog {
  max-height: calc(100dvh - 32px);

  .el-dialog__body {
    min-width: 0;

    .round-details {
      .round-details-question {
        max-height: 15dvh;
        margin: 0 0 12px;
        overflow: auto;
        color: var(--color-text);
        white-space: pre-wrap;
        overflow-wrap: anywhere;
      }

      .round-details-grid {
        display: grid;
        height: min(59dvh, 620px);
        grid-template-columns: repeat(
          var(--reply-count),
          minmax(min(280px, 100%), 1fr)
        );
        gap: 10px;
        overflow-x: auto;

        .round-details-card {
          display: flex;
          min-width: 0;
          min-height: 0;
          flex-direction: column;
          overflow: hidden;
          border: 1px solid var(--color-line);
          border-radius: 8px;

          header {
            display: flex;
            flex: none;
            align-items: center;
            gap: 7px;
            padding: 7px 10px;
            border-bottom: 1px solid var(--color-line);
            background: var(--color-panel-soft);
            color: var(--color-text);

            .scholar-portrait {
              width: 30px;
              height: 32px;
              flex: none;
              border: 1px solid var(--color-line);
              border-radius: 8px;
            }

            small {
              color: var(--color-text-muted);
            }
          }

          .round-details-content {
            min-height: 0;
            flex: 1;
            padding: 10px 12px;
            overflow: auto;
            overscroll-behavior: contain;
            color: var(--color-text);

            .round-details-error {
              color: var(--color-danger);
            }
          }
        }
      }
    }
  }
}

.zhishu-organization-dialog.el-dialog {
  --el-dialog-padding-primary: 0px;
  --el-dialog-bg-color: #fff;
  --el-dialog-title-font-size: 18px;
  --el-dialog-border-radius: 14px;
  --el-text-color-primary: #1e293b;
  display: flex;
  max-height: calc(100dvh - 24px);
  flex-direction: column;
  overflow: hidden;
  border: 1px solid #e5e9f0;
  box-shadow: 0 12px 32px #0f172a1f;
  color-scheme: light;

  .el-dialog__header {
    padding: 14px 42px 14px 20px;
    border-bottom: 1px solid #e5e9f0;

    .el-dialog__headerbtn {
      width: 44px;
      height: 48px;
    }
  }
  .el-dialog__body {
    min-height: 0;
    padding: 15px 20px;
    overflow: auto;
    color: #475569;
    font-size: 15px;

    .preset-form {
      display: grid;
      gap: 14px;

      .org-name-row,
      .roster-header,
      .roster-header label {
        display: flex;
        align-items: center;
        gap: 10px;
      }
      .org-name-row input {
        flex: 1;
      }
      .roster-header {
        justify-content: space-between;
        flex-wrap: wrap;

        .coverage {
          color: #1f9366;
        }
      }
      .roster-rows {
        display: grid;
        gap: 12px;

        .roster-row {
          display: grid;
          grid-template-columns: 34px minmax(0, 1fr) minmax(0, 1fr) auto;
          align-items: center;
          gap: 5px 8px;

          .roster-avatar {
            display: grid;
            width: 34px;
            height: 34px;
            place-items: center;
            overflow: hidden;
            border: 1px solid #dbc49c;
            border-radius: 8px;
            background: radial-gradient(circle at 50% 35%, #fffdf8, #f1e4ce);

            svg {
              width: 100%;
              height: 100%;
            }
          }
          .roster-role {
            color: #1e293b;
          }
          .roster-duties {
            display: flex;
            grid-column: 2 / -1;
            flex-wrap: wrap;
            gap: 3px 9px;
            color: #64748b;
            font-size: 13px;

            .primary {
              color: #3978d8;
            }
          }
        }
      }
      .model-picker {
        display: grid;
        grid-template-columns: repeat(2, minmax(0, 1fr));
        gap: 6px;

        label {
          display: flex;
          align-items: center;
          gap: 6px;
          padding: 5px 9px;
          border: 1px solid #e5e9f0;
          border-radius: 7px;
        }
      }
      p {
        margin: 0;
        color: #b42318;

        &.model-hint {
          color: #64748b;
        }
      }
    }
  }
  .el-dialog__footer {
    padding: 10px 20px;
    border-top: 1px solid #e5e9f0;
    background: #fff;

    .preset-footer,
    .preset-foot-actions {
      display: flex;
      align-items: center;
      flex-wrap: wrap;
      gap: 7px;
    }
    .preset-footer {
      justify-content: space-between;

      .delete-preset {
        color: #b42318;
      }

      .preset-foot-note {
        color: #64748b;
        font-size: 13px;
      }
    }
  }
  input:not([type="checkbox"]),
  select,
  .preset-form button,
  .preset-footer button {
    min-width: 0;
    min-height: 30px;
    padding: 4px 8px;
    border: 1px solid #d4dce8;
    border-radius: 7px;
    background: #fff;
    color: #1e293b;
    font: inherit;
  }
  .preset-form button,
  .preset-footer button {
    cursor: pointer;

    &:hover:not(:disabled) {
      border-color: #cde0ff;
      background: #eef4ff;
    }
    &:disabled {
      opacity: 0.5;
      cursor: default;
    }
    &.save {
      border-color: #3978d8;
      background: #3978d8;
      color: #fff;

      &:hover:not(:disabled) {
        background: #2d67c2;
      }
    }
  }
}
</style>
