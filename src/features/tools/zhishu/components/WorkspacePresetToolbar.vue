<template>
  <div class="workspace-row preset-toolbar">
    <div class="workspace-row zhishu-preset-group">
      <ElSelect
        id="zhishu-preset"
        class="org-select"
        v-model="presetId"
        :aria-label="mode === 'consultation' ? '咨询组合' : '官员组合'"
        :disabled="working || opening || Boolean(council)"
        placeholder="选择组合"
        popper-class="zhishu-workspace-preset-popper"
        fit-input-width
        :show-arrow="false"
        @change="choosePreset"
      >
        <ElOption label="默认组" :value="defaultPresetId" />
        <ElOption
          v-if="council && !activePreset"
          label="本次议事（组合已删除）"
          :value="presetId"
        />
        <ElOption
          v-for="preset in currentPresets"
          :key="preset.id"
          :label="preset.name"
          :value="preset.id"
        />
      </ElSelect>
      <button
        class="workspace-btn small"
        type="button"
        :disabled="working || opening || Boolean(council)"
        @click="editPreset()"
      >
        新建组合
      </button>
    </div>
    <button
      v-if="presetId !== defaultPresetId && activePreset && !council?.paused"
      class="workspace-btn small"
      type="button"
      :disabled="working || opening"
      @click="editPreset(presetId)"
    >
      编辑组合
    </button>
    <button
      v-if="scopeMembers.length"
      class="workspace-btn small"
      type="button"
      :disabled="!connected || working || opening"
      @click="openModels(scopeMembers)"
    >
      打开组合网页
    </button>
    <span v-if="mode === 'council'" class="workspace-pill ok">
      职能 {{ rosterDuties.length }}/9
    </span>
  </div>
</template>

<script setup>
import { ElOption, ElSelect } from "element-plus"
import "element-plus/es/components/select/style/css"
import { toRefs } from "vue"

const props = defineProps({ workspace: { type: Object, required: true } })
const {
  mode,
  presetId,
  working,
  opening,
  council,
  choosePreset,
  defaultPresetId,
  activePreset,
  currentPresets,
  editPreset,
  scopeMembers,
  connected,
  openModels,
  rosterDuties
} = toRefs(props.workspace)
</script>

<style scoped lang="less">
.preset-toolbar {
  min-width: 0;
  flex-wrap: wrap;
  .workspace-btn {
    box-sizing: border-box;
    height: var(--workspace-control-height);
    padding-block: 0;
    line-height: 1.25;
  }
  .zhishu-preset-group {
    gap: 0;
    border: 1px solid var(--preset-line);
    border-radius: 7px;
    background: var(--preset-surface);
    .org-select {
      width: 162px;
      --el-font-size-base: 15px;
      --el-fill-color-blank: var(--preset-surface);
      --el-fill-color-light: var(--preset-hover);
      --el-border-color: transparent;
      --el-border-color-hover: var(--preset-line);
      --el-text-color-regular: var(--preset-ink);
      --el-text-color-placeholder: var(--preset-ink);
      --el-select-input-focus-border-color: var(--preset-ink);
      :deep(.el-select__wrapper) {
        min-height: var(--workspace-control-height);
        padding: 0 10px;
        font-size: 15px;
        border-radius: 6px 0 0 6px;
        .el-select__input {
          outline: none;
        }
      }
    }
    .workspace-btn {
      border: 0;
      border-inline-start: 1px solid var(--preset-line);
      border-radius: 0 6px 6px 0;
      background: transparent;
      color: var(--preset-ink);
      &:hover:not(:disabled) {
        border-color: var(--preset-line);
        background: var(--preset-hover);
      }
    }
  }
}
</style>

<style lang="less">
.zhishu-preset-group,
.zhishu-workspace-preset-popper.el-popper {
  --preset-surface: #fff;
  --preset-line: #dedede;
  --preset-ink: #202020;
  --preset-hover: #f2f2f2;
}

:root[data-theme="dark"] {
  .zhishu-preset-group,
  .zhishu-workspace-preset-popper.el-popper {
    --preset-surface: #202020;
    --preset-line: #454545;
    --preset-ink: #f4f4f4;
    --preset-hover: #353535;
  }
}

.zhishu-workspace-preset-popper.el-popper {
  --el-bg-color-overlay: var(--preset-surface);
  --el-border-color-light: var(--preset-line);
  --el-text-color-regular: var(--preset-ink);
  --el-color-primary: var(--preset-ink);
  --el-fill-color-light: var(--preset-hover);
  border-radius: 7px;
  box-shadow: 0 6px 18px #00000014;
  .el-select-dropdown {
    .el-select-dropdown__item {
      height: 34px;
      margin: 0 4px;
      padding: 0 8px;
      border-radius: 4px;
      font-size: 15px;
      line-height: 34px;
      &.is-selected {
        background: var(--preset-hover);
      }
    }
  }
}
</style>
