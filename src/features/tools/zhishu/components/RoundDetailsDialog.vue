<template>
  <ElDialog
    :model-value="Boolean(details)"
    title="本轮策问详情"
    class="zhishu-answer-dialog"
    width="min(980px, calc(100vw - 24px))"
    append-to-body
    align-center
    destroy-on-close
    @update:model-value="!$event && (details = null)"
  >
    <div v-if="turn" class="round-details">
      <div class="round-details-question">
        <span class="question-label">原始问题</span>
        <p class="question-text">{{ turn.question }}</p>
      </div>
      <div
        v-if="turn.answers.length > 1"
        class="round-details-scholars"
        role="group"
        aria-label="切换学士答复"
      >
        <button
          v-for="answer in turn.answers"
          :key="answer.id"
          type="button"
          class="scholar-choice"
          :aria-pressed="activeAnswer?.id === answer.id"
          @click="details = { turn, answerId: answer.id }"
        >
          <ScholarPortrait
            class="academy-portrait"
            :provider="answer.provider"
          />
          <span>{{ modelName(answer.provider) }}</span>
        </button>
      </div>
      <section
        v-if="activeAnswer"
        :key="activeAnswer.id"
        class="round-details-reader"
        tabindex="0"
        :aria-label="`${modelName(activeAnswer.provider)} 的完整回答`"
      >
        <div class="round-details-sheet">
          <header class="reply-header">
            <h3 class="reply-title">
              {{ modelName(activeAnswer.provider) }}
              <small class="reply-scholar">{{
                scholarName(activeAnswer.provider)
              }}</small>
            </h3>
            <span
              v-if="answerLabel(activeAnswer.status)"
              class="reply-status"
              :data-status="activeAnswer.status"
              role="status"
            >
              {{ answerLabel(activeAnswer.status) }}
            </span>
          </header>
          <details
            v-if="activeAnswer.thinking"
            class="reply-thinking"
            :open="details.showThinking"
          >
            <summary class="thinking-toggle">思考过程</summary>
            <div class="thinking-content">
              <MarkdownContent
                :text="activeAnswer.thinking"
                disable-external-content
              />
            </div>
          </details>
          <MarkdownContent
            v-if="activeAnswer.document || activeAnswer.text"
            class="reply-body"
            :text="activeAnswer.document || activeAnswer.text"
            disable-external-content
          />
          <p v-if="activeAnswer.error" class="reply-error">
            {{ activeAnswer.error.replace(/^系统调用失败[：:]\s*/, "") }}
          </p>
          <p
            v-else-if="!activeAnswer.document && !activeAnswer.text"
            class="reply-empty"
          >
            {{
              activeAnswer.status === "running"
                ? "正在等待网页回答…"
                : "暂无答复正文"
            }}
          </p>
        </div>
      </section>
      <p v-else class="round-details-empty">本轮暂无学士答复</p>
    </div>
  </ElDialog>
</template>

<script setup>
import { computed } from "vue"
import { ElDialog } from "element-plus"
import "element-plus/es/components/dialog/style/css"
import MarkdownContent from "@/components/MarkdownContent.vue"
import ScholarPortrait from "./ScholarPortrait.vue"
import { answerLabel, modelName, scholarName } from "../models"

const details = defineModel({ type: Object, default: null })
const turn = computed(() => details.value?.turn)
// 保留原轮次的响应式引用，流式更新时同步显示正文。
const activeAnswer = computed(
  () =>
    turn.value?.answers.find(
      (answer) => answer.id === details.value.answerId
    ) || turn.value?.answers[0]
)
</script>

<style lang="less">
.zhishu-answer-dialog.el-dialog {
  --el-dialog-padding-primary: 0px;
  --el-dialog-border-radius: 12px;
  --paper: var(--color-panel);
  --paper-edge: var(--color-line);
  --portrait: var(--color-primary-soft);
  display: flex;
  height: min(740px, calc(100dvh - 24px));
  flex-direction: column;
  overflow: hidden;
  border: 1px solid var(--color-line);

  .el-dialog__header {
    padding: 14px 48px 14px 20px;
    border-bottom: 1px solid var(--color-line);

    .el-dialog__title {
      font-size: 17px;
      line-height: 24px;
    }
  }

  .el-dialog__body {
    display: flex;
    min-height: 0;
    min-width: 0;
    flex: 1;

    .round-details {
      display: flex;
      min-width: 0;
      min-height: 0;
      flex: 1;
      flex-direction: column;
      overflow: auto;

      .round-details-question {
        flex: none;
        padding: 10px 20px 12px;
        border-bottom: 1px solid var(--color-line);
        background: var(--color-panel-soft);

        .question-label {
          color: var(--color-text-muted);
          font-size: 12px;
        }

        .question-text {
          max-height: min(104px, 20dvh);
          margin: 3px 0 0;
          overflow: auto;
          color: var(--color-text);
          line-height: 1.5;
          white-space: pre-wrap;
          overflow-wrap: anywhere;
        }
      }

      .round-details-scholars {
        display: flex;
        flex: none;
        flex-wrap: wrap;
        gap: 6px;
        padding: 9px 20px;
        border-bottom: 1px solid var(--color-line);

        .scholar-choice {
          display: inline-flex;
          min-width: 0;
          align-items: center;
          gap: 6px;
          padding: 4px 9px 4px 5px;
          border: 1px solid var(--color-line);
          border-radius: 7px;
          background: var(--color-panel);
          color: var(--color-text);
          font-size: 13px;
          cursor: pointer;
          overflow-wrap: anywhere;

          &:hover {
            background: var(--color-panel-soft);
          }

          &[aria-pressed="true"] {
            border-color: var(--color-primary);
            background: var(--color-primary-soft);
            color: var(--color-primary);
          }
        }
      }

      .round-details-reader {
        min-height: min(140px, 32dvh);
        flex: 1;
        padding: 14px 20px 24px;
        overflow: auto;
        color: var(--color-text);
        scrollbar-gutter: stable;
        overflow-wrap: anywhere;

        &:focus-visible {
          outline: 2px solid var(--color-primary);
          outline-offset: -2px;
        }

        .round-details-sheet {
          max-width: 800px;
          margin-inline: auto;

          .reply-header {
            display: flex;
            align-items: center;
            justify-content: space-between;
            flex-wrap: wrap;
            gap: 5px 12px;
            margin-bottom: 14px;

            .reply-title {
              display: flex;
              align-items: baseline;
              flex-wrap: wrap;
              gap: 2px 8px;
              margin: 0;
              font-size: 16px;

              .reply-scholar {
                color: var(--color-text-muted);
                font-size: 12px;
              }
            }

            .reply-status {
              padding: 2px 8px;
              border-radius: 5px;
              background: var(--color-panel-soft);
              color: var(--color-text-muted);
              font-size: 12px;

              &[data-status="running"] {
                background: var(--color-primary-soft);
                color: var(--color-primary);
              }

              &[data-status="done"] {
                background: var(--color-success-soft);
                color: var(--color-success);
              }

              &[data-status="unconfirmed"] {
                background: var(--color-warning-soft);
                color: var(--color-warning);
              }

              &[data-status="error"] {
                background: var(--color-danger-soft);
                color: var(--color-danger);
              }
            }
          }

          .reply-thinking {
            margin-bottom: 14px;
            border: 1px solid var(--color-line);
            border-radius: 7px;
            background: var(--color-panel-soft);
            color: var(--color-text-muted);

            .thinking-toggle {
              padding: 7px 10px;
              cursor: pointer;
            }

            .thinking-content {
              padding: 2px 10px 10px;
            }
          }

          .reply-body {
            color: var(--color-text);
            font-size: 15px;
          }

          .reply-empty {
            margin: 0;
            padding: 12px 0;
            color: var(--color-text-muted);
          }

          .reply-error {
            margin: 10px 0 0;
            color: var(--color-danger);
          }
        }
      }

      .round-details-empty {
        margin: 0;
        padding: 20px;
        color: var(--color-text-muted);
      }
    }
  }
}
</style>
