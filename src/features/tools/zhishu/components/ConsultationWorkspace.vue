<template>
  <main class="academy">
    <header class="page-head">
      <WorkspacePresetToolbar :workspace="workspace" />
      <div class="head-actions">
        <button
          class="workspace-btn small"
          type="button"
          :aria-pressed="Boolean(comparedTurn)"
          :disabled="!turns.length"
          @click="comparisonId = comparedTurn ? '' : turns.at(-1).id"
        >
          <Scale :size="14" aria-hidden="true" />策论比勘
        </button>
        <button
          class="workspace-btn small"
          type="button"
          :disabled="
            working || opening || linking || (!question.trim() && !turns.length)
          "
          @click="presentConsultation"
        >
          转呈政事堂<ArrowUpRight :size="14" aria-hidden="true" />
        </button>
        <button
          type="button"
          class="workspace-btn small academy-primary"
          :disabled="working || opening"
          @click="newSession"
        >
          <Plus :size="15" aria-hidden="true" />新策问
        </button>
      </div>
    </header>
    <div class="conversation intel-shell">
      <section class="intel-toolbar" aria-label="组合成员网页">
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
                class="model-status workspace-connection-state"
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
        <div class="workspace-row academy-view-controls">
          <button
            class="workspace-btn small"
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
      <p v-if="notice" class="workspace-notice" role="status">{{ notice }}</p>
      <div class="intel-workspace">
        <section class="intel-docket">
          <WorkspaceTranscript class="intel-scroll" :workspace="workspace">
            <div
              v-if="!visibleTurns.length"
              class="academy-empty"
            >
              <span class="academy-seal" aria-hidden="true">贤</span>
              <p class="academy-empty-title">同题策问</p>
              <p v-if="!selected.length" class="academy-empty-message">
                {{ emptyMessage }}
              </p>
              <div class="workspace-row academy-prompts">
                <button
                  v-for="example in promptExamples"
                  :key="example.label"
                  class="workspace-btn small"
                  type="button"
                  @click="draftQuestion(example.text)"
                >
                  {{ example.label }}
                </button>
              </div>
            </div>
            <section
              v-if="comparedTurn"
              class="academy-compare"
            >
              <header class="workspace-spread">
                <div class="workspace-row">
                  <span class="academy-seal" aria-hidden="true">勘</span
                  >策论比勘
                </div>
                <button
                  class="workspace-btn small"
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
          </WorkspaceTranscript>
        </section>
        <WorkspaceComposer :workspace="workspace" />
      </div>
    </div>
    <ConsultationHistoryDialog
      v-model="historyOpen"
      :records="consultationRecords"
      :active-id="activeId"
      :error="historyError"
      :disabled="working || opening || linking"
      @select="openConsultation"
      @delete="deleteConsultation"
    />
  </main>
</template>

<script setup>
import { toRefs } from 'vue'
import { ArrowUpRight, ExternalLink, Plus, Scale } from 'lucide-vue-next'
import { answerLabel, modelName, scholarName, statusLabel } from '../models'
import WorkspacePresetToolbar from './WorkspacePresetToolbar.vue'
import WorkspaceTranscript from './WorkspaceTranscript.vue'
import WorkspaceComposer from './WorkspaceComposer.vue'
import ScholarPortrait from './ScholarPortrait.vue'
import ConsultationHistoryDialog from './ConsultationHistoryDialog.vue'

const props = defineProps({ workspace: { type: Object, required: true } })
const {
  comparedTurn,
  turns,
  comparisonId,
  working,
  opening,
  linking,
  question,
  presentConsultation,
  newSession,
  scopeMembers,
  selected,
  isModelReady,
  memberStatus,
  connected,
  openModels,
  historyOpen,
  answerColumns,
  notice,
  visibleTurns,
  emptyMessage,
  draftQuestion,
  consultationRecords,
  activeId,
  historyError,
  openConsultation,
  deleteConsultation
} = toRefs(props.workspace)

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
</script>

<style scoped lang="less">
.academy {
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
  --workspace-btn-border: var(--paper-line);
  --workspace-btn-background: var(--paper);
  --workspace-btn-color: var(--ink-soft);
  color: var(--ink);
  .page-head {
    box-sizing: border-box;
    min-height: 52px;
    border-bottom: 1px solid var(--line);
    padding: 7px 16px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    background: var(--surface);
    flex-wrap: wrap;
    flex-shrink: 0;
    border-color: var(--paper-line);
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
    :root[data-theme="dark"] & {
      background: linear-gradient(var(--paper), var(--paper-soft));
    }
  }
  :deep(.workspace-btn[aria-pressed="true"]) {
    border-color: var(--paper-edge);
    background: var(--paper-band);
    color: var(--seal);
  }
  .conversation {
    min-height: 0;
    flex: 1;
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
      border-color: var(--paper-line);
      .combo-strip {
        display: flex;
        align-items: center;
        gap: 7px;
        flex-wrap: wrap;
        min-width: 0;
        .model-chip {
          display: inline-flex;
          align-items: stretch;
          border: 1px solid var(--line);
          border-radius: 8px;
          background: var(--paper);
          font-size: 13px;
          border-color: var(--paper-line);
          &:hover,
          &.selected {
            border-color: var(--blue-border);
          }
          &.selected {
            background: var(--paper);
            border-color: var(--paper-edge);
            box-shadow: var(--paper-shadow);
          }
          .model-choice {
            display: inline-flex;
            min-height: 34px;
            align-items: center;
            gap: 6px;
            padding: 3px 9px;
            box-sizing: border-box;
            white-space: nowrap;
            cursor: pointer;
            &:has(.model-choice-input:disabled) {
              cursor: default;
            }
            .model-name {
              color: var(--ink);
            }
            .model-status {
              font-size: 11px;
              padding: 0 6px;
              border-radius: 10px;
              background: var(--connection-bg, var(--surface-3));
            }
            .model-choice-input {
              margin: 0;
              accent-color: var(--seal);
            }
            .scholar-alias {
              color: var(--ink-soft);
              font-size: 11px;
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
            color: var(--ink-soft);
            cursor: pointer;
            border-left-color: var(--paper-line);
            &:hover:not(:disabled) {
              background: var(--blue-soft);
              color: var(--blue);
            }
          }
        }
      }
      :root[data-theme="dark"] & {
        background: linear-gradient(var(--paper-soft), var(--paper-band));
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
          padding: 16px clamp(12px, 2vw, 24px) 22px;
          display: flex;
          flex-direction: column;
          gap: 18px;
          background: var(--surface-2);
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
              .workspace-btn {
                border-radius: 16px;
              }
            }
          }
          .academy-compare {
            padding: 12px 14px;
            border: 1px solid var(--paper-line);
            border-radius: 11px;
            background:
              linear-gradient(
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
        }
      }
    }
  }
  .model-open,
  .view-toggle-button {
    &:disabled {
      opacity: 0.5;
      cursor: default;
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

:root[data-theme="dark"] {
  .academy {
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
</style>
