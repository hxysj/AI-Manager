<template>
  <main class="council-page">
    <header class="page-head">
      <WorkspacePresetToolbar :workspace="workspace" />
      <div class="head-actions">
        <button
          class="workspace-btn small"
          type="button"
          :disabled="working || opening"
          @click="newSession"
        >
          <Plus :size="15" aria-hidden="true" />新议题
        </button>
      </div>
    </header>
    <div class="conversation council-content">
      <p v-if="notice" class="workspace-notice" role="status">{{ notice }}</p>
      <p
        v-else-if="
          !council &&
          !usingDefaultPreset &&
          activePreset &&
          !validCouncilRoster(scopeMembers)
        "
        class="workspace-notice"
        role="status"
      >
        请在编辑组合中移除旧版职位，再添加需要的席位。
      </p>
      <ol class="council-steps stepper-track" aria-label="议事流程">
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
      <div class="council-layout">
        <CouncilHall
          class="council-hall-slot"
          :seats="officerSeats"
          :active-seat="currentOfficer?.id"
          :topic="council?.issue || question"
          :ready-models="readyModels"
          :can-switch-model="canSwitchCouncilModel"
          @select="selectedOfficerId = $event"
          @change-model="changeCouncilModel"
        />
        <section class="right-rail">
          <header class="rail-head">
            <span class="rail-head-title"
              >📜 实时奏议
              <small class="workspace-pill blue">{{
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
          <details v-if="currentOfficer" class="selected-off-drawer" open>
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
                    class="workspace-connection-state"
                    :data-connection-state="memberStatus(currentOfficer)"
                    >{{ currentOfficer.status }}</span
                  >
                </small>
              </span>
              <span class="workspace-btn small drawer-toggle" />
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
                class="workspace-btn small"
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
          <WorkspaceTranscript class="rail-feed-body" :workspace="workspace">
            <div v-if="!visibleTurns.length" class="empty-work">
              <span class="empty-scroll" aria-hidden="true">📜</span>
              <p>
                {{
                  transcriptFilter === "officer" && turns.length
                    ? "当前官员暂无奏议"
                    : "尚无奏议记录"
                }}
              </p>
            </div>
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
                  <MarkdownContent
                    v-if="result.delivery"
                    :text="result.delivery"
                    disable-external-content
                  />
                </article>
              </details>
            </div>
          </WorkspaceTranscript>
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
        <WorkspaceComposer v-else :workspace="workspace" />
      </div>
    </div>
  </main>
</template>

<script setup>
import { toRefs } from "vue"
import { ExternalLink, Plus } from "lucide-vue-next"
import {
  councilStages,
  councilSteps,
  councilVersion,
  validCouncilRoster
} from "../council"
import MarkdownContent from "@/components/MarkdownContent.vue"
import WorkspacePresetToolbar from "./WorkspacePresetToolbar.vue"
import WorkspaceTranscript from "./WorkspaceTranscript.vue"
import WorkspaceComposer from "./WorkspaceComposer.vue"
import CouncilHall from "./CouncilHall.vue"
import CouncilCostume from "./CouncilCostume.vue"
import CouncilActionPanel from "./CouncilActionPanel.vue"

const props = defineProps({ workspace: { type: Object, required: true } })
const {
  working,
  opening,
  newSession,
  notice,
  council,
  usingDefaultPreset,
  activePreset,
  scopeMembers,
  activeStep,
  officerSeats,
  readyModels,
  canSwitchCouncilModel,
  changeCouncilModel,
  currentOfficer,
  question,
  selectedOfficerId,
  visibleTurns,
  transcriptFilter,
  memberStatus,
  connected,
  openModels,
  turns,
  decisionNote,
  executionNotes,
  councilReview,
  pendingRoster,
  executionComplete,
  executeCouncilTask,
  skipCouncilTask,
  stopAll,
  editPreset,
  resumeCouncil,
  returnDecision,
  rejectDecision,
  approveDecision,
  beginArchive,
  continueCouncil,
  skipRemainingCouncilTasks,
  pauseCouncil
} = toRefs(props.workspace)
</script>

<style scoped lang="less">
.council-page {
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
    .workspace-btn {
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
  }
  .conversation {
    min-height: 0;
    flex: 1;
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
              background: radial-gradient(circle at 50% 35%, #fffdf8, #f1e4ce);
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
            display: grid;
            min-height: 100px;
            flex: 1;
            place-content: center;
            justify-items: center;
            padding: 8px;
            color: var(--muted);
            text-align: center;
            .empty-scroll {
              font-size: 24px;
            }
          }
        }
      }
    }
  }
}
</style>
