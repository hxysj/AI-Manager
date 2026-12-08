<template>
  <div
    class="workspace-row preset-toolbar"
    :class="{ 'academy-preset': mode === 'consultation' }"
  >
    <span v-if="mode === 'consultation'" class="academy-seal" aria-hidden="true"
      >贤</span
    >
    <div class="workspace-row preset-group">
      <select
        id="zhishu-preset"
        class="org-select"
        v-model="presetId"
        :aria-label="mode === 'consultation' ? '咨询组合' : '官员组合'"
        :disabled="working || opening || Boolean(council)"
        @change="choosePreset"
      >
        <option :value="defaultPresetId">默认组</option>
        <option v-if="council && !activePreset" :value="presetId">
          本次议事（组合已删除）
        </option>
        <option
          v-for="preset in currentPresets"
          :key="preset.id"
          :value="preset.id"
        >
          {{ preset.name }}
        </option>
      </select>
      <button
        class="workspace-btn small"
        type="button"
        :disabled="working || opening || Boolean(council)"
        @click="editPreset()"
      >
        新建组合
      </button>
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
  </div>
</template>

<script setup>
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
  flex-wrap: wrap;
  .org-select {
    font-size: 14px;
    min-width: 150px;
    max-width: 180px;
    padding-inline: 8px;
    border: 1px solid var(--line-strong);
    border-radius: 7px;
    background: var(--surface);
    outline: none;
    transition: 0.15s;
    &:focus {
      border-color: var(--blue);
      box-shadow: 0 0 0 3px rgba(57, 120, 216, 0.12);
    }
  }
  .workspace-btn,
  .org-select {
    box-sizing: border-box;
    height: 26px;
    padding-block: 0;
    line-height: 1.25;
  }
  &.academy-preset {
    min-width: 0;
    gap: 9px;
    .preset-group {
      flex-wrap: wrap;
      gap: 2px;
      padding: 2px;
      border: 1px solid var(--paper-line);
      border-radius: 8px;
      background: var(--paper);
      .org-select,
      .workspace-btn {
        border-color: transparent;
        background: transparent;
      }
      .org-select {
        color: var(--ink-soft);
      }
    }
  }
}
</style>
