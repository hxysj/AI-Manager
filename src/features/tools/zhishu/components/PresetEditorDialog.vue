<template>
  <ElDialog
    :model-value="Boolean(draft)"
    :title="draft?.id ? '编辑组合' : '新建组合'"
    class="zhishu-organization-dialog"
    width="min(620px, calc(100vw - 24px))"
    append-to-body
    align-center
    @update:model-value="!$event && (draft = null)"
  >
    <form
      v-if="draft"
      id="zhishu-organization-form"
      class="preset-form"
      :inert="saving"
      @submit.prevent="$emit('save')"
    >
      <div class="preset-header">
        <label class="org-name-row">
          <span>组合名称</span>
          <input
            v-model.trim="draft.name"
            placeholder="输入组合名称"
            required
            maxlength="64"
          />
        </label>
        <template v-if="mode === 'council'">
          <div class="roster-count">
            <span>人数</span>
            <ElSelect
              class="roster-count-select"
              aria-label="官员人数"
              :model-value="draft.members.length"
              popper-class="zhishu-roster-select-popper"
              fit-input-width
              :show-arrow="false"
              @change="setOfficerCount"
            >
              <ElOption
                v-for="count in [3, 4, 5, 6, 7, 8, 9]"
                :key="count"
                :label="`${count} 人`"
                :value="count"
              />
            </ElSelect>
          </div>
          <button
            type="button"
            :disabled="draft.members.length >= 9"
            @click="addOfficer"
          >
            添加官员
          </button>
        </template>
      </div>
      <template v-if="mode === 'council'">
        <div class="roster-rows">
          <div
            v-for="member in draft.members"
            :key="member.role"
            class="roster-row"
          >
            <span class="roster-avatar"
              ><CouncilCostume :role="member.role"
            /></span>
            <ElTooltip
              effect="light"
              placement="top-start"
              popper-class="zhishu-roster-duties-popper"
              :trigger="['hover', 'focus']"
              :enterable="false"
              :show-after="120"
              :hide-after="0"
            >
              <span class="roster-role" tabindex="0">{{
                memberName(member.role)
              }}</span>
              <template #content>
                <div class="roster-duties">
                  <span
                    v-for="duty in draftDuties.filter(
                      (item) => item.owner === member.role
                    )"
                    :key="duty.id"
                    :class="{ primary: duty.id === member.role }"
                  >
                    {{ duty.id === member.role ? "本职" : "兼任" }} ·
                    {{ duty.name }}
                  </span>
                </div>
              </template>
            </ElTooltip>
            <ElSelect
              v-model="member.provider"
              class="roster-model"
              :aria-label="`${memberName(member.role)}的模型`"
              placeholder="选择就绪模型"
              popper-class="zhishu-roster-select-popper"
              fit-input-width
              :show-arrow="false"
            >
              <ElOption
                v-if="member.provider && !isModelReady(member.provider)"
                :label="modelName(member.provider)"
                :value="member.provider"
              />
              <ElOption
                v-for="model in readyModels"
                :key="model.id"
                :label="model.name"
                :value="model.id"
              />
            </ElSelect>
            <button
              type="button"
              :aria-label="`移除 ${memberName(member.role)}`"
              :disabled="
                draft.members.length <= 3 ||
                councilRoles.some(
                  (role) => role.id === member.role && role.required
                )
              "
              @click="removeOfficer(member.role)"
            >
              移除
            </button>
          </div>
        </div>
      </template>
      <div v-else class="model-picker">
        <label v-for="model in readyModels" :key="model.id">
          <input
            v-model="draft.providers"
            :value="model.id"
            type="checkbox"
          />{{ model.name }}
        </label>
        <button
          v-for="provider in draft.providers.filter((id) => !isModelReady(id))"
          :key="provider"
          type="button"
          @click="
            draft.providers = draft.providers.filter((id) => id !== provider)
          "
        >
          移除 {{ modelName(provider) }}
        </button>
      </div>
      <p v-if="!readyModels.length" class="model-hint">
        请在通政司打开网页并完成登录，再来绑定模型。
      </p>
      <p v-if="error" role="alert">{{ error }}</p>
    </form>
    <template v-if="draft" #footer>
      <div class="preset-footer">
        <div class="preset-foot-note">
          {{
            mode === "council"
              ? "缺席的六部职能由三省兼任"
              : "选择要加入组合的模型"
          }}
        </div>
        <div class="preset-foot-actions">
          <button
            v-if="draft.id"
            class="delete-preset"
            type="button"
            :disabled="saving"
            @click="$emit('delete')"
          >
            删除组合
          </button>
          <button
            v-if="draft.id && allowCopy"
            type="button"
            :disabled="saving"
            @click="
              draft = {
                ...draft,
                id: '',
                name: `${draft.name} 副本`
              }
            "
          >
            复制
          </button>
          <button type="button" :disabled="saving" @click="draft = null">
            取消
          </button>
          <button
            type="submit"
            form="zhishu-organization-form"
            class="save"
            :disabled="saving"
          >
            {{ saving ? "正在核对…" : "保存组合" }}
          </button>
        </div>
      </div>
    </template>
  </ElDialog>
</template>

<script setup>
import { ElDialog, ElOption, ElSelect, ElTooltip } from "element-plus"
import "element-plus/es/components/dialog/style/css"
import "element-plus/es/components/select/style/css"
import "element-plus/es/components/tooltip/style/css"
import { computed } from "vue"
import { assignDuties, councilRoles, memberName } from "../council"
import { modelName } from "../models"
import CouncilCostume from "./CouncilCostume.vue"

const draft = defineModel({ type: Object, default: null })
const props = defineProps({
  mode: { type: String, required: true },
  readyModels: { type: Array, required: true },
  error: { type: String, default: "" },
  saving: Boolean,
  allowCopy: Boolean
})
defineEmits(["save", "delete"])

const draftDuties = computed(() => assignDuties(draft.value?.members || []))

function isModelReady(id) {
  return props.readyModels.some((model) => model.id === id)
}

function addOfficer() {
  const members = draft.value.members
  const next = councilRoles.find(
    (role) => !members.some((member) => member.role === role.id)
  )
  if (members.length < councilRoles.length && next) {
    members.push({ role: next.id, provider: "" })
  }
}

function removeOfficer(role) {
  draft.value.members = draft.value.members.filter(
    (member) => member.role !== role
  )
}

function setOfficerCount(count) {
  const members = draft.value.members
  while (members.length < count) {
    const previous = members.length
    addOfficer()
    if (members.length === previous) break
  }
  while (members.length > count) {
    // 缩编优先移除最后一个专项席位，已有核心官员设置始终保留。
    const index = members.findLastIndex(
      (member) =>
        !councilRoles.some((role) => role.id === member.role && role.required)
    )
    if (index === -1) break
    members.splice(index, 1)
  }
}
</script>

<style lang="less">
.zhishu-organization-dialog.el-dialog {
  --el-dialog-padding-primary: 0px;
  --el-dialog-bg-color: #fff;
  --el-dialog-title-font-size: 18px;
  --el-dialog-border-radius: 14px;
  --el-text-color-primary: #1e293b;
  display: flex;
  max-height: calc(100dvh - 24px);
  flex-direction: column;
  overflow: hidden;
  border: 1px solid #e5e9f0;
  box-shadow: 0 12px 32px #0f172a1f;
  color-scheme: light;

  .el-dialog__header {
    padding: 14px 42px 14px 20px;
    border-bottom: 1px solid #e5e9f0;

    .el-dialog__headerbtn {
      width: 44px;
      height: 48px;
    }
  }
  .el-dialog__body {
    min-height: 0;
    padding: 15px 20px;
    overflow: auto;
    color: #475569;
    font-size: 15px;

    .preset-form {
      display: grid;
      gap: 14px;

      .preset-header {
        display: flex;
        align-items: center;
        gap: 8px;
        white-space: nowrap;

        .org-name-row,
        .roster-count {
          display: flex;
          align-items: center;
          gap: 8px;
        }
        .org-name-row {
          flex: 1;
          min-width: 0;

          input {
            flex: 1;
          }
        }
        .roster-count,
        button {
          flex: none;
        }
        .roster-count {
          .roster-count-select {
            width: 76px;

            .el-select__wrapper {
              padding-inline: 8px;
            }
          }
        }
      }
      .roster-count-select,
      .roster-model {
        min-width: 0;
        --el-fill-color-blank: #fff;
        --el-border-color: #d4dce8;
        --el-border-color-hover: #a4b6cd;
        --el-text-color-regular: #1e293b;
        --el-text-color-placeholder: #64748b;
        --el-select-input-focus-border-color: #3978d8;

        .el-select__wrapper {
          min-height: 30px;
          border-radius: 7px;

          .el-select__input {
            outline: none;
          }
        }
      }
      .roster-rows {
        display: grid;
        gap: 12px;

        .roster-row {
          display: grid;
          grid-template-columns: 34px minmax(0, 1fr) minmax(0, 1fr) auto;
          align-items: center;
          gap: 8px;

          .roster-avatar {
            display: grid;
            width: 34px;
            height: 34px;
            place-items: center;
            overflow: hidden;
            border: 1px solid #dbc49c;
            border-radius: 8px;
            background: radial-gradient(circle at 50% 35%, #fffdf8, #f1e4ce);

            svg {
              width: 100%;
              height: 100%;
            }
          }
          .roster-role {
            justify-self: start;
            color: #1e293b;
            border-radius: 3px;
            cursor: help;

            &:focus-visible {
              outline: 2px solid #3978d8;
              outline-offset: 2px;
            }
          }
        }
      }
      .model-picker {
        display: grid;
        grid-template-columns: repeat(2, minmax(0, 1fr));
        gap: 6px;

        label {
          display: flex;
          align-items: center;
          gap: 6px;
          padding: 5px 9px;
          border: 1px solid #e5e9f0;
          border-radius: 7px;
        }
      }
      p {
        margin: 0;
        color: #b42318;

        &.model-hint {
          color: #64748b;
        }
      }
    }
  }
  .el-dialog__footer {
    padding: 10px 20px;
    border-top: 1px solid #e5e9f0;
    background: #fff;

    .preset-footer,
    .preset-foot-actions {
      display: flex;
      align-items: center;
      flex-wrap: wrap;
      gap: 7px;
    }
    .preset-footer {
      justify-content: space-between;

      .delete-preset {
        color: #b42318;
      }

      .preset-foot-note {
        color: #64748b;
        font-size: 13px;
      }
    }
  }
  .org-name-row input,
  .preset-form button,
  .preset-footer button {
    min-width: 0;
    min-height: 30px;
    padding: 4px 8px;
    border: 1px solid #d4dce8;
    border-radius: 7px;
    background: #fff;
    color: #1e293b;
    font: inherit;
  }
  .preset-form button,
  .preset-footer button {
    cursor: pointer;

    &:hover:not(:disabled) {
      border-color: #cde0ff;
      background: #eef4ff;
    }
    &:disabled {
      opacity: 0.5;
      cursor: default;
    }
    &.save {
      border-color: #3978d8;
      background: #3978d8;
      color: #fff;

      &:hover:not(:disabled) {
        background: #2d67c2;
      }
    }
  }
}

.zhishu-roster-select-popper.el-popper,
.zhishu-roster-duties-popper.el-popper {
  --el-bg-color-overlay: #fff;
  --el-border-color-light: #e5e9f0;
  --el-text-color-regular: #1e293b;
  border-radius: 8px;
  box-shadow: 0 8px 22px #0f172a1f;
}

.zhishu-roster-select-popper.el-popper {
  --el-color-primary: #3978d8;
  .el-select-dropdown {
    .el-select-dropdown__item {
      height: 30px;
      margin: 0 4px;
      padding: 0 8px;
      border-radius: 5px;
      line-height: 30px;

      &.is-hovering {
        background: #f3f6fa;
      }
      &.is-selected {
        background: #eef4ff;
      }
    }
  }
}

.zhishu-roster-duties-popper.el-popper {
  padding: 7px 10px;

  .roster-duties {
    display: grid;
    gap: 3px;
    color: #64748b;
    font-size: 13px;
    line-height: 1.5;

    .primary {
      color: #3978d8;
    }
  }
}
</style>
