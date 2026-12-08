<template>
  <ElDialog
    :model-value="Boolean(turn)"
    title="本轮策问详情"
    class="zhishu-answer-dialog"
    width="min(1200px, calc(100vw - 32px))"
    append-to-body
    align-center
    destroy-on-close
    @update:model-value="!$event && (turn = null)"
  >
    <div v-if="turn" class="round-details">
      <p class="round-details-question">{{ turn.question }}</p>
      <div
        class="round-details-grid"
        :style="{ '--reply-count': turn.answers.length }"
      >
        <section
          v-for="answer in turn.answers"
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
            <details v-if="answer.thinking">
              <summary>思考过程</summary>
              <MarkdownContent
                :text="answer.thinking"
                disable-external-content
              />
            </details>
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
</template>

<script setup>
import { ElDialog } from "element-plus"
import "element-plus/es/components/dialog/style/css"
import MarkdownContent from "@/components/MarkdownContent.vue"
import ScholarPortrait from "./ScholarPortrait.vue"
import { answerLabel, modelName, scholarName } from "../models"

const turn = defineModel({ type: Object, default: null })
</script>

<style lang="less">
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
</style>
