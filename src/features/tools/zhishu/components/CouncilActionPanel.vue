<template>
  <div class="hall-composer council-actions">
    <template v-if="council.protocol === councilVersion">
      <p
        v-if="councilReview"
        :class="{ 'review-note': councilReview.verdict === 'revise' }"
      >
        {{ councilReview.verdict === "pass" ? "门下审核通过" : "门下退回" }}
        · {{ councilReview.reason }}
      </p>
      <p v-if="council.stage === 'archived'">{{ archiveStatus }}</p>
      <label
        v-if="
          !working &&
          (council.stage === 'approval' || councilReview?.verdict === 'revise')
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
              council.execution.results.some((result) => result.id === task.id)
                ? "已登记"
                : "待执行"
            }}
          </summary>
          <p>范围 {{ task.scope }}</p>
          <p>验收 {{ task.acceptance }}</p>
          <template
            v-if="
              !council.execution.results.some((result) => result.id === task.id)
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
              @click="$emit('execute-task', task)"
            >
              {{ task.kind === "text" ? "授权并执行此项" : "提交执行记录" }}
            </button>
            <button
              type="button"
              :disabled="working"
              @click="$emit('skip-task', task)"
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
          <button v-if="working" type="button" @click="$emit('stop')">
            停止等待
          </button>
          <template v-else-if="council.paused">
            <button
              type="button"
              @click="
                $emit(
                  'edit-preset',
                  council.pendingPresetId || council.presetId
                )
              "
            >
              编辑本次组合
            </button>
            <button
              v-if="pendingRoster"
              type="button"
              class="btn primary"
              @click="$emit('resume', true)"
            >
              应用第 {{ pendingRoster.version }} 版并恢复
            </button>
            <button type="button" @click="$emit('resume', false)">
              恢复议事
            </button>
          </template>
          <template v-else-if="council.stage === 'approval'">
            <button type="button" @click="$emit('return-decision')">
              退回修改
            </button>
            <button type="button" @click="$emit('reject-decision')">
              驳回并归档
            </button>
            <button
              v-if="councilReview?.verdict === 'pass'"
              class="btn primary"
              type="button"
              @click="$emit('approve-decision')"
            >
              批准议决书
            </button>
          </template>
          <button
            v-else-if="
              council.stage === 'review' && councilReview?.verdict === 'revise'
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
            @click="$emit('begin-archive')"
          >
            提交复核
          </button>
          <button
            v-else-if="council.stage !== 'archived'"
            class="btn primary"
            type="button"
            :disabled="!connected"
            @click="$emit('continue')"
          >
            {{
              council.stage === "review" && !council.artifacts.reviewChecks
                ? "开始风险和合规复核"
                : `执行${councilStages[council.stage]}`
            }}
          </button>
          <button
            v-if="
              !working && council.stage === 'execution' && !executionComplete
            "
            type="button"
            @click="$emit('skip-remaining')"
          >
            跳过待执行项
          </button>
          <button
            v-if="
              !working && !council.paused && activeStep > 0 && activeStep < 9
            "
            type="button"
            @click="$emit('pause')"
          >
            暂停调整
          </button>
        </div>
      </div>
    </template>
    <p v-else>旧版议事记录 · {{ councilStages[council.stage] }}</p>
  </div>
</template>

<script setup>
import { computed } from "vue"
import { councilStages, councilVersion } from "../council"

const props = defineProps({
  council: { type: Object, required: true },
  councilReview: { type: Object, default: null },
  activeStep: { type: Number, required: true },
  pendingRoster: { type: Object, default: null },
  executionComplete: Boolean,
  working: Boolean,
  connected: Boolean
})
const decisionNote = defineModel("decisionNote", {
  type: String,
  required: true
})
const executionNotes = defineModel("executionNotes", {
  type: Object,
  required: true
})
defineEmits([
  "execute-task",
  "skip-task",
  "stop",
  "edit-preset",
  "resume",
  "return-decision",
  "reject-decision",
  "approve-decision",
  "begin-archive",
  "continue",
  "skip-remaining",
  "pause"
])

const archiveStatus = computed(() => {
  const session = props.council
  if (session?.ruling?.verdict === "rejected") return "议题已驳回并归档。"
  const review = Object.values(session?.artifacts?.archive || {})
  if (review.some((item) => item.verdict === "incomplete"))
    return "已归档。复核报告列出了待补验收项。"
  return "已完成复核归档。"
})
</script>

<style scoped lang="less">
.council-actions {
  max-height: 230px;
  overflow: auto;

  p {
    margin: 0;
  }

  textarea,
  .ruling-note input {
    min-width: 0;
    padding: 6px 9px;
    border: 1px solid var(--line-strong);
    border-radius: 8px;
    background: var(--surface);
    color: inherit;
    font: inherit;
  }

  textarea {
    resize: vertical;
  }

  .composer-actions,
  .council-buttons,
  .ruling-note {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 5px;
  }

  .composer-actions {
    justify-content: space-between;
    color: var(--text-2);
    font-size: 13px;
  }

  .ruling-note input {
    flex: 1;
  }

  .review-note {
    color: var(--amber);
  }

  .execution-list {
    display: grid;
    gap: 5px;

    .execution-task {
      padding: 4px 6px;
      border: 1px solid var(--line);
      border-radius: 5px;

      summary {
        cursor: pointer;
      }

      label {
        display: grid;
      }
    }
  }
}
</style>
