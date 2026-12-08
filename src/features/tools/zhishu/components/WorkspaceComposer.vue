<template>
  <form
    :class="mode === 'council' ? 'hall-composer' : 'intel-composer-wrap'"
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
          class="workspace-btn small"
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
        <span class="workspace-pill blue"
          >追问 {{ modelName(followup.provider) }}</span
        >
        <button
          class="workspace-btn small"
          type="button"
          @click="cancelFollowup"
        >
          取消追问
        </button>
      </div>
      <textarea
        :ref="workspace.setComposer"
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
          class="workspace-row academy-composer-selection"
        >
          <div class="workspace-row academy-mini-portraits" aria-hidden="true">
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
          class="workspace-btn primary"
          type="button"
          @click="stopAll"
        >
          停止等待
        </button>
        <button
          v-else
          class="workspace-btn primary"
          type="submit"
          :disabled="!canSend"
        >
          <Send :size="15" aria-hidden="true" />{{
            mode === "council" ? "下旨立题" : followup ? "发送追问" : "发题策问"
          }}
        </button>
      </div>
    </div>
  </form>
</template>

<script setup>
import { toRefs } from "vue"
import { Send } from "lucide-vue-next"
import { modelName } from "../models"
import ScholarPortrait from "./ScholarPortrait.vue"

const props = defineProps({ workspace: { type: Object, required: true } })
const {
  mode,
  sendQuestion,
  adoptedAnswers,
  working,
  toggleCarry,
  followup,
  cancelFollowup,
  question,
  sendOnEnter,
  composingProviders,
  selected,
  stopAll,
  canSend
} = toRefs(props.workspace)
</script>

<style scoped lang="less">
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
      > .workspace-btn:only-child {
        margin-left: auto;
      }
    }
  }
}

.intel-composer-wrap {
  padding: 10px clamp(12px, 2vw, 24px) 12px;
  border-top: 1px solid var(--line);
  background: var(--surface);
  display: flex;
  flex-direction: column;
  gap: 7px;
  flex-shrink: 0;
  border-color: var(--paper-line);
  .composer-card {
    display: flex;
    flex-direction: column;
    overflow: hidden;
    border: 1px solid var(--paper-edge);
    border-radius: 12px;
    background: var(--paper);
    box-shadow: var(--paper-shadow);
    .composer-input {
      min-width: 0;
      padding: 10px 13px;
      border: 0;
      border-radius: 0;
      background: transparent;
      resize: none;
      color: var(--ink);
      outline: none;
      transition: 0.15s;
      min-height: 50px;
      max-height: 138px;
      &:focus {
        border-color: var(--blue);
        box-shadow: none;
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
      border-top: 1px solid var(--paper-line);
      > .workspace-btn:only-child {
        margin-left: auto;
      }
      .academy-composer-selection {
        .academy-mini-portraits {
          gap: 0;
        }
      }
      .workspace-btn.primary {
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
    .followup-title {
      display: flex;
      align-items: center;
      flex-wrap: wrap;
      gap: 5px;
      justify-content: space-between;
    }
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
  }
  :root[data-theme="dark"] & {
    background: linear-gradient(var(--paper-band), var(--paper-soft));
  }
}
</style>
