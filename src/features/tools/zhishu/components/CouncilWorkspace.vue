<template>
  <main class="council-page" :class="{ 'record-preview': readOnly }">
    <header class="page-head">
      <WorkspacePresetToolbar v-if="!readOnly" :workspace="workspace" />
      <span v-else class="record-preview-title" :title="topic">{{
        topic
      }}</span>
      <button
        v-if="!readOnly"
        type="button"
        class="workspace-btn small new-topic"
        :disabled="workspace.working || workspace.opening"
        @click="workspace.newSession"
      >
        <Plus :size="15" aria-hidden="true" />新议题
      </button>
    </header>
    <div class="conversation">
      <p
        v-if="!readOnly && workspace.notice"
        class="workspace-notice"
        role="status"
      >
        {{ workspace.notice }}
      </p>
      <div
        class="council-layout"
        :class="{
          'has-composer': showComposer,
          'hall-collapsed': hallCollapsed
        }"
      >
        <CouncilHall
          v-show="!hallCollapsed"
          :id="hallId"
          class="council-hall-slot"
          :seats="seats"
          :active-seat="selectedOfficer"
          :topic="topic"
          :ready-models="workspace.readyModels"
          :can-switch-model="!readOnly && workspace.canSwitchCouncilModel"
          :can-configure-deep-seek="!readOnly"
          @select="
            (id) => {
              selectedOfficer = id
              tab = 'discussion'
            }
          "
          @change-model="workspace.changeCouncilModel"
          @open-model-settings="deepSeekSettingsRole = $event"
        />
        <section class="review-panel" aria-label="议事详情">
          <header class="review-bar">
            <div class="review-tabs" role="group" aria-label="查看会商内容">
              <button
                type="button"
                class="review-tab"
                :aria-pressed="tab === 'discussion'"
                @click="tab = 'discussion'"
              >
                <MessagesSquare :size="16" aria-hidden="true" />
                讨论记录
              </button>
              <button
                type="button"
                class="review-tab"
                :aria-pressed="tab === 'decision'"
                @click="tab = 'decision'"
              >
                <FileCheck2 :size="16" aria-hidden="true" />
                议决书
              </button>
            </div>
            <div class="review-tools">
              <button
                class="workspace-btn small hall-toggle"
                type="button"
                :aria-expanded="!hallCollapsed"
                :aria-controls="hallId"
                @click="hallCollapsed = !hallCollapsed"
              >
                {{ hallCollapsed ? "展开圆桌" : "收起圆桌" }}
              </button>
              <span
                class="review-status"
                :data-state="
                  session?.ruling?.verdict ||
                  (decision
                    ? 'pending'
                    : workspace.councilWorking && !readOnly
                      ? 'running'
                      : undefined)
                "
              >
                {{ status }}
              </span>
            </div>
          </header>
          <div v-if="tab === 'discussion'" class="review-body discussion-feed">
            <div v-if="selectedOfficer" class="review-filter">
              <span
                ><ListFilter :size="15" aria-hidden="true" />{{
                  names[selectedOfficer]
                }}</span
              >
              <button
                type="button"
                class="workspace-btn small"
                @click="selectedOfficer = ''"
              >
                显示全部
              </button>
            </div>
            <div v-if="!discussion.length" class="review-empty">
              <MessagesSquare :size="24" aria-hidden="true" />
              <p>{{ session ? "暂无讨论记录" : "提交议题后开始讨论" }}</p>
            </div>
            <ol v-else class="review-timeline">
              <li
                v-for="message in discussion"
                :key="message.id"
                class="timeline-entry"
                :data-kind="message.senderId"
                :aria-busy="!readOnly && message.status === 'running'"
              >
                <details
                  class="timeline-disclosure"
                  :open="message === discussion.at(-1)"
                >
                  <summary class="timeline-summary">
                    <span class="timeline-heading">
                      <span class="timeline-author">{{
                        names[message.senderId]
                      }}</span>
                      <span class="timeline-kind">{{
                        message.action
                          ? councilTools[message.action]?.label || "提交议决"
                          : message.senderId === "user"
                            ? message.contextRefs
                              ? "退回复议"
                              : message.id === "1"
                                ? "议题"
                                : "补充说明"
                            : message.status === "done"
                              ? "答复"
                              : answerLabel(message.status)
                      }}</span>
                    </span>
                    <time class="review-time">{{
                      new Date(
                        message.completedAt || message.createdAt
                      ).toLocaleTimeString("zh-CN")
                    }}</time>
                    <ChevronDown
                      class="disclosure-icon"
                      :size="15"
                      aria-hidden="true"
                    />
                    <span
                      v-if="message.targets || message.toolNames"
                      class="timeline-target"
                    >
                      {{
                        message.targets
                          ? message.targets.map((id) => names[id]).join("、")
                          : message.toolNames
                              .map((name) => councilTools[name].label)
                              .join("、")
                      }}
                    </span>
                  </summary>
                  <div class="timeline-body">
                    <p v-if="message.contextRefs" class="timeline-reference">
                      参考
                      {{
                        message.contextRefs
                          .map(
                            (id) =>
                              `#${id} ${names[messagesById.get(id)?.senderId]}`
                          )
                          .join("、")
                      }}
                    </p>
                    <p v-if="message.error" class="timeline-error">
                      {{ message.error }}
                    </p>
                    <MarkdownContent
                      v-if="message.text"
                      :text="message.text"
                      disable-external-content
                    />
                    <button
                      v-if="message.text && !readOnly"
                      type="button"
                      class="workspace-btn small timeline-copy"
                      @click="workspace.copyAnswer(message.text)"
                    >
                      <Copy :size="13" aria-hidden="true" />复制正文
                    </button>
                  </div>
                </details>
              </li>
            </ol>
          </div>
          <div v-else class="review-body decision-view">
            <article v-if="decision" class="decision-document">
              <header class="decision-head">
                <span class="decision-symbol"
                  ><FileCheck2 :size="21" aria-hidden="true"
                /></span>
                <div class="decision-meta">
                  <span>{{ names[decision.senderId] }}</span>
                  <time class="review-time">{{
                    new Date(decision.createdAt).toLocaleString("zh-CN")
                  }}</time>
                </div>
                <button
                  v-if="!readOnly"
                  type="button"
                  class="workspace-btn small"
                  aria-label="复制议决书"
                  @click="workspace.copyAnswer(decision.text)"
                >
                  <Copy :size="14" aria-hidden="true" />复制
                </button>
              </header>
              <div class="decision-body">
                <MarkdownContent
                  :text="decision.text"
                  disable-external-content
                />
                <div v-if="session.ruling?.note" class="decision-note">
                  <span>裁决意见</span>
                  <p>{{ session.ruling.note }}</p>
                </div>
              </div>
            </article>
            <div v-else class="review-empty">
              <FileCheck2 :size="24" aria-hidden="true" />
              <p>暂无议决书</p>
            </div>
            <section
              v-if="previousDecisions.length"
              class="decision-history"
              aria-label="此前议决"
            >
              <h2 class="history-title">
                <History :size="15" aria-hidden="true" />此前议决
              </h2>
              <details
                v-for="entry in previousDecisions"
                :key="entry.id"
                class="history-entry"
              >
                <summary class="history-summary">
                  <time class="review-time">{{
                    new Date(entry.createdAt).toLocaleString("zh-CN")
                  }}</time>
                  <ChevronDown
                    class="disclosure-icon"
                    :size="15"
                    aria-hidden="true"
                  />
                </summary>
                <div class="history-body">
                  <MarkdownContent
                    :text="entry.text"
                    disable-external-content
                  />
                </div>
              </details>
            </section>
          </div>
          <footer
            v-if="
              !readOnly &&
              session &&
              !session.ruling &&
              taskStatus !== 'awaiting_input'
            "
            class="council-actions"
          >
            <template v-if="decision">
              <input
                v-model.trim="workspace.decisionNote"
                class="ruling-input"
                maxlength="2000"
                aria-label="裁决意见"
                placeholder="填写裁决意见（选填）"
              />
              <div class="ruling-buttons">
                <button
                  type="button"
                  class="workspace-btn small"
                  :disabled="workspace.working"
                  @click="workspace.ruleCouncil('revise')"
                >
                  退回复议
                </button>
                <button
                  type="button"
                  class="workspace-btn small"
                  :disabled="workspace.working"
                  @click="workspace.ruleCouncil('rejected')"
                >
                  驳回并归档
                </button>
                <button
                  type="button"
                  class="workspace-btn small primary"
                  :disabled="workspace.working"
                  @click="workspace.ruleCouncil('approved')"
                >
                  批准并归档
                </button>
              </div>
            </template>
            <button
              v-else-if="workspace.councilWorking"
              type="button"
              class="workspace-btn small"
              @click="workspace.stopAll"
            >
              暂停议事
            </button>
            <button
              v-else
              type="button"
              class="workspace-btn small primary"
              :disabled="workspace.working || !workspace.connected"
              @click="workspace.continueCouncil"
            >
              继续议事
            </button>
          </footer>
        </section>
        <WorkspaceComposer v-if="showComposer" :workspace="workspace" />
      </div>
    </div>
    <ElDialog
      v-if="!readOnly"
      :model-value="Boolean(deepSeekSettingsSeat)"
      :title="`${deepSeekSettingsSeat?.name || ''} · DeepSeek 设置`"
      width="min(420px, calc(100vw - 24px))"
      align-center
      destroy-on-close
      @update:model-value="!$event && (deepSeekSettingsRole = '')"
    >
      <div v-if="deepSeekSettingsSeat" class="council-model-settings">
        <label class="seat-model-field">
          席位模型
          <select
            class="seat-model-select"
            value="deepseek"
            :disabled="!workspace.canSwitchCouncilModel"
            @change="
              workspace.changeCouncilModel(
                deepSeekSettingsSeat.id,
                $event.target.value
              )
            "
          >
            <option
              v-if="
                !workspace.readyModels.some((model) => model.id === 'deepseek')
              "
              value="deepseek"
            >
              DeepSeek
            </option>
            <option
              v-for="model in workspace.readyModels"
              :key="model.id"
              :value="model.id"
            >
              {{ model.name }}
            </option>
          </select>
        </label>
        <DeepSeekModeSwitches
          :modes="workspace.councilDeepSeekModes(deepSeekSettingsSeat.id)"
          :disabled="workspace.working || workspace.opening"
          @toggle="
            workspace.toggleDeepSeekMode($event, deepSeekSettingsSeat.id)
          "
        />
      </div>
    </ElDialog>
  </main>
</template>

<script setup>
import { computed, ref, useId, watch } from "vue"
import { ElDialog } from "element-plus"
import "element-plus/es/components/dialog/style/css"
import {
  ChevronDown,
  Copy,
  FileCheck2,
  History,
  ListFilter,
  MessagesSquare,
  Plus
} from "lucide-vue-next"
import {
  councilRoles,
  councilTaskStatus,
  councilTools,
  isCouncilDecision
} from "../council"
import { answerLabel, modelName, statusLabel } from "../models"
import MarkdownContent from "@/components/MarkdownContent.vue"
import WorkspacePresetToolbar from "./WorkspacePresetToolbar.vue"
import WorkspaceComposer from "./WorkspaceComposer.vue"
import CouncilHall from "./CouncilHall.vue"
import DeepSeekModeSwitches from "./DeepSeekModeSwitches.vue"

const props = defineProps({
  workspace: { type: Object, required: true },
  record: Object
})
const readOnly = computed(() => Boolean(props.record))
const session = computed(() => props.record?.council || props.workspace.council)
const taskStatus = computed(() => councilTaskStatus(session.value))
const showComposer = computed(
  () =>
    !readOnly.value && (!session.value || taskStatus.value === "awaiting_input")
)
const topic = computed(
  () => session.value?.messages[0].text || props.workspace.question
)
const names = {
  user: "皇帝",
  ...Object.fromEntries(councilRoles.map((role) => [role.id, role.name]))
}
const tab = ref("discussion")
const selectedOfficer = ref("")
const deepSeekSettingsRole = ref("")
// 圆桌折叠仅调整布局，保留当前席位和讨论筛选。
const hallCollapsed = ref(false)
const hallId = useId()
const messages = computed(() => session.value?.messages || [])
const messagesById = computed(
  () => new Map(messages.value.map((message) => [message.id, message]))
)
const decision = computed(() =>
  isCouncilDecision(messages.value.at(-1)) &&
  (taskStatus.value === "ready_to_archive" || taskStatus.value === "archived")
    ? messages.value.at(-1)
    : null
)
const previousDecisions = computed(() =>
  messages.value.filter(
    (message) => isCouncilDecision(message) && message !== decision.value
  )
)
const discussion = computed(() =>
  messages.value
    .filter(
      (message) =>
        !isCouncilDecision(message) &&
        (!selectedOfficer.value ||
          message.senderId === selectedOfficer.value ||
          message.targets?.includes(selectedOfficer.value))
    )
    .sort(
      (a, b) => (a.completedAt || a.createdAt) - (b.completedAt || b.createdAt)
    )
)
const status = computed(() => {
  if (!session.value) return "待提交议题"
  if (session.value.ruling)
    return session.value.ruling.verdict === "approved" ? "已批准" : "已驳回"
  if (taskStatus.value === "ready_to_archive") return "待确认归档"
  if (taskStatus.value === "awaiting_input") return "等待补充"
  if (readOnly.value) return "议事记录"
  return props.workspace.councilWorking ? "会商中" : "待继续"
})
const seats = computed(() =>
  (readOnly.value ? session.value.members : props.workspace.scopeMembers).map(
    (member) => {
      const latest = messages.value.findLast(
        (message) => message.senderId === member.role
      )
      const speaking =
        !readOnly.value &&
        props.workspace.councilWorking &&
        latest?.status === "running"
      return {
        ...member,
        id: member.role,
        name: names[member.role],
        model: modelName(member.provider),
        status: readOnly.value
          ? "历史记录"
          : statusLabel(props.workspace.memberStatus(member)),
        speaking,
        activity: speaking
          ? member.role === "chair"
            ? "主持中"
            : "正在回答"
          : latest?.status === "done"
            ? "已发言"
            : "待命"
      }
    }
  )
)

// 模型变更后关闭该席位的 DeepSeek 设置。
const deepSeekSettingsSeat = computed(() =>
  seats.value.find(
    (seat) =>
      seat.id === deepSeekSettingsRole.value && seat.provider === "deepseek"
  )
)
watch(deepSeekSettingsSeat, (seat) => {
  if (!seat) deepSeekSettingsRole.value = ""
})

// 新议题清除席位筛选，中书令提交议决后自动打开议决书。
watch(
  () => session.value,
  () => {
    selectedOfficer.value = ""
  }
)
watch(
  decision,
  (value) => {
    tab.value = value ? "decision" : "discussion"
  },
  { immediate: true }
)
</script>

<style scoped lang="less">
.council-page {
  --review-canvas: color-mix(in srgb, var(--surface) 70%, var(--surface-3));
  --review-accent: var(--blue);
  --review-mono: "IBM Plex Mono", Consolas, monospace;
  min-height: 0;

  .council-model-settings {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 14px;
    color: var(--text);

    .seat-model-field {
      display: flex;
      align-items: center;
      gap: 8px;

      .seat-model-select {
        height: var(--workspace-control-height);
        padding-inline: 8px;
        border: 1px solid var(--line-strong);
        border-radius: 7px;
        background: var(--surface);
        color: var(--text);
      }
    }
  }

  &.record-preview {
    display: flex;
    min-width: 0;
    flex: 1;
    flex-direction: column;
  }
  .page-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    min-height: 50px;
    padding: 4px 14px;
    border-bottom: 1px solid var(--line);
    background: var(--surface);
    flex-shrink: 0;

    .new-topic {
      flex: none;
    }
    .record-preview-title {
      min-width: 0;
      overflow: hidden;
      text-overflow: ellipsis;
      white-space: nowrap;
    }
  }
  .conversation {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 8px;
    min-height: 0;
    padding: 12px 14px;
    overflow: hidden;
    background: var(--review-canvas);

    .council-layout {
      display: grid;
      flex: 1;
      gap: 12px;
      min-height: 0;
      grid-template: "hall review" minmax(0, 1fr) / min(54%, 600px) minmax(
          0,
          1fr
        );

      &.has-composer {
        grid-template-areas: "hall review" "composer review";
        grid-template-rows: minmax(0, 1fr) auto;
      }
      &.hall-collapsed {
        grid-template: "review" minmax(0, 1fr) / minmax(0, 1fr);
        &.has-composer {
          grid-template-areas: "review" "composer";
          grid-template-rows: minmax(0, 1fr) auto;
        }
      }
      .council-hall-slot {
        grid-area: hall;
      }
      .hall-composer {
        grid-area: composer;
      }
      .review-panel {
        grid-area: review;
        display: flex;
        flex-direction: column;
        min-width: 0;
        min-height: 0;
        overflow: hidden;
        border: 1px solid var(--line-strong);
        border-radius: 12px;
        background: var(--surface);
        box-shadow: var(--shadow-sm);

        .review-bar {
          display: flex;
          flex: none;
          flex-wrap: wrap;
          align-items: center;
          justify-content: space-between;
          gap: 8px;
          padding: 9px 12px;
          border-bottom: 1px solid var(--line);
          background: var(--surface);

          .review-tabs {
            display: flex;
            flex-wrap: wrap;
            align-items: center;
            gap: 3px;
            padding: 3px;
            border: 1px solid var(--line);
            border-radius: 8px;
            background: var(--review-canvas);

            .review-tab {
              display: inline-flex;
              align-items: center;
              gap: 6px;
              min-height: 30px;
              padding: 4px 9px;
              border: 1px solid transparent;
              border-radius: 5px;
              background: transparent;
              color: var(--text-2);
              font: inherit;
              font-size: 14px;
              white-space: nowrap;
              cursor: pointer;

              &:hover {
                background: var(--surface);
                color: var(--blue);
              }
              &[aria-pressed="true"] {
                border-color: var(--blue-border);
                background: var(--blue-soft);
                color: var(--blue);
              }
              &:focus-visible {
                outline: 2px solid var(--blue);
                outline-offset: 1px;
              }
            }
          }
          .review-tools {
            display: flex;
            flex-wrap: wrap;
            align-items: center;
            gap: 7px;
            .hall-toggle {
              min-height: var(--workspace-control-height);
              justify-content: center;
            }
          }
          .review-status {
            display: inline-flex;
            align-items: center;
            gap: 7px;
            padding: 3px 8px;
            border-radius: 6px;
            background: var(--surface-3);
            color: var(--text-2);
            font-size: 13px;
            white-space: nowrap;

            &::before {
              width: 6px;
              height: 6px;
              border-radius: 50%;
              background: currentColor;
              content: "";
            }
            &[data-state="pending"] {
              background: var(--amber-bg);
              color: var(--amber);
            }
            &[data-state="running"] {
              background: var(--blue-soft);
              color: var(--blue);
            }
            &[data-state="approved"] {
              background: var(--green-bg);
              color: var(--green);
            }
            &[data-state="rejected"] {
              background: var(--red-bg);
              color: var(--red);
            }
          }
        }
        .review-body {
          flex: 1;
          min-width: 0;
          min-height: 0;
          overflow: auto;
          padding: 14px;
          overscroll-behavior: contain;
          background: var(--review-canvas);

          .review-time {
            color: var(--text-2);
            font-family: var(--review-mono);
            font-size: 12px;
            font-variant-numeric: tabular-nums;
            white-space: nowrap;
          }
          .review-empty {
            display: flex;
            flex-direction: column;
            align-items: center;
            justify-content: center;
            gap: 8px;
            min-height: min(100%, 180px);
            padding: 20px 8px;
            color: var(--text-2);
            font-size: 14px;
            text-align: center;
            box-sizing: border-box;

            > :last-child {
              margin: 0;
            }
          }
          .review-filter {
            display: flex;
            flex-wrap: wrap;
            align-items: center;
            justify-content: space-between;
            gap: 8px;
            margin-bottom: 12px;
            padding: 6px 8px;
            border-radius: 7px;
            background: var(--blue-soft);
            color: var(--text-2);
            font-size: 13px;

            > :first-child {
              display: inline-flex;
              align-items: center;
              gap: 6px;
            }
          }
          .review-timeline {
            display: flex;
            flex-direction: column;
            gap: 8px;
            margin: 0;
            padding: 0 0 0 18px;
            list-style: none;
            background: linear-gradient(var(--line-strong), var(--line-strong))
              4px 20px / 1px calc(100% - 36px) no-repeat;

            .timeline-entry {
              --timeline-color: var(--muted);
              position: relative;
              min-width: 0;

              &[data-kind="chair"] {
                --timeline-color: var(--review-accent);
              }
              &[aria-busy="true"] {
                --timeline-color: var(--green);
              }
              &::before {
                position: absolute;
                inset-block-start: 17px;
                inset-inline-start: -17px;
                width: 7px;
                height: 7px;
                border: 1px solid var(--timeline-color);
                border-radius: 50%;
                box-shadow: 0 0 0 3px var(--review-canvas);
                background: var(--timeline-color);
                content: "";
              }
              .timeline-disclosure {
                border: 1px solid var(--line);
                border-radius: 8px;
                background: var(--surface);

                &[open] {
                  border-color: var(--blue-border);
                }
                .timeline-summary {
                  display: grid;
                  grid-template-columns: minmax(0, 1fr) max-content 15px;
                  align-items: center;
                  gap: 4px 8px;
                  padding: 10px;
                  border-radius: 7px;
                  cursor: pointer;

                  &::-webkit-details-marker {
                    display: none;
                  }
                  &:hover {
                    background: var(--review-canvas);
                  }
                  &:focus-visible {
                    outline: 2px solid var(--blue);
                    outline-offset: -2px;
                  }
                  .timeline-heading {
                    display: flex;
                    flex-wrap: wrap;
                    align-items: center;
                    gap: 3px 7px;
                    min-width: 0;

                    .timeline-author {
                      overflow-wrap: anywhere;
                      font-size: 14px;
                    }
                    .timeline-kind {
                      padding: 1px 5px;
                      border-radius: 4px;
                      background: var(--blue-soft);
                      color: var(--review-accent);
                      font-size: 12px;
                    }
                  }
                  .timeline-target {
                    grid-column: 1 / -1;
                    color: var(--text-2);
                    font-size: 12px;
                    overflow-wrap: anywhere;
                  }
                }
                &[open] .timeline-summary .disclosure-icon {
                  transform: rotate(180deg);
                }
                .timeline-body {
                  padding: 10px;
                  border-top: 1px solid var(--line);
                  font-size: 14px;
                  overflow-wrap: anywhere;

                  .timeline-reference,
                  .timeline-error {
                    margin: 0 0 8px;
                    color: var(--text-2);
                    font-size: 13px;
                  }
                  .timeline-error {
                    color: var(--red);
                  }
                  .timeline-copy {
                    margin-top: 9px;
                  }
                }
              }
            }
          }
          &.decision-view {
            .decision-document,
            .decision-history {
              max-width: 720px;
              margin-inline: auto;
            }
            .decision-document {
              border: 1px solid var(--line);
              border-top: 2px solid var(--blue);
              border-radius: 9px;
              background: var(--surface);

              .decision-head {
                display: flex;
                align-items: center;
                gap: 10px;
                padding: 12px;
                border-bottom: 1px solid var(--line);

                .decision-symbol {
                  display: grid;
                  flex: 0 0 36px;
                  height: 36px;
                  place-items: center;
                  border: 1px solid var(--blue-border);
                  border-radius: 8px;
                  background: var(--blue-soft);
                  color: var(--review-accent);
                  box-sizing: border-box;
                }
                .decision-meta {
                  display: flex;
                  flex: 1;
                  flex-direction: column;
                  gap: 2px;
                  min-width: 0;
                  overflow-wrap: anywhere;
                  font-size: 14px;

                  .review-time {
                    white-space: normal;
                  }
                }
              }
              .decision-body {
                padding: 14px 15px 16px;
                font-size: 15px;
                overflow-wrap: anywhere;

                .decision-note {
                  margin-top: 16px;
                  padding: 9px 11px;
                  border-inline-start: 2px solid var(--blue);
                  background: var(--blue-soft);
                  color: var(--text-2);
                  font-size: 13px;

                  > :last-child {
                    margin: 3px 0 0;
                    color: var(--text);
                    white-space: pre-wrap;
                  }
                }
              }
            }
            .decision-history {
              margin-top: 14px;
              border-top: 1px solid var(--line-strong);

              .history-title {
                display: flex;
                align-items: center;
                gap: 7px;
                margin: 9px 0 4px;
                color: var(--text-2);
                font-size: 13px;
              }
              .history-entry {
                border-bottom: 1px solid var(--line);

                .history-summary {
                  display: flex;
                  align-items: center;
                  justify-content: space-between;
                  gap: 8px;
                  padding: 7px 4px;
                  cursor: pointer;

                  &::-webkit-details-marker {
                    display: none;
                  }
                  &:focus-visible {
                    outline: 2px solid var(--blue);
                    outline-offset: -2px;
                  }
                }
                &[open] .history-summary .disclosure-icon {
                  transform: rotate(180deg);
                }
                .history-body {
                  margin-bottom: 8px;
                  padding: 10px;
                  border-radius: 6px;
                  background: var(--surface);
                  font-size: 14px;
                  overflow-wrap: anywhere;
                }
              }
            }
          }
        }
        .council-actions {
          display: flex;
          flex: none;
          flex-wrap: wrap;
          justify-content: flex-end;
          gap: 7px;
          padding: 9px 12px;
          border-top: 1px solid var(--line);
          background: var(--surface);

          .ruling-input {
            flex: 1 1 100%;
            min-width: 0;
            padding: 6px 8px;
            border: 1px solid var(--line-strong);
            border-radius: 6px;
            background: var(--surface);
            color: inherit;
            font: inherit;
            font-size: 14px;

            &:focus-visible {
              outline: 2px solid var(--blue);
              outline-offset: -1px;
            }
          }
          .ruling-buttons {
            display: flex;
            flex-wrap: wrap;
            justify-content: flex-end;
            gap: 6px;
          }
        }
      }
    }
  }
}
</style>
