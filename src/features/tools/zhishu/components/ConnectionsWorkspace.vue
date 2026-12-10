<template>
  <main class="connections-page">
    <header class="page-head">
      <div class="connection-heading">
        <h1 class="page-title">通政司</h1>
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
              <ExternalLink :size="14" aria-hidden="true" />
              <span>打开组合网页</span>
            </button>
          </template>
          <button
            class="workspace-btn small"
            type="button"
            :disabled="refreshing || opening"
            @click="refresh()"
          >
            <RefreshCw :size="14" aria-hidden="true" />
            <span>{{ refreshing ? "正在检查…" : "刷新状态" }}</span>
          </button>
        </div>
      </div>
    </header>
    <ConnectionStatusPanel
      v-model:profile="profile"
      v-model:providers="connectionProviders"
      :deep-seek-modes="deepSeekModes"
      :updating-deep-seek-modes="updatingDeepSeekModes"
      :profiles="profiles"
      :model-states="modelStates"
      :online-model-count="onlineModelCount"
      :notice="notice"
      :connected="connected"
      :linking="linking"
      :opening="opening"
      :refreshing="refreshing"
      :working="working"
      @connect="connectProfile"
      @open-model="openModelPage"
      @check-model="refresh"
      @toggle-deep-seek-mode="toggleDeepSeekMode"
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
  deepSeekModes,
  updatingDeepSeekModes,
  toggleDeepSeekMode,
  working,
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
  --connection-content-width: 980px;
  --connection-gutter: clamp(12px, 2.5vw, 24px);

  .page-head {
    flex: none;
    border-bottom: 1px solid var(--line);
    background: var(--surface);

    .connection-heading {
      display: flex;
      width: min(100%, var(--connection-content-width));
      min-height: 66px;
      flex-wrap: wrap;
      align-items: center;
      justify-content: space-between;
      gap: 8px 12px;
      margin-inline: auto;
      padding: 12px var(--connection-gutter);

      .page-title {
        margin: 0;
        color: var(--text);
        font-size: 21px;
        line-height: 1.2;
      }
      .head-actions {
        display: flex;
        min-width: 0;
        flex-wrap: wrap;
        align-items: center;
        gap: 7px;
        .workspace-btn.small,
        .org-select {
          height: var(--workspace-control-height);
          padding-block: 0;
          font-size: 13px;
          line-height: 1;
        }
        .workspace-btn.small {
          justify-content: center;
        }
        .org-select {
          min-width: 0;
          width: 168px;
          max-width: 100%;
          padding-inline: 8px;
          border: 1px solid var(--line-strong);
          border-radius: 7px;
          background: var(--surface);
          color: var(--text);
        }
      }
    }
  }
}
</style>
