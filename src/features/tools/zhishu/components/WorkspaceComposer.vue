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
            ? workspace.council
              ? '补充议题或相关信息'
              : '输入待议事项'
            : followup
              ? `向 ${modelName(followup.provider)} 追问`
              : '请输入策问议题'
        "
        @keydown.enter="sendOnEnter"
      />
      <div class="composer-actions">
        <div
          v-if="mode === 'consultation' && followup"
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
          <span>追问 {{ modelName(followup.provider) }}</span>
        </div>
        <ElPopover
          v-else-if="mode === 'consultation'"
          v-model:visible="scholarPickerOpen"
          trigger="click"
          placement="top-start"
          :append-to="
            scholarPickerTrigger?.closest('.zhishu-workspace') || undefined
          "
          popper-class="zhishu-scholar-picker"
          width="clamp(420px, 48vw, 520px)"
          role="dialog"
          title="选择学士"
          :show-arrow="false"
          @show="scholarPickerList?.focus()"
          @after-leave="restoreScholarPickerFocus"
        >
          <template #reference>
            <button
              ref="scholarPickerTrigger"
              type="button"
              class="workspace-btn small academy-composer-selection"
              aria-haspopup="dialog"
              :aria-expanded="scholarPickerOpen"
              @keydown.esc.stop="closeScholarPicker"
            >
              <span
                class="workspace-row academy-mini-portraits"
                aria-hidden="true"
              >
                <ScholarPortrait
                  v-for="provider in composingProviders"
                  :key="provider"
                  class="academy-portrait stacked-portrait"
                  :provider="provider"
                />
              </span>
              <span>已点卯 {{ selected.length }} 位学士</span>
              <ChevronDown :size="14" aria-hidden="true" />
            </button>
          </template>
          <div
            ref="scholarPickerList"
            class="scholar-picker-list"
            tabindex="-1"
            @keydown.esc.stop="closeScholarPicker"
          >
            <p v-if="!scopeMembers.length" class="scholar-picker-empty">
              暂无在线学士，可在通政司连接网页
            </p>
            <div
              v-for="member in scopeMembers"
              :key="member.id"
              class="scholar-picker-row"
            >
              <label class="scholar-choice">
                <input
                  v-model="selected"
                  type="checkbox"
                  :aria-label="`选择 ${modelName(member.provider)}`"
                  :value="member.id"
                  :disabled="working || opening"
                />
                <ScholarPortrait
                  class="academy-portrait"
                  :provider="member.provider"
                />
                <span class="scholar-choice-name">
                  {{ modelName(member.provider) }}
                  <small>
                    {{ scholarName(member.provider) }}
                    <template v-if="workspace.modelLoginLabel(member.provider)">
                      · {{ workspace.modelLoginLabel(member.provider) }}
                    </template>
                  </small>
                </span>
              </label>
              <div class="scholar-picker-actions">
                <DeepSeekModeSwitches
                  v-if="member.provider === 'deepseek'"
                  :modes="deepSeekModes"
                  :disabled="working || opening"
                  @toggle="toggleDeepSeekMode"
                />
                <QianwenModeSwitches
                  v-if="member.provider === 'qianwen'"
                  :append-to="scholarPickerMenuTarget"
                  :settings="
                    mode === 'council'
                      ? workspace.councilQianwenSettings(member.role)
                      : qianwenSettings
                  "
                  :disabled="working || opening"
                  @change="
                    setQianwenSetting(
                      $event.key,
                      $event.value,
                      mode === 'council' ? member.role : undefined
                    )
                  "
                />
                <DoubaoModeSwitches
                  v-if="member.provider === 'doubao'"
                  :append-to="scholarPickerMenuTarget"
                  :mode="doubaoMode"
                  :disabled="working"
                  @select="setDoubaoMode($event)"
                />
              </div>
              <button
                type="button"
                class="workspace-btn small scholar-open"
                :aria-label="`打开 ${modelName(member.provider)} 网页`"
                title="打开网页"
                :disabled="!connected || working || opening"
                @click="openModels([member])"
              >
                <ExternalLink :size="14" aria-hidden="true" />
              </button>
            </div>
          </div>
          <div
            ref="scholarPickerMenuTarget"
            class="scholar-picker-menu-target"
            aria-hidden="true"
          />
        </ElPopover>
        <DeepSeekModeSwitches
          v-if="mode === 'consultation' && followup?.provider === 'deepseek'"
          :modes="deepSeekModes"
          :disabled="working || opening"
          @toggle="toggleDeepSeekMode"
        />
        <QianwenModeSwitches
          v-if="mode === 'consultation' && followup?.provider === 'qianwen'"
          :settings="qianwenSettings"
          :disabled="working || opening"
          @change="setQianwenSetting($event.key, $event.value)"
        />
        <DoubaoModeSwitches
          v-if="mode === 'consultation' && followup?.provider === 'doubao'"
          :mode="doubaoMode"
          :disabled="working"
          @select="setDoubaoMode($event)"
        />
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
            mode === "council"
              ? workspace.council
                ? "发送补充"
                : "提交议题"
              : followup
                ? "发送追问"
                : "发题策问"
          }}
        </button>
      </div>
    </div>
  </form>
</template>

<script setup>
import { ref, toRefs } from "vue"
import { ElPopover } from "element-plus"
import "element-plus/es/components/popover/style/css"
import { ChevronDown, ExternalLink, Send } from "lucide-vue-next"
import { modelName, scholarName } from "../models"
import DeepSeekModeSwitches from "./DeepSeekModeSwitches.vue"
import DoubaoModeSwitches from "./DoubaoModeSwitches.vue"
import QianwenModeSwitches from "./QianwenModeSwitches.vue"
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
  scopeMembers,
  deepSeekModes,
  toggleDeepSeekMode,
  doubaoMode,
  setDoubaoMode,
  qianwenSettings,
  setQianwenSetting,
  connected,
  opening,
  openModels,
  stopAll,
  canSend
} = toRefs(props.workspace)

const scholarPickerOpen = ref(false)
const scholarPickerList = ref(null)
const scholarPickerMenuTarget = ref(null)
const scholarPickerTrigger = ref(null)
let returnScholarPickerFocus = false

function closeScholarPicker() {
  if (!scholarPickerOpen.value) return
  returnScholarPickerFocus = true
  scholarPickerOpen.value = false
}

function restoreScholarPickerFocus() {
  // 等菜单关闭后解除焦点约束，再返回多选按钮。
  if (!returnScholarPickerFocus) return
  returnScholarPickerFocus = false
  scholarPickerTrigger.value?.focus()
}
</script>

<style scoped lang="less">
.hall-composer {
  min-width: 0;
  .composer-card {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 4px 5px 4px 11px;
    border: 1px solid var(--line-strong);
    border-radius: 22px;
    background: var(--surface);
    transition:
      border-color 0.15s,
      box-shadow 0.15s;
    &:focus-within {
      border-color: var(--blue);
      box-shadow: 0 0 0 3px var(--blue-soft);
    }
    .composer-input {
      flex: 1;
      min-width: 0;
      padding: 6px 2px;
      border: 0;
      background: transparent;
      resize: vertical;
      font: inherit;
      line-height: 1.4;
      color: inherit;
      outline: none;
    }
    .composer-actions {
      display: flex;
      flex: none;
      .workspace-btn {
        min-height: 36px;
        border-radius: 999px;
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
        max-width: 100%;
        white-space: nowrap;

        .academy-mini-portraits {
          gap: 0;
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

<style lang="less">
.zhishu-scholar-picker.el-popover {
  --el-bg-color-overlay: var(--surface);
  --el-border-color-light: var(--line-strong);
  min-width: 0;
  max-width: calc(100vw - 24px);
  box-sizing: border-box;
  padding: 8px;
  border-radius: 10px;

  .el-popover__title {
    margin: 0 0 4px;
    padding: 3px 6px;
    color: var(--text);
  }
  .scholar-picker-list {
    max-height: min(340px, 60dvh);
    overflow: auto;
    overscroll-behavior: contain;
    outline: none;

    .scholar-picker-empty {
      margin: 0;
      padding: 8px 6px;
      color: var(--muted);
    }
    .scholar-picker-row {
      display: flex;
      flex-wrap: nowrap;
      align-items: center;
      gap: 5px;
      min-width: 0;
      padding: 3px 4px;
      border-radius: 7px;

      &:hover,
      &:focus-within {
        background: var(--surface-3);
      }
      .scholar-choice {
        display: flex;
        min-width: 0;
        flex: 0 1 clamp(116px, 25%, 172px);
        align-items: center;
        gap: 8px;
        padding: 4px 2px;
        cursor: pointer;

        &:has(input:disabled) {
          cursor: default;
        }
        input {
          flex: none;
          margin: 0;
          accent-color: var(--blue);
        }
        .scholar-portrait {
          --paper: var(--surface);
          --paper-edge: var(--line-strong);
          --portrait: var(--surface-3);
        }
        .scholar-choice-name {
          display: grid;
          flex: 1;
          min-width: 0;
          color: var(--text);
          white-space: nowrap;

          small {
            min-width: 0;
            overflow: hidden;
            color: var(--text-2);
            font-size: 12px;
            text-overflow: ellipsis;
            white-space: nowrap;
          }
        }
      }
      .scholar-picker-actions {
        display: flex;
        min-width: 0;
        max-width: 100%;
        flex: 1 1 0;
        flex-wrap: nowrap;
        align-items: center;
        overflow-x: auto;
        scrollbar-width: none;

        > :first-child {
          margin-inline-start: auto;
        }

        > .qianwen-mode-switches {
          flex: 0 1 auto;
          max-width: 100%;
          flex-wrap: nowrap;
          justify-content: flex-end;
        }

        &::-webkit-scrollbar {
          display: none;
        }
      }

      .scholar-open {
        flex: none;
        height: var(--workspace-control-height);
        justify-content: center;
        padding-block: 0;
      }
    }
  }
}
</style>
