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
            class="view-toggle-button"
            type="button"
            :aria-pressed="archiveFilter === 'council'"
            @click="archiveFilter = 'council'"
          >
            议事记录
          </button>
          <button
            class="view-toggle-button"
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
                  class="model-choice-input"
                  type="checkbox"
                  :aria-label="`选择 ${modelName(member.provider)}`"
                  :value="member.id"
                  :disabled="
                    working || opening || !isModelReady(member.provider)
                  "
                />
                <ScholarPortrait
                  class="academy-portrait"
                  :provider="member.provider"
                />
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
                class="view-toggle-button"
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
            <span class="step-label"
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
            class="council-hall-slot"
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
                  <CouncilCostume
                    class="portrait-fill"
                    :role="currentOfficer.role"
                  />
                </span>
                <span class="off-title">
                  {{ currentOfficer.name }}
                  <small class="off-model">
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
                <p v-if="!selected.length" class="academy-empty-message">
                  {{ emptyMessage }}
                </p>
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
                <p class="academy-compare-question">
                  {{ comparedTurn.question }}
                </p>
                <div class="academy-matrix">
                  <table class="academy-matrix-table">
                    <thead>
                      <tr>
                        <th class="matrix-heading" scope="col">模型</th>
                        <th class="matrix-heading" scope="col">回答节选</th>
                        <th class="matrix-heading" scope="col">采纳</th>
                      </tr>
                    </thead>
                    <tbody>
                      <tr
                        v-for="answer in comparedTurn.answers"
                        :key="answer.id"
                      >
                        <th class="matrix-heading" scope="row">
                          {{ modelName(answer.provider) }}
                        </th>
                        <td class="matrix-cell">
                          {{
                            answer.text
                              ? answer.text.slice(0, 140) +
                                (answer.text.length > 140 ? "…" : "")
                              : answerLabel(answer.status)
                          }}
                        </td>
                        <td class="matrix-cell">
                          {{ answer.adopted ? "已采纳" : "未采纳" }}
                        </td>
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
                  <summary class="record-summary">
                    历次调整（{{ council.revisions.length }}）
                  </summary>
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
                  <summary class="record-summary">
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
                    <p class="question-text">{{ turn.question }}</p>
                    <small class="question-meta"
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
                    class="turn-answer"
                    :class="
                      mode === 'council' ? 'feed-card' : 'panel answer-card'
                    "
                    :aria-busy="answer.status === 'running'"
                    :data-adopted="
                      mode === 'consultation' && answer.adopted ? '' : undefined
                    "
                  >
                    <header
                      :class="
                        mode === 'council' ? 'feed-card-head' : 'answer-head'
                      "
                    >
                      <div v-if="mode === 'consultation'" class="scholar-brand">
                        <ScholarPortrait
                          class="academy-portrait card-portrait"
                          :provider="answer.provider"
                        />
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
                        <i
                          v-for="line in 3"
                          :key="line"
                          class="skeleton-line"
                        />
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
          <CouncilActionPanel
            v-if="council"
            class="council-actions-slot"
            v-model:decision-note="decisionNote"
            v-model:execution-notes="executionNotes"
            :council="council"
            :council-review="councilReview"
            :active-step="activeStep"
            :pending-roster="pendingRoster"
            :execution-complete="executionComplete"
            :working="working"
            :connected="connected"
            @execute-task="executeCouncilTask"
            @skip-task="skipCouncilTask"
            @stop="stopAll"
            @edit-preset="editPreset"
            @resume="resumeCouncil"
            @return-decision="returnDecision"
            @reject-decision="rejectDecision"
            @approve-decision="approveDecision"
            @begin-archive="beginArchive"
            @continue="continueCouncil"
            @skip-remaining="skipRemainingCouncilTasks"
            @pause="pauseCouncil"
          />
          <form
            v-else
            :class="
              mode === 'council' ? 'hall-composer' : 'intel-composer-wrap'
            "
            @submit.prevent="sendQuestion"
          >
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
                class="composer-input"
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
                      class="academy-portrait stacked-portrait"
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
      <ConnectionStatusPanel
        v-else-if="page === 'connections'"
        v-model:profile="profile"
        v-model:providers="connectionProviders"
        :profiles="profiles"
        :model-states="modelStates"
        :online-model-count="onlineModelCount"
        :notice="notice"
        :connected="connected"
        :linking="linking"
        :opening="opening"
        :refreshing="refreshing"
        @connect="connectProfile"
        @open-model="openModelPage"
        @check-model="refresh"
        @open-selected="openConnectionPages"
      />
      <section
        v-else-if="page === 'archive'"
        class="content"
        aria-label="史馆记录"
      >
        <p
          v-if="archiveFilter === 'consultation' && historyError"
          class="work-notice"
          role="alert"
        >
          {{ historyError }}
        </p>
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
                }}<small class="record-date">{{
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
                }}<small class="record-date">{{
                  item.council.stage === "archived" ? "已归档" : "执行记录"
                }}</small></span
              >
              <span class="record-tag"
                >{{ item.council.execution.results.length }} /
                {{ item.council.ruling.tasks.length }} 已登记</span
              >
              <button
                class="record-action"
                type="button"
                @click="openWorkRecord(item)"
              >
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
    <ConsultationHistoryDialog
      v-model="historyOpen"
      :records="consultationRecords"
      :active-id="activeId"
      :error="historyError"
      :disabled="working || opening || linking"
      @select="openConsultation"
      @delete="deleteConsultation"
    />
    <RoundDetailsDialog v-model="detailTurn" />
    <PresetEditorDialog
      v-model="presetDraft"
      :mode="mode"
      :ready-models="readyModels"
      :error="presetError"
      :saving="savingPreset"
      :allow-copy="!council"
      @save="savePreset"
      @delete="deletePreset"
    />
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
import CouncilCostume from "./components/CouncilCostume.vue"
import CouncilHall from "./components/CouncilHall.vue"
import CouncilActionPanel from "./components/CouncilActionPanel.vue"
import ConnectionStatusPanel from "./components/ConnectionStatusPanel.vue"
import ScholarPortrait from "./components/ScholarPortrait.vue"
import AcademyAnswerPreview from "./components/AcademyAnswerPreview.vue"
import ConsultationHistory from "./components/ConsultationHistory.vue"
import ConsultationHistoryDialog from "./components/ConsultationHistoryDialog.vue"
import RoundDetailsDialog from "./components/RoundDetailsDialog.vue"
import PresetEditorDialog from "./components/PresetEditorDialog.vue"
import {
  answerLabel,
  modelName,
  models,
  scholarName,
  statusLabel
} from "./models"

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
const consultationReferences = ref("")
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
  composer.value?.focus()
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
  // 转呈时把已采纳的回答节选一并交给政事堂。
  consultationReferences.value = references.slice(0, 1200)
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
  consultationReferences.value = ""
  decisionNote.value = ""
  executionNotes.value = {}
  selected.value = usingDefaultPreset.value
    ? activePreset.value.providers.slice()
    : []
  selectedOfficerId.value = ""
  transcriptFilter.value = "all"
  comparisonId.value = ""
  notice.value = ""
  if (!historyOpen.value) composer.value?.focus()
}

function selectSession(item) {
  activeId.value = item.id
  turns.value = JSON.parse(JSON.stringify(item.turns))
  council.value = item.council ? JSON.parse(JSON.stringify(item.council)) : null
  consultationReferences.value = ""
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
  } catch {
    historyError.value = "无法删除本地策问记录。"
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
      goal: consultationReferences.value,
      constraints: ""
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

<style scoped lang="less">
.zhishu-workspace {
  --surface: #ffffff;
  --surface-2: #ffffff;
  --surface-3: #eef2f7;
  --line: #e5e9f0;
  --line-strong: #d4dce8;
  --text: #1e293b;
  --text-2: #475569;
  --muted: #8290a5;
  --blue: #3978d8;
  --blue-hover: #2d67c2;
  --blue-soft: #eef4ff;
  --blue-border: #cde0ff;
  --green: #1f9366;
  --green-bg: #eaf8f2;
  --amber: #b87619;
  --amber-bg: #fff7e8;
  --red: #c64545;
  --red-bg: #fff0f0;
  --purple: #6d4aff;
  --purple-bg: #f3efff;
  --shadow-sm: 0 2px 8px rgba(15, 23, 42, 0.04);
  --radius: 10px;
  display: flex;
  flex: 1;
  min-width: 0;
  min-height: 0;
  background: var(--surface);
  color: var(--text);
  font-size: 15px;
  line-height: 1.5;
  .btn {
    border: 1px solid var(--line);
    background: var(--surface);
    color: var(--text-2);
    padding: 6px 11px;
    border-radius: 8px;
    font-size: 14px;
    display: inline-flex;
    align-items: center;
    gap: 5px;
    white-space: nowrap;
    transition: 0.15s;
    &:hover {
      border-color: var(--blue-border);
      background: var(--blue-soft);
      color: var(--blue);
    }
    &:disabled {
      opacity: 0.5;
      cursor: not-allowed;
    }
    &.primary {
      background: var(--blue);
      border-color: var(--blue);
      color: #fff;
      &:hover {
        background: var(--blue-hover);
        border-color: var(--blue-hover);
        color: #fff;
      }
    }
    &.small {
      padding: 4px 9px;
      font-size: 13px;
      border-radius: 7px;
    }
    &.ok {
      background: var(--green);
      border-color: var(--green);
      color: #fff;
      &:hover {
        filter: brightness(0.94);
        color: #fff;
      }
    }
    &.warn {
      background: var(--amber-bg);
      border-color: rgba(184, 118, 25, 0.35);
      color: var(--amber);
      &:hover {
        background: var(--amber);
        color: #fff;
      }
    }
  }
  .row {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .spread {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
  }
  .muted {
    color: var(--muted);
  }
  .tiny {
    font-size: 12px;
  }
  .pill {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    border-radius: 20px;
    padding: 3px 9px;
    font-size: 12px;
    background: var(--surface-3);
    color: var(--text-2);
    white-space: nowrap;
    &.ok {
      background: var(--green-bg);
      color: var(--green);
    }
    &.warn {
      background: var(--amber-bg);
      color: var(--amber);
    }
    &.blue {
      background: var(--blue-soft);
      color: var(--blue);
    }
  }
  .connection-state {
    color: var(--connection-tone, var(--text-2));
    &[data-connection-state="ready"] {
      --connection-tone: var(--green);
      --connection-bg: var(--green-bg);
    }
    &[data-connection-state="login-required"] {
      --connection-tone: var(--color-warning);
      --connection-bg: var(--amber-bg);
    }
    &[data-connection-state="unavailable"] {
      --connection-tone: var(--red);
      --connection-bg: var(--red-bg);
    }
    &.pill {
      background: var(--connection-bg, var(--surface-3));
    }
  }
  .panel {
    background: var(--surface);
    border: 1px solid var(--line);
    border-radius: var(--radius);
    box-shadow: var(--shadow-sm);
  }
  .work-notice {
    margin: 0;
    padding: 7px 9px;
    background: var(--amber-bg);
    color: var(--amber);
    overflow-wrap: anywhere;
  }
  .nav-item,
  .nav-bottom,
  .model-open,
  .view-toggle-button,
  .record-action {
    &:disabled {
      opacity: 0.5;
      cursor: default;
    }
  }
  .sidebar {
    width: 172px;
    flex: 0 0 172px;
    background: var(--surface-2);
    border-right: 1px solid var(--line);
    display: flex;
    flex-direction: column;
    gap: 4px;
    box-sizing: border-box;
    .side-caption {
      font-size: 12px;
      letter-spacing: 0.08em;
      color: var(--muted);
      padding: 10px 10px 4px;
    }
    .nav-item {
      border: 0;
      background: transparent;
      color: var(--text-2);
      text-align: left;
      padding: 9px 11px;
      border-radius: 8px;
      display: flex;
      align-items: center;
      gap: 9px;
      font-size: 14px;
      width: 100%;
      transition: 0.15s;
      position: relative;
      &:hover {
        background: var(--surface-3);
        color: var(--text);
      }
      &.active {
        background: var(--blue-soft);
        color: var(--blue);
        .nav-count {
          background: var(--blue);
          color: #fff;
        }
      }
      .nav-icon {
        width: 18px;
        text-align: center;
        font-size: 16px;
      }
      .nav-count {
        margin-left: auto;
        font-size: 12px;
        padding: 1px 6px;
        border-radius: 10px;
        background: var(--surface-3);
        color: var(--text-2);
      }
    }
    .nav-bottom {
      margin-top: auto;
      border-top: 1px solid var(--line);
      padding: 8px;
      width: 100%;
      border: 0;
      border-top: 1px solid var(--line);
      background: transparent;
      text-align: left;
      cursor: pointer;
      .connection-mini {
        display: flex;
        align-items: center;
        justify-content: space-between;
        color: var(--text-2);
        font-size: 13px;
        .dot {
          width: 7px;
          height: 7px;
          border-radius: 50%;
          display: inline-block;
          background: var(--green);
          margin-right: 5px;
          &.off {
            background: var(--red);
          }
        }
      }
    }
  }
  .main {
    min-width: 0;
    flex: 1;
    display: flex;
    flex-direction: column;
    overflow: hidden;
    background: var(--surface);
    .page-head {
      box-sizing: border-box;
      min-height: 46px;
      border-bottom: 1px solid var(--line);
      padding: 4px 12px;
      display: flex;
      align-items: center;
      justify-content: space-between;
      gap: 10px;
      background: var(--surface);
      flex-wrap: wrap;
      flex-shrink: 0;
      > :last-child {
        margin-inline-start: auto;
      }
      .preset-toolbar {
        flex-wrap: wrap;
      }
      .btn,
      .org-select {
        box-sizing: border-box;
        height: 26px;
        padding-block: 0;
        line-height: 1.25;
      }
      .head-actions {
        display: flex;
        align-items: center;
        gap: 7px;
        flex-wrap: wrap;
      }
      .org-select {
        font-size: 14px;
        min-width: 150px;
        max-width: 180px;
        padding-inline: 8px;
        border: 1px solid var(--line-strong);
        border-radius: 7px;
        background: var(--surface);
        outline: none;
        transition: 0.15s;
        &:focus {
          border-color: var(--blue);
          box-shadow: 0 0 0 3px rgba(57, 120, 216, 0.12);
        }
      }
      .view-toggle {
        .view-toggle-button {
          line-height: 1.25;
        }
      }
    }
    .conversation {
      min-height: 0;
      flex: 1;
      &.council-content {
        background: var(--surface);
        padding: 8px 14px 10px;
        display: flex;
        flex-direction: column;
        gap: 8px;
        overflow: hidden;
        .council-steps {
          flex-shrink: 0;
          margin: 0;
          padding: 4px 6px;
          overflow-x: auto;
          border: 1px solid var(--line);
          border-radius: 8px;
          background: var(--surface-2);
          list-style: none;
          display: grid;
          grid-template-columns: repeat(12, minmax(56px, 1fr));
          gap: 3px;
          .step-node {
            display: flex;
            align-items: center;
            justify-content: center;
            gap: 3px;
            padding: 4px 3px;
            border-radius: 5px;
            border: 1px solid transparent;
            background: var(--surface);
            color: var(--muted);
            font-size: 12px;
            transition: 0.15s;
            white-space: nowrap;
            .step-number,
            .step-label {
              overflow: hidden;
              text-overflow: ellipsis;
            }
            &.done {
              background: var(--green-bg);
              color: var(--green);
              border-color: rgba(31, 147, 102, 0.2);
            }
            &.decision {
              border-style: dashed;
              border-color: var(--amber);
            }
            &.active {
              background: var(--blue);
              color: #fff;
              border-color: var(--blue);
              box-shadow: 0 2px 6px rgba(57, 120, 216, 0.24);
              &.decision {
                background: var(--amber);
                border-color: var(--amber);
                color: #fff;
              }
            }
          }
        }
        .council-layout {
          display: grid;
          grid-template-columns: minmax(0, 1fr) clamp(250px, 35%, 360px);
          grid-template-rows: minmax(0, 1fr);
          gap: 10px;
          min-height: 0;
          flex: 1;
          grid-template:
            "hall feed" minmax(0, 1fr)
            "composer feed" auto / minmax(0, 1fr) clamp(250px, 35%, 360px);
          .council-hall-slot {
            grid-area: hall;
          }
          .hall-composer,
          .council-actions-slot {
            grid-area: composer;
          }
          .right-rail {
            grid-area: feed;
            display: flex;
            flex-direction: column;
            min-width: 0;
            min-height: 0;
            background: var(--surface);
            border: 1px solid var(--line);
            border-radius: 12px;
            overflow: hidden;
            .rail-head {
              display: flex;
              align-items: center;
              justify-content: space-between;
              gap: 8px;
              padding: 9px 12px;
              border-bottom: 1px solid var(--line);
              background: var(--surface-2);
              flex-shrink: 0;
              .rail-head-title {
                display: flex;
                align-items: center;
                gap: 6px;
                font-size: 14px;
                color: var(--text);
              }
              .rail-filter {
                display: flex;
                gap: 4px;
                .filter-chip {
                  border: 1px solid var(--line);
                  background: var(--surface);
                  color: var(--text-2);
                  border-radius: 6px;
                  padding: 2px 8px;
                  font-size: 12px;
                  &.active {
                    background: var(--blue-soft);
                    border-color: var(--blue-border);
                    color: var(--blue);
                  }
                }
              }
            }
            .selected-off-drawer {
              border-bottom: 1px solid var(--line);
              background: var(--surface);
              flex-shrink: 0;
              .off-hero-compact {
                display: flex;
                align-items: center;
                gap: 9px;
                padding: 8px 11px;
                cursor: pointer;
                .off-hero-portrait {
                  width: 42px;
                  height: 46px;
                  flex: 0 0 42px;
                  border-radius: 10px;
                  overflow: hidden;
                  background: radial-gradient(
                    circle at 50% 35%,
                    #fffdf8,
                    #f1e4ce
                  );
                  border: 1.5px solid #d9c29c;
                  box-shadow: 0 2px 6px rgba(60, 40, 18, 0.1);
                }
                .off-title {
                  min-width: 0;
                  flex: 1;
                  .off-model {
                    display: block;
                    font-size: 12px;
                    color: var(--muted);
                    margin-top: 1px;
                  }
                }
                .drawer-toggle {
                  &::before {
                    content: "展开 ▾";
                  }
                }
              }
              &[open] {
                .off-hero-compact {
                  .drawer-toggle {
                    &::before {
                      content: "收起 ▴";
                    }
                  }
                }
              }
              .off-duties-body {
                padding: 0 11px 9px;
                display: flex;
                flex-direction: column;
                gap: 6px;
                align-items: center;
                flex-direction: row;
                flex-wrap: wrap;
                .duty-tag {
                  display: inline-flex;
                  align-items: center;
                  gap: 3px;
                  font-size: 12px;
                  padding: 2px 7px;
                  border-radius: 6px;
                  border: 1px solid transparent;
                  &.primary {
                    background: var(--blue-soft);
                    color: var(--blue);
                    border-color: var(--blue-border);
                  }
                  &.inherited {
                    background: var(--amber-bg);
                    color: var(--amber);
                    border-color: rgba(184, 118, 25, 0.28);
                  }
                }
              }
            }
            .rail-feed-body {
              flex: 1;
              min-height: 0;
              overflow-y: auto;
              padding: 10px 11px;
              display: flex;
              flex-direction: column;
              gap: 8px;
              background: var(--surface-2);
              .council-records {
                .council-record {
                  padding: 5px 7px;
                  border-bottom: 1px solid var(--line);
                  overflow-wrap: anywhere;
                  .record-summary {
                    cursor: pointer;
                  }
                }
              }
              .empty-work {
                .empty-scroll {
                  font-size: 24px;
                }
              }
            }
          }
          .hall-composer {
            background: var(--surface);
            border: 1px solid var(--line);
            border-radius: 10px;
            padding: 8px 10px;
            display: flex;
            flex-direction: column;
            gap: 6px;
            flex-shrink: 0;
            .composer-card {
              display: contents;
              .composer-input {
                min-width: 0;
                padding: 6px 9px;
                border: 1px solid var(--line-strong);
                border-radius: 8px;
                background: var(--surface);
                resize: vertical;
                color: inherit;
                outline: none;
                transition: 0.15s;
                &:focus {
                  border-color: var(--blue);
                  box-shadow: 0 0 0 3px rgba(57, 120, 216, 0.12);
                }
              }
              .composer-actions {
                display: flex;
                align-items: center;
                flex-wrap: wrap;
                gap: 5px;
                justify-content: space-between;
                font-size: 13px;
                color: var(--text-2);
                > .btn:only-child {
                  margin-left: auto;
                }
              }
            }
          }
        }
      }
      &.intel-shell {
        display: flex;
        flex-direction: column;
        flex: 1;
        min-height: 0;
        overflow: hidden;
        background: var(--surface);
        .intel-toolbar {
          padding: 8px 16px;
          border-bottom: 1px solid var(--line);
          background: var(--surface);
          display: flex;
          align-items: center;
          justify-content: space-between;
          gap: 10px;
          flex-wrap: wrap;
          flex-shrink: 0;
          .combo-strip {
            display: flex;
            align-items: center;
            gap: 6px;
            flex-wrap: wrap;
            .model-chip {
              display: inline-flex;
              align-items: stretch;
              border: 1px solid var(--line);
              border-radius: 8px;
              background: var(--surface);
              font-size: 13px;
              &:hover,
              &.selected {
                border-color: var(--blue-border);
              }
              &.selected {
                background: var(--blue-soft);
              }
              .model-choice {
                display: inline-flex;
                min-height: 32px;
                align-items: center;
                gap: 8px;
                padding: 3px 9px;
                box-sizing: border-box;
                white-space: nowrap;
                cursor: pointer;
                &:has(.model-choice-input:disabled) {
                  cursor: default;
                }
                .model-name {
                  color: var(--text);
                }
                .model-status {
                  font-size: 12px;
                }
                .model-choice-input {
                  margin: 0;
                }
              }
              .model-open {
                display: grid;
                width: 30px;
                place-items: center;
                padding: 0;
                border: 0;
                border-left: 1px solid var(--line);
                border-radius: 0 7px 7px 0;
                background: transparent;
                color: var(--text-2);
                cursor: pointer;
                &:hover:not(:disabled) {
                  background: var(--blue-soft);
                  color: var(--blue);
                }
              }
            }
          }
        }
        .intel-workspace {
          flex: 1;
          min-width: 0;
          display: flex;
          flex-direction: column;
          overflow: hidden;
          background: var(--surface);
          .intel-docket {
            display: flex;
            flex: 1;
            min-height: 0;
            .intel-scroll {
              flex: 1;
              min-height: 0;
              overflow: auto;
              padding: 12px 16px;
              display: flex;
              flex-direction: column;
              gap: 18px;
              background: var(--surface-2);
              .question-round {
                .answers {
                  .turn-answer {
                    &.answer-card {
                      .answer-error,
                      .answer-wait {
                        margin: 0;
                        padding: 8px 12px;
                      }
                      .answer-error {
                        &.failed {
                          background: var(--red-bg);
                        }
                      }
                      .answer-foot {
                        .btn[aria-pressed="true"] {
                          border-color: var(--blue-border);
                          background: var(--blue-soft);
                          color: var(--blue);
                        }
                      }
                    }
                  }
                }
              }
            }
          }
          .intel-composer-wrap {
            padding: 10px 16px 12px;
            border-top: 1px solid var(--line);
            background: var(--surface);
            display: flex;
            flex-direction: column;
            gap: 7px;
            flex-shrink: 0;
            .composer-card {
              .composer-input {
                min-width: 0;
                padding: 6px 9px;
                border: 1px solid var(--line-strong);
                border-radius: 8px;
                background: var(--surface);
                resize: vertical;
                color: inherit;
                outline: none;
                transition: 0.15s;
                &:focus {
                  border-color: var(--blue);
                  box-shadow: 0 0 0 3px rgba(57, 120, 216, 0.12);
                }
              }
              .composer-actions {
                display: flex;
                align-items: center;
                flex-wrap: wrap;
                gap: 5px;
                justify-content: space-between;
                font-size: 13px;
                color: var(--text-2);
                > .btn:only-child {
                  margin-left: auto;
                }
              }
              .followup-title {
                display: flex;
                align-items: center;
                flex-wrap: wrap;
                gap: 5px;
              }
            }
          }
        }
      }
      .transcript {
        .question-round {
          min-width: 0;
          .turn-q {
            color: var(--text);
            font-size: 13.5px;
            border-radius: 0 6px 6px 0;
            padding: 5px 9px;
            border-left: 2.5px solid var(--blue);
            background: var(--surface-2);
            margin: 0 0 7px;
            overflow-wrap: anywhere;
          }
          .answers {
            display: grid;
            gap: 12px;
            align-items: start;
            align-content: start;
            .turn-answer {
              min-width: 0;
              &[aria-busy="true"] {
                outline: 1px solid var(--blue);
                outline-offset: -1px;
              }
              .answer-status {
                background: var(--blue-soft);
                color: var(--blue);
                white-space: nowrap;
                &.done {
                  background: var(--green-bg);
                  color: var(--green);
                }
                &.error {
                  background: var(--red-bg);
                  color: var(--red);
                }
                &.interrupted {
                  background: var(--amber-bg);
                  color: var(--amber);
                }
              }
              .answer-text,
              .answer-error,
              .answer-wait {
                overflow-wrap: anywhere;
              }
              .answer-error,
              .answer-wait {
                margin: 6px 9px;
              }
              .answer-error {
                color: var(--text-2);
                &.failed {
                  color: var(--red);
                }
              }
              &.feed-card {
                background: var(--surface);
                border: 1px solid var(--line);
                border-radius: 9px;
                overflow: hidden;
                box-shadow: var(--shadow-sm);
                flex-shrink: 0;
                .feed-card-head {
                  display: flex;
                  align-items: center;
                  justify-content: space-between;
                  gap: 6px;
                  padding: 7px 10px;
                  border-bottom: 1px solid var(--line);
                  background: var(--surface);
                }
                .feed-card-body {
                  padding: 8px 10px;
                  font-size: 13.5px;
                  color: var(--text-2);
                  line-height: 1.55;
                  :deep(thead) {
                    background: var(--surface-3);
                  }
                  :deep(tbody tr:nth-child(even)) {
                    background: var(--color-panel-soft);
                  }
                  :deep(pre code) {
                    font-family: Consolas, "Cascadia Code", monospace;
                    line-height: 1.55;
                  }
                }
              }
              &.answer-card {
                display: flex;
                flex-direction: column;
                overflow: hidden;
                transition: 0.15s;
                .answer-head {
                  padding: 9px 12px;
                  border-bottom: 1px solid var(--line);
                  display: flex;
                  align-items: center;
                  justify-content: space-between;
                  background: var(--surface);
                }
              }
              .answer-foot {
                border-top: 1px solid var(--line);
                padding: 7px 10px;
                display: flex;
                justify-content: flex-start;
                align-items: center;
                background: var(--surface);
                gap: 6px;
                flex-wrap: wrap;
              }
            }
            &.cols-1 {
              grid-template-columns: 1fr;
            }
            &.cols-2 {
              grid-template-columns: repeat(2, minmax(0, 1fr));
            }
            &.cols-3 {
              grid-template-columns: repeat(3, minmax(0, 1fr));
            }
          }
        }
      }
    }
    .content {
      min-height: 0;
      flex: 1;
      overflow: auto;
      padding: 14px 18px;
      background: var(--surface);
      .record-list {
        display: grid;
        gap: 10px;
        padding: 0;
        list-style: none;
        .record-card {
          padding: 13px 15px;
          display: grid;
          gap: 7px;
          &.record-open {
            width: 100%;
            grid-template-columns: 1fr auto auto;
            align-items: center;
            text-align: left;
            cursor: pointer;
          }
          .record-title {
            flex: 1;
            overflow-wrap: anywhere;
            .record-date {
              display: block;
              color: var(--muted);
            }
          }
          .plan-tasks {
            display: grid;
            gap: 5px;
            margin: 0;
            padding: 0;
            list-style: none;
            .task-item {
              display: flex;
              align-items: center;
              gap: 9px;
              padding: 8px 10px;
              border: 1px solid var(--line);
              border-radius: 8px;
              background: var(--surface-2);
              font-size: 14px;
              justify-content: space-between;
            }
          }
          .plan-header {
            .record-action {
              color: inherit;
            }
          }
        }
      }
    }
    &.academy {
      --paper: #fffdf9;
      --paper-soft: #faf4e8;
      --paper-band: #f2e8d7;
      --paper-line: #dfd0b8;
      --paper-edge: #d5be98;
      --ink: #342416;
      --ink-soft: #795f45;
      --seal: #962f2f;
      --seal-deep: #752323;
      --blue: var(--seal);
      --blue-border: var(--paper-edge);
      --blue-soft: var(--paper-band);
      --portrait: #f4e8d1;
      --paper-shadow: 0 3px 12px #58381612;
      color: var(--ink);
      .page-head {
        border-color: var(--paper-line);
        min-height: 52px;
        padding: 7px 16px;
        :root[data-theme="dark"] & {
          background: linear-gradient(var(--paper), var(--paper-soft));
        }
        .preset-toolbar {
          min-width: 0;
          gap: 9px;
          .preset-group {
            flex-wrap: wrap;
            gap: 2px;
            padding: 2px;
            border: 1px solid var(--paper-line);
            border-radius: 8px;
            background: var(--paper);
            .org-select,
            .btn {
              border-color: transparent;
              background: transparent;
            }
          }
        }
        .head-actions {
          .academy-primary {
            border-color: var(--seal-deep);
            background: linear-gradient(135deg, var(--seal), var(--seal-deep));
            color: #fff7e7;
            &:hover:not(:disabled) {
              border-color: var(--seal-deep);
              background: var(--seal);
              color: #fff7e7;
            }
          }
        }
      }
      .org-select,
      .btn {
        border-color: var(--paper-line);
        background: var(--paper);
        color: var(--ink-soft);
        &:hover:not(:disabled),
        &[aria-pressed="true"] {
          border-color: var(--paper-edge);
          background: var(--paper-band);
          color: var(--seal);
        }
      }
      .academy-seal {
        display: grid;
        width: 27px;
        height: 27px;
        flex: none;
        place-items: center;
        border: 1px solid #d9b26f;
        border-radius: 6px;
        background: linear-gradient(145deg, var(--seal), var(--seal-deep));
        color: #fff3da;
        font-family: "Songti SC", SimSun, serif;
        font-size: 16px;
        line-height: 1;
      }
      .intel-shell {
        .intel-toolbar {
          border-color: var(--paper-line);
          padding: 8px 16px;
          :root[data-theme="dark"] & {
            background: linear-gradient(var(--paper-soft), var(--paper-band));
          }
          .combo-strip {
            min-width: 0;
            gap: 7px;
            .model-chip {
              border-color: var(--paper-line);
              background: var(--paper);
              &.selected {
                border-color: var(--paper-edge);
                background: var(--paper);
                box-shadow: var(--paper-shadow);
              }
              .model-choice {
                min-height: 34px;
                gap: 6px;
                .model-choice-input {
                  accent-color: var(--seal);
                }
                .model-name {
                  color: var(--ink);
                }
                .model-status {
                  padding: 0 6px;
                  border-radius: 10px;
                  background: var(--connection-bg, var(--surface-3));
                  font-size: 11px;
                }
                .scholar-alias {
                  color: var(--ink-soft);
                  font-size: 11px;
                }
              }
              .model-open {
                border-left-color: var(--paper-line);
                color: var(--ink-soft);
              }
            }
          }
          .academy-view-controls {
            flex-wrap: wrap;
            margin-left: auto;
            .view-toggle {
              border-color: var(--paper-line);
              background: var(--paper);
            }
          }
        }
        .intel-workspace {
          .intel-docket {
            .intel-scroll {
              padding: 16px clamp(12px, 2vw, 24px) 22px;
              :root[data-theme="dark"] & {
                background-color: var(--paper-band);
                background-image:
                  linear-gradient(to right, #9170480c 1px, transparent 1px),
                  linear-gradient(to bottom, #9170480c 1px, transparent 1px),
                  radial-gradient(
                    ellipse at 50% 12%,
                    var(--paper),
                    transparent 80%
                  );
                background-size:
                  48px 48px,
                  48px 48px,
                  100% 100%;
              }
              .academy-empty {
                display: grid;
                justify-items: center;
                gap: 9px;
                box-sizing: border-box;
                width: min(100%, 510px);
                margin: auto;
                padding: 24px 16px;
                border: 1px solid var(--paper-line);
                border-radius: 15px;
                background: var(--paper);
                box-shadow: var(--paper-shadow);
                text-align: center;
                .academy-seal {
                  width: 48px;
                  height: 48px;
                  border-radius: 12px;
                  font-size: 25px;
                }
                .academy-empty-title,
                .academy-empty-message {
                  margin: 0;
                  color: var(--ink-soft);
                  font-size: 13px;
                }
                .academy-empty-title {
                  color: var(--ink);
                  font-size: 17px;
                }
                .academy-prompts {
                  justify-content: center;
                  flex-wrap: wrap;
                  .btn {
                    border-radius: 16px;
                  }
                }
              }
              .academy-compare {
                padding: 12px 14px;
                border: 1px solid var(--paper-line);
                border-radius: 11px;
                background: linear-gradient(
                  110deg,
                  var(--paper),
                  var(--paper-soft)
                );
                box-shadow: var(--paper-shadow);
                .academy-compare-question {
                  margin: 8px 0;
                  overflow-wrap: anywhere;
                }
                .academy-matrix {
                  overflow: auto;
                  .academy-matrix-table {
                    width: 100%;
                    border-collapse: collapse;
                    font-size: 13px;
                    .matrix-heading,
                    .matrix-cell {
                      padding: 7px 9px;
                      border: 1px solid var(--paper-line);
                      text-align: left;
                    }
                    .matrix-heading {
                      background: var(--paper-band);
                      white-space: nowrap;
                    }
                    .matrix-cell {
                      overflow-wrap: anywhere;
                    }
                  }
                }
              }
              .question-round {
                .academy-decree {
                  display: flex;
                  flex-wrap: wrap;
                  align-items: flex-start;
                  gap: 9px;
                  margin-bottom: 11px;
                  padding: 9px 12px;
                  border: 1px solid var(--paper-line);
                  border-left: 4px solid var(--seal);
                  border-radius: 11px;
                  background: linear-gradient(
                    110deg,
                    var(--paper),
                    var(--paper-soft)
                  );
                  box-shadow: var(--paper-shadow);
                  .academy-question {
                    min-width: 0;
                    flex: 1;
                    .question-text {
                      margin: 0;
                      white-space: pre-wrap;
                      overflow-wrap: anywhere;
                    }
                    .question-meta {
                      color: var(--ink-soft);
                    }
                  }
                  .academy-decree-actions {
                    gap: 3px;
                    margin-left: auto;
                  }
                }
                .answers {
                  .turn-answer {
                    &.answer-card {
                      border-color: var(--paper-line);
                      border-radius: 12px;
                      background: var(--paper);
                      box-shadow: var(--paper-shadow);
                      &[data-adopted] {
                        border-color: var(--seal);
                      }
                      .answer-head {
                        gap: 6px;
                        padding: 9px 11px;
                        border-color: var(--paper-line);
                        background: linear-gradient(
                          var(--paper-soft),
                          var(--paper)
                        );
                        .scholar-brand {
                          display: flex;
                          min-width: 0;
                          flex-wrap: wrap;
                          align-items: center;
                          gap: 6px;
                          .scholar-alias {
                            color: var(--ink-soft);
                            font-size: 11px;
                          }
                        }
                      }
                      .answer-wait {
                        color: var(--ink-soft);
                        font-size: 13px;
                        .academy-skeleton {
                          display: grid;
                          gap: 6px;
                          margin: 4px 0 8px;
                          .skeleton-line {
                            height: 6px;
                            border-radius: 5px;
                            background: var(--paper-band);
                            &:nth-child(2) {
                              width: 78%;
                            }
                            &:nth-child(3) {
                              width: 58%;
                            }
                          }
                        }
                      }
                      .answer-foot {
                        border-color: var(--paper-line);
                        background: var(--paper-soft);
                        .academy-adoption {
                          flex-wrap: wrap;
                          gap: 4px;
                          margin-left: auto;
                        }
                      }
                    }
                  }
                }
              }
            }
          }
          .intel-composer-wrap {
            padding: 10px clamp(12px, 2vw, 24px) 12px;
            border-color: var(--paper-line);
            :root[data-theme="dark"] & {
              background: linear-gradient(var(--paper-band), var(--paper-soft));
            }
            .composer-card {
              display: flex;
              flex-direction: column;
              overflow: hidden;
              border: 1px solid var(--paper-edge);
              border-radius: 12px;
              background: var(--paper);
              box-shadow: var(--paper-shadow);
              &:focus-within {
                border-color: var(--seal);
              }
              .academy-carry,
              .followup-title,
              .composer-actions {
                padding: 6px 10px;
                background: var(--paper-soft);
                color: var(--ink-soft);
              }
              .academy-carry {
                display: flex;
                max-height: 86px;
                align-items: center;
                flex-wrap: wrap;
                gap: 5px;
                overflow: auto;
                border-bottom: 1px solid var(--paper-line);
              }
              .followup-title {
                justify-content: space-between;
              }
              .composer-input {
                min-height: 50px;
                max-height: 138px;
                padding: 10px 13px;
                border: 0;
                border-radius: 0;
                background: transparent;
                color: var(--ink);
                resize: none;
                &:focus {
                  box-shadow: none;
                }
              }
              .composer-actions {
                border-top: 1px solid var(--paper-line);
                .academy-composer-selection {
                  .academy-mini-portraits {
                    gap: 0;
                  }
                }
                .btn.primary {
                  border-color: var(--seal-deep);
                  background: linear-gradient(
                    135deg,
                    var(--seal),
                    var(--seal-deep)
                  );
                  color: #fff7e7;
                  &:hover:not(:disabled) {
                    border-color: var(--seal-deep);
                    background: var(--seal);
                    color: #fff7e7;
                  }
                }
              }
            }
          }
        }
      }
    }
  }
  .view-toggle {
    display: inline-flex;
    background: var(--surface-2);
    border: 1px solid var(--line);
    border-radius: 7px;
    padding: 2px;
    gap: 2px;
    .view-toggle-button {
      border: 0;
      background: transparent;
      padding: 3px 8px;
      border-radius: 5px;
      color: var(--text-2);
      font-size: 13px;
      white-space: nowrap;
      &[aria-pressed="true"] {
        background: var(--blue-soft);
        color: var(--blue);
      }
    }
  }
  .empty-work,
  .page-empty {
    display: grid;
    min-height: 100px;
    flex: 1;
    place-content: center;
    justify-items: center;
    padding: 8px;
    color: var(--muted);
    text-align: center;
  }
  .page-empty {
    min-height: 160px;
  }
}

:root[data-theme="dark"] {
  .zhishu-workspace {
    --surface: #1a212e;
    --surface-2: #1f2736;
    --surface-3: #263042;
    --line: #2b3548;
    --line-strong: #3a475f;
    --text: #edf2f7;
    --text-2: #cbd5e1;
    --muted: #8b9bb4;
    --blue: #4e8df0;
    --blue-hover: #3c7be0;
    --blue-soft: #1e2f4d;
    --blue-border: #2c4875;
    --green: #34c38f;
    --green-bg: #14332a;
    --amber: #f1b44c;
    --amber-bg: #382b16;
    --red: #f46a6a;
    --red-bg: #3b1d22;
    --purple: #9d85ff;
    --purple-bg: #2a2247;
    .main {
      &.academy {
        --paper: #202636;
        --paper-soft: #1d2432;
        --paper-band: #171d28;
        --paper-line: #3c4253;
        --paper-edge: #766249;
        --ink: #f3eadb;
        --ink-soft: #c7b499;
        --seal: #be5955;
        --seal-deep: #873631;
        --portrait: #6a533d;
        --paper-shadow: 0 3px 12px #090d1940;
      }
    }
  }
}
</style>
