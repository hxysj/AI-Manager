<template>
  <div
    class="transcript"
    :class="{ 'academy-transcript': mode === 'consultation' }"
    :aria-label="mode === 'council' ? '议事记录' : '咨询记录'"
  >
    <slot />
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
            >第 {{ index + 1 }} 轮 · {{ turn.answers.length }} 位学士</small
          >
        </div>
        <div class="workspace-row academy-decree-actions">
          <button
            class="workspace-btn small"
            type="button"
            @click="copyAnswer(turn.question)"
          >
            复制
          </button>
          <button
            class="workspace-btn small"
            type="button"
            :disabled="working"
            @click="draftQuestion(turn.question)"
          >
            再问
          </button>
          <button
            class="workspace-btn small"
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
            mode === 'council' ? 'feed-card' : 'workspace-panel answer-card'
          "
          :aria-busy="!readOnly && answer.status === 'running'"
          :data-adopted="
            mode === 'consultation' && answer.adopted ? '' : undefined
          "
          :data-collapsed="collapsedAnswers.has(answer.id) ? '' : undefined"
        >
          <svg
            v-if="mode === 'consultation' && answer.status === 'running'"
            class="answer-border-motion"
            aria-hidden="true"
            focusable="false"
          >
            <rect x="1" y="1" rx="10" pathLength="100" />
          </svg>
          <header
            :class="mode === 'council' ? 'feed-card-head' : 'answer-head'"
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
            <span v-else class="feed-author"
              >{{
                answer.role
                  ? `${memberName(answer.role, council ? council.protocol || 1 : councilVersion)} · `
                  : ""
              }}{{ modelName(answer.provider) }}</span
            >
            <span
              v-if="answer.status !== 'running' || mode === 'council'"
              class="workspace-pill answer-status"
              :class="answer.status"
            >
              {{
                readOnly && answer.status === "running"
                  ? "待完成"
                  : answerLabel(answer.status)
              }}
            </span>
            <button
              v-if="mode === 'council'"
              class="workspace-btn small answer-toggle"
              type="button"
              :aria-expanded="!collapsedAnswers.has(answer.id)"
              @click="toggleAnswer(answer.id)"
            >
              {{ collapsedAnswers.has(answer.id) ? "展开" : "收起" }}
            </button>
          </header>
          <AcademyAnswerPreview
            v-if="mode === 'consultation' && answer.text"
            :text="answer.document || answer.text"
            @open-details="detailTurn = turn"
          />
          <MarkdownContent
            v-else-if="answer.text"
            class="answer-text"
            :class="mode === 'council' ? 'feed-card-body' : 'answer-body'"
            :text="answer.document || answer.text"
            disable-external-content
          />
          <p
            v-else-if="!readOnly && answer.status === 'running'"
            class="answer-wait"
          >
            <span
              v-if="mode === 'consultation'"
              class="academy-skeleton"
              aria-hidden="true"
            >
              <i v-for="line in 3" :key="line" class="skeleton-line" />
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
              readOnly
                ? answer.text || answer.thinking
                : answer.text || answer.binding || answer.status === 'running'
            "
            class="answer-foot"
          >
            <button
              v-if="answer.thinking"
              class="workspace-btn small"
              type="button"
              @click="detailTurn = turn"
            >
              查看思考过程
            </button>
            <button
              v-if="answer.text"
              class="workspace-btn small"
              type="button"
              @click="copyAnswer(answer.text)"
            >
              复制
            </button>
            <button
              v-if="!readOnly && answer.binding?.sessionId"
              class="workspace-btn small"
              type="button"
              @click="openAnswerSession(answer)"
            >
              打开会话
            </button>
            <button
              v-if="answer.binding?.sessionId && mode === 'consultation'"
              class="workspace-btn small"
              :aria-pressed="followup?.id === answer.id"
              type="button"
              :disabled="
                working || !connected || profile !== answer.binding.profile
              "
              @click="prepareFollowup(answer)"
            >
              单独追问
            </button>
            <button
              v-if="!readOnly && answer.status === 'running'"
              class="workspace-btn small"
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
              class="workspace-row academy-adoption"
            >
              <button
                v-if="answer.adopted"
                class="workspace-btn small"
                type="button"
                :aria-pressed="Boolean(answer.carryNext)"
                :disabled="working"
                @click="toggleCarry(answer)"
              >
                {{ answer.carryNext ? "已携至下问" : "携至下问" }}
              </button>
              <button
                class="workspace-btn small"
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
</template>

<script setup>
import { reactive, toRefs } from "vue"
import { answerLabel, modelName, scholarName } from "../models"
import { councilStages, councilVersion, memberName } from "../council"
import MarkdownContent from "@/components/MarkdownContent.vue"
import ScholarPortrait from "./ScholarPortrait.vue"
import AcademyAnswerPreview from "./AcademyAnswerPreview.vue"

const props = defineProps({
  workspace: { type: Object, required: true },
  readOnly: Boolean
})
const {
  mode,
  visibleTurns,
  copyAnswer,
  working,
  draftQuestion,
  comparisonId,
  answerColumns,
  council,
  detailTurn,
  openAnswerSession,
  followup,
  connected,
  profile,
  prepareFollowup,
  stopAnswer,
  toggleCarry,
  toggleAdoption
} = toRefs(props.workspace)

// 每条回答独立保留展开状态，筛选官员时也按回答 ID 恢复。
const collapsedAnswers = reactive(new Set())

function toggleAnswer(id) {
  if (!collapsedAnswers.delete(id)) collapsedAnswers.add(id)
}
</script>

<style scoped lang="less">
.transcript {
  .question-round {
    min-width: 0;
    .turn-q {
      color: var(--text);
      font-size: 15px;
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
        &.feed-card[aria-busy="true"] {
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
          &[data-collapsed] {
            .feed-card-head {
              border-bottom: 0;
            }
            > :not(.feed-card-head) {
              display: none;
            }
          }
          .feed-card-head {
            display: flex;
            align-items: center;
            justify-content: space-between;
            gap: 6px;
            padding: 7px 10px;
            border-bottom: 1px solid var(--line);
            background: var(--surface);

            .feed-author {
              min-width: 0;
              overflow-wrap: anywhere;
            }
            .answer-status {
              margin-inline-start: auto;
            }
            .answer-toggle {
              flex: none;
            }
          }
          .feed-card-body {
            padding: 8px 10px;
            font-size: 15px;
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
  &.academy-transcript {
    .question-round {
      .answers {
        grid-auto-rows: 1fr;
        align-items: stretch;
        .turn-answer {
          &.answer-card {
            position: relative;
            border-color: var(--paper-line);
            border-radius: 12px;
            background: var(--paper);
            box-shadow: var(--paper-shadow);
            .answer-border-motion {
              position: absolute;
              inset: 0;
              z-index: 1;
              width: 100%;
              height: 100%;
              pointer-events: none;

              rect {
                width: calc(100% - 2px);
                height: calc(100% - 2px);
                fill: none;
                stroke: var(--blue);
                stroke-width: 2px;
                stroke-linecap: round;
                stroke-dasharray: 100 100;
                animation: answer-border-trace 2.6s linear infinite;

                @media (prefers-reduced-motion: reduce) {
                  animation: none;
                }
              }
            }
            .answer-error,
            .answer-wait {
              margin: 0;
              padding: 8px 12px;
            }
            .answer-error {
              &.failed {
                background: var(--red-bg);

                &:last-child {
                  flex: 1;
                }
              }
            }
            .answer-foot {
              margin-top: auto;
              border-color: var(--paper-line);
              background: var(--paper-soft);
              .workspace-btn[aria-pressed="true"] {
                border-color: var(--blue-border);
                background: var(--blue-soft);
                color: var(--blue);
              }
              .academy-adoption {
                flex-wrap: wrap;
                gap: 4px;
                margin-left: auto;
              }
            }
            &[data-adopted] {
              border-color: var(--seal);
            }
            .answer-head {
              gap: 6px;
              padding: 9px 11px;
              border-color: var(--paper-line);
              background: linear-gradient(var(--paper-soft), var(--paper));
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
          }
        }
      }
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
        background: linear-gradient(110deg, var(--paper), var(--paper-soft));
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
    }
  }
}
@keyframes answer-border-trace {
  0% {
    stroke-dashoffset: 100;
  }
  90%,
  100% {
    stroke-dashoffset: 0;
  }
}
</style>
