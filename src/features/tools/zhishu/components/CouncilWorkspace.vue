<template>
  <main class="council-page">
    <header class="page-head">
      <WorkspacePresetToolbar :workspace="workspace" />
      <div class="head-actions">
        <ElSelect
          v-model="transcriptStage"
          aria-label="查看议事阶段"
          class="council-stage-select"
          popper-class="zhishu-workspace-preset-popper"
          fit-input-width
          :show-arrow="false"
        >
          <ElOption value="current" :label="`当前 · ${currentStageLabel}`" />
          <ElOption
            v-for="stage in stageOptions"
            :key="stage.id"
            :value="stage.id"
            :label="stage.label"
            :disabled="stage.disabled"
          />
        </ElSelect>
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
              >📜 {{ transcriptStage === "current" ? "实时奏议" : "历史奏议" }}
              <small class="workspace-pill blue">{{
                visibleTurns.reduce((n, turn) => n + turn.answers.length, 0)
              }}</small></span
            >
            <div class="rail-filter" aria-label="奏议官员范围">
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
            <div
              v-if="
                !visibleTurns.length &&
                (transcriptFilter === 'officer' || !hasStageDetails)
              "
              class="empty-work"
            >
              <span class="empty-scroll" aria-hidden="true">📜</span>
              <p>
                {{
                  transcriptFilter === "officer"
                    ? "当前官员在本阶段暂无奏议"
                    : "本阶段暂无奏议记录"
                }}
              </p>
            </div>
            <div
              v-if="transcriptFilter === 'all' && hasStageDetails"
              class="council-records"
            >
              <div v-if="stageDecree" class="council-record">
                <p>{{ stageDecree.issue }}</p>
                <p v-if="stageDecree.goal">目标：{{ stageDecree.goal }}</p>
                <p v-if="stageDecree.constraints">
                  约束：{{ stageDecree.constraints }}
                </p>
              </div>
              <details v-if="stageRevisions.length" class="council-record">
                <summary class="record-summary">
                  历次调整（{{ stageRevisions.length }}）
                </summary>
                <ul>
                  <li v-for="(revision, index) in stageRevisions" :key="index">
                    {{ revision.reason
                    }}{{
                      revision.version
                        ? ` · 组合第 ${revision.version} 版`
                        : ""
                    }}{{ revision.note ? ` · ${revision.note}` : "" }}
                  </li>
                </ul>
              </details>
              <details v-if="stageRuling" class="council-record">
                <summary class="record-summary">
                  {{
                    stageRuling.verdict === "approved" ? "批准记录" : "驳回记录"
                  }}
                </summary>
                <p>
                  {{ new Date(stageRuling.at).toLocaleString()
                  }}{{ stageRuling.note ? ` · ${stageRuling.note}` : "" }}
                </p>
              </details>
              <details v-if="stageDeliveries.length" class="council-record">
                <summary class="record-summary">执行交付物</summary>
                <article v-for="result in stageDeliveries" :key="result.id">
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
import { computed, toRefs } from "vue"
import { ElOption, ElSelect } from "element-plus"
import "element-plus/es/components/select/style/css"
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
  currentCouncilStage,
  viewedCouncilStage,
  officerSeats,
  readyModels,
  canSwitchCouncilModel,
  changeCouncilModel,
  currentOfficer,
  question,
  selectedOfficerId,
  visibleTurns,
  transcriptFilter,
  transcriptStage,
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
  continueCouncil,
  skipRemainingCouncilTasks,
  pauseCouncil
} = toRefs(props.workspace)

const modernCouncil = computed(() =>
  council.value?.protocol === councilVersion ? council.value : null
)
const currentStageLabel = computed(
  () =>
    councilStages[council.value?.stage || currentCouncilStage.value] ||
    currentCouncilStage.value
)
const revisionsByStage = computed(() => {
  const groups = new Map()
  for (const revision of modernCouncil.value?.revisions || []) {
    // 旧的退回记录可根据当时是否已有议决书辨别阶段。
    const stage = revision.stage || (revision.decision ? "approval" : "review")
    if (!groups.has(stage)) groups.set(stage, [])
    groups.get(stage).push(revision)
  }
  return groups
})
const stageRevisions = computed(
  () => revisionsByStage.value.get(viewedCouncilStage.value) || []
)
const stageDecree = computed(() =>
  viewedCouncilStage.value === "decree" ? modernCouncil.value?.decree : null
)
const stageRuling = computed(() =>
  viewedCouncilStage.value === "approval" ? modernCouncil.value?.ruling : null
)
const stageDeliveries = computed(() =>
  viewedCouncilStage.value === "execution"
    ? modernCouncil.value?.execution?.results || []
    : []
)
const hasStageDetails = computed(
  () =>
    Boolean(stageDecree.value || stageRuling.value) ||
    stageRevisions.value.length > 0 ||
    stageDeliveries.value.length > 0
)
const stageOptions = computed(() => {
  const session = modernCouncil.value
  const recorded = new Set(
    turns.value.map((turn) => turn.stage).filter(Boolean)
  )
  if (session?.decree) recorded.add("decree")
  if (session?.ruling) recorded.add("approval")
  if (session?.execution?.results.length) recorded.add("execution")
  for (const stage of revisionsByStage.value.keys()) recorded.add(stage)

  const stages =
    council.value && !session ? [...recorded] : councilSteps.map(([id]) => id)
  return stages
    .filter((id) => id !== currentCouncilStage.value)
    .map((id) => ({
      id,
      label: councilStages[id] || id,
      disabled: !recorded.has(id)
    }))
})
</script>

<style scoped lang="less">
.council-page {
  .page-head {
    box-sizing: border-box;
    min-height: 50px;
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
      height: var(--workspace-control-height);
      padding-block: 0;
      line-height: 1.25;
    }
    .head-actions {
      display: flex;
      align-items: center;
      gap: 7px;
      flex-wrap: wrap;

      .council-stage-select {
        width: 156px;

        :deep(.el-select__wrapper) {
          min-height: var(--workspace-control-height);
          border-radius: 7px;
        }
      }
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
    .council-layout {
      display: grid;
      gap: 10px;
      min-height: 0;
      flex: 1;
      grid-template:
        "hall feed" minmax(0, 1fr)
        "composer feed" auto / minmax(0, 1fr) clamp(270px, 36%, 390px);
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
          flex-wrap: wrap;
          padding: 9px 12px;
          border-bottom: 1px solid var(--line);
          background: var(--surface-2);
          flex-shrink: 0;
          .rail-head-title {
            display: flex;
            align-items: center;
            gap: 6px;
            font-size: 16px;
            color: var(--text);
          }
          .rail-filter {
            display: flex;
            gap: 4px;
            margin-inline-start: auto;
            .filter-chip {
              border: 1px solid var(--line);
              background: var(--surface);
              color: var(--text-2);
              border-radius: 6px;
              padding: 4px 8px;
              font-size: 14px;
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
              width: 48px;
              height: 52px;
              flex: 0 0 48px;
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
                font-size: 14px;
                color: var(--text-2);
                margin-top: 1px;
                overflow-wrap: anywhere;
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
              font-size: 13px;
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
