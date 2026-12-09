<template>
  <main class="connections-page">
    <header class="page-head">
      <div class="head-actions">
        <template v-if="currentPresets.length">
          <select
            v-model="connectionPresetId"
            class="org-select"
            aria-label="选择要打开的组合"
            :disabled="opening"
          >
            <option value="" disabled>选择已保存的组合</option>
            <option
              v-for="item in currentPresets"
              :key="item.id"
              :value="item.id"
            >
              {{ item.name }} · 政事堂
            </option>
          </select>
          <button
            class="workspace-btn small"
            type="button"
            :disabled="!connected || opening || !connectionPresetId"
            @click="openConnectionPreset"
          >
            <ExternalLink :size="14" aria-hidden="true" />打开组合网页
          </button>
        </template>
        <button
          class="workspace-btn small"
          type="button"
          :disabled="refreshing || opening"
          @click="refresh()"
        >
          <RefreshCw :size="14" aria-hidden="true" />{{
            refreshing ? "正在检查…" : "刷新状态"
          }}
        </button>
      </div>
    </header>
    <ConnectionStatusPanel
      v-model:profile="profile"
      v-model:providers="connectionProviders"
      :profiles="profiles"
      :model-states="modelStates"
      :online-model-count="onlineModelCount"
      :notice="notice"
      :connected="connected"
      :linking="linking"
      :opening="opening"
      :refreshing="refreshing"
      @connect="connectProfile"
      @open-model="openModelPage"
      @check-model="refresh"
      @open-selected="openConnectionPages"
    />
  </main>
</template>

<script setup>
import { toRefs } from "vue"
import { ExternalLink, RefreshCw } from "lucide-vue-next"
import ConnectionStatusPanel from "./ConnectionStatusPanel.vue"

const props = defineProps({ workspace: { type: Object, required: true } })
const {
  currentPresets,
  connectionPresetId,
  opening,
  connected,
  openConnectionPreset,
  refreshing,
  refresh,
  profile,
  connectionProviders,
  profiles,
  modelStates,
  onlineModelCount,
  notice,
  linking,
  connectProfile,
  openModelPage,
  openConnectionPages
} = toRefs(props.workspace)
</script>

<style scoped lang="less">
.connections-page {
  .page-head {
    box-sizing: border-box;
    min-height: 46px;
    border-bottom: 1px solid var(--line);
    padding: 4px 12px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    background: var(--surface);
    flex-wrap: wrap;
    flex-shrink: 0;
    > :last-child {
      margin-inline-start: auto;
    }
    .workspace-btn,
    .org-select {
      box-sizing: border-box;
      height: 26px;
      padding-block: 0;
      line-height: 1.25;
    }
    .head-actions {
      display: flex;
      align-items: center;
      gap: 7px;
      flex-wrap: wrap;
    }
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
  }
}
</style>
