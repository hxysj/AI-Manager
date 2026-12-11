<template>
  <div class="transcript academy-transcript" aria-label="咨询记录">
    <slot />
    <article
      v-for="(turn, index) in visibleTurns"
      :key="turn.id"
      class="question-round"
    >
      <header class="academy-decree">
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
            aria-haspopup="dialog"
            @click="comparisonId = turn.id"
          >
            比勘
          </button>
        </div>
      </header>
      <div
        class="answers"
        :class="`cols-${Math.min(answerColumns, turn.answers.length)}`"
      >
        <section
          v-for="answer in turn.answers"
          :key="answer.id"
          class="turn-answer workspace-panel answer-card"
          :aria-busy="answer.status === 'running'"
          :data-adopted="answer.adopted ? '' : undefined"
        >
          <svg
            v-if="answer.status === 'running'"
            class="answer-border-motion"
            aria-hidden="true"
            focusable="false"
          >
            <rect x="1" y="1" rx="10" pathLength="100" />
          </svg>
          <header class="answer-head">
            <div class="scholar-brand">
              <ScholarPortrait
                class="academy-portrait card-portrait"
                :provider="answer.provider"
              />
              <span class="scholar-model">{{
                modelName(answer.provider)
              }}</span>
            </div>
            <button
              v-if="answer.text"
              class="workspace-btn small answer-details"
              type="button"
              aria-label="查看本轮详情"
              aria-haspopup="dialog"
              title="查看本轮详情"
              @click="roundDetails = { turn, answerId: answer.id }"
            >
              <FileText :size="14" aria-hidden="true" />
              <span>详情</span>
            </button>
          </header>
          <AcademyAnswerPreview
            v-if="answer.text"
            :text="answer.document || answer.text"
          />
          <p
            v-else-if="answer.status === 'running' && !answer.error"
            class="answer-wait"
          >
            <span class="academy-skeleton" aria-hidden="true">
              <i v-for="line in 3" :key="line" class="skeleton-line" />
            </span>
            {{
              answer.submission === "submitted"
                ? "已发送，正在等待网页回答…"
                : answer.submission === "uncertain"
                  ? "正在确认网页是否收到消息…"
                  : "正在等待网页回答…"
            }}
          </p>
          <p
            v-if="answer.error"
            class="answer-error"
            :class="{ failed: answer.status === 'error' }"
          >
            {{ answer.error.replace(/^系统调用失败[：:]\s*/, "") }}
          </p>
          <footer
            v-if="answer.text || answer.binding || answer.status === 'running'"
            class="answer-foot"
          >
            <button
              v-if="answer.thinking"
              class="workspace-btn small"
              type="button"
              @click="
                roundDetails = { turn, answerId: answer.id, showThinking: true }
              "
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
              v-if="answer.binding?.sessionId"
              class="workspace-btn small"
              type="button"
              @click="openAnswerSession(answer)"
            >
              打开会话
            </button>
            <button
              v-if="answer.binding?.sessionId"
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
              v-if="answer.status === 'running'"
              class="workspace-btn small"
              type="button"
              @click="stopAnswer(answer)"
            >
              止笔
            </button>
            <div
              v-if="answer.status === 'done' && answer.text"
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
import { toRefs } from "vue"
import { FileText } from "lucide-vue-next"
import { modelName } from "../models"
import ScholarPortrait from "./ScholarPortrait.vue"
import AcademyAnswerPreview from "./AcademyAnswerPreview.vue"

const props = defineProps({
  workspace: { type: Object, required: true }
})
const {
  visibleTurns,
  copyAnswer,
  working,
  draftQuestion,
  comparisonId,
  answerColumns,
  roundDetails,
  openAnswerSession,
  followup,
  connected,
  profile,
  prepareFollowup,
  stopAnswer,
  toggleCarry,
  toggleAdoption
} = toRefs(props.workspace)
</script>

<style scoped lang="less">
.transcript {
  .question-round {
    min-width: 0;
    .answers {
      display: grid;
      gap: 12px;
      align-items: start;
      align-content: start;
      .turn-answer {
        min-width: 0;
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
          padding: 5px 7px;
          display: flex;
          justify-content: flex-start;
          align-items: center;
          background: var(--surface);
          gap: 4px;
          flex-wrap: nowrap;
          overflow-x: auto;
          .workspace-btn.small {
            flex: none;
            padding: 3px 4px;
            font-size: 12px;
            line-height: 1.35;
          }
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
                flex: none;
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
                align-items: center;
                gap: 8px;
                .scholar-model {
                  min-width: 0;
                  overflow: hidden;
                  text-overflow: ellipsis;
                  white-space: nowrap;
                }
              }
              .answer-details {
                flex: none;
                align-items: center;
                justify-content: center;
                line-height: 1;
              }
            }
            &:not(:has(> .answer-preview.collapsed)) {
              .answer-head {
                .answer-details {
                  display: none;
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
