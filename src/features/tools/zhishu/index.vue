<template>
  <section class="zhishu-workspace">
    <aside class="sidebar" aria-label="智枢工作区">
      <template v-for="item in pages" :key="item.id">
        <div v-if="item.group" class="side-caption">{{ item.group }}</div>
        <button
          type="button"
          class="nav-item"
          :class="{ active: page === item.id }"
          :title="item.label"
          :aria-label="item.label"
          :aria-current="page === item.id ? 'page' : undefined"
          @click="openWorkspacePage(item.id)"
        >
          <span class="nav-icon" aria-hidden="true">{{ item.icon }}</span>
          <span class="nav-label">{{ item.label }}</span>
          <span v-if="item.id === 'council'" class="nav-count"
            >{{ councilSeatCount }}人</span
          >
          <span v-if="item.id === 'archive'" class="nav-count">{{
            councilRecordCount
          }}</span>
          <span v-if="item.id === 'execution'" class="nav-count">{{
            pendingExecutionCount
          }}</span>
        </button>
      </template>
      <button
        class="nav-bottom"
        type="button"
        aria-label="网页 AI 连接状态"
        @click="openWorkspacePage('connections')"
      >
        <span class="connection-mini"
          ><span
            ><i class="dot" :class="{ off: !connected }" />网页 AI 连接</span
          >{{ onlineModelCount }}/{{ models.length }}</span
        >
      </button>
    </aside>
    <div
      v-if="page === 'consultation' || page === 'council'"
      class="main work-area"
    >
      <component
        :is="page === 'consultation' ? ConsultationWorkspace : CouncilWorkspace"
        class="main"
        :aria-label="activePage.label"
        :inert="needsOfficers"
        :workspace="workspace"
      />
      <div v-if="needsOfficers" class="offline-overlay">
        <button
          class="workspace-btn primary"
          type="button"
          @click="openWorkspacePage('connections')"
        >
          前往通政司召集官员
        </button>
      </div>
    </div>
    <ConnectionsWorkspace
      v-else-if="page === 'connections'"
      class="main"
      :aria-label="activePage.label"
      :workspace="workspace"
    />
    <WorkspaceArchive
      v-else-if="page === 'archive'"
      class="main"
      :aria-label="activePage.label"
      :workspace="workspace"
    />
    <WorkspaceExecution
      v-else
      class="main"
      :aria-label="activePage.label"
      :workspace="workspace"
    />
    <RoundDetailsDialog v-model="detailTurn" />
    <PresetEditorDialog
      v-model="presetDraft"
      :ready-models="readyModels"
      :error="presetError"
      :saving="savingPreset"
      :allow-copy="!council"
      @save="savePreset"
      @delete="deletePreset"
    />
  </section>
</template>

<script setup>
import { computed, toRefs } from "vue"
import { useZhishuWorkspace } from "./use-zhishu-workspace"
import ConsultationWorkspace from "./components/ConsultationWorkspace.vue"
import CouncilWorkspace from "./components/CouncilWorkspace.vue"
import ConnectionsWorkspace from "./components/ConnectionsWorkspace.vue"
import WorkspaceArchive from "./components/WorkspaceArchive.vue"
import WorkspaceExecution from "./components/WorkspaceExecution.vue"
import RoundDetailsDialog from "./components/RoundDetailsDialog.vue"
import PresetEditorDialog from "./components/PresetEditorDialog.vue"

const workspace = useZhishuWorkspace()
const {
  pages,
  page,
  openWorkspacePage,
  councilSeatCount,
  councilRecordCount,
  pendingExecutionCount,
  connected,
  onlineModelCount,
  models,
  activePage,
  detailTurn,
  presetDraft,
  readyModels,
  presetError,
  savingPreset,
  council,
  savePreset,
  deletePreset
} = toRefs(workspace)
const needsOfficers = computed(() => onlineModelCount.value === 0)
</script>

<style scoped lang="less">
.zhishu-workspace {
  --surface: #ffffff;
  --surface-2: #ffffff;
  --surface-3: #eef2f7;
  --line: #e5e9f0;
  --line-strong: #d4dce8;
  --text: #1e293b;
  --text-2: #475569;
  --muted: #8290a5;
  --blue: #3978d8;
  --blue-hover: #2d67c2;
  --blue-soft: #eef4ff;
  --blue-border: #cde0ff;
  --green: #1f9366;
  --green-bg: #eaf8f2;
  --amber: #b87619;
  --amber-bg: #fff7e8;
  --red: #c64545;
  --red-bg: #fff0f0;
  --purple: #6d4aff;
  --purple-bg: #f3efff;
  --shadow-sm: 0 2px 8px rgba(15, 23, 42, 0.04);
  --radius: 10px;
  --workspace-control-height: 32px;
  display: flex;
  flex: 1;
  min-width: 0;
  min-height: 0;
  background: var(--surface);
  color: var(--text);
  font-size: 16px;
  line-height: 1.5;
  .sidebar {
    width: 182px;
    flex: 0 0 182px;
    background: var(--surface-2);
    border-right: 1px solid var(--line);
    display: flex;
    flex-direction: column;
    gap: 4px;
    box-sizing: border-box;
    .side-caption {
      font-size: 13px;
      letter-spacing: 0.04em;
      color: var(--muted);
      padding: 10px 10px 4px;
    }
    .nav-item {
      border: 0;
      background: transparent;
      color: var(--text-2);
      text-align: left;
      padding: 9px 11px;
      border-radius: 8px;
      display: flex;
      align-items: center;
      gap: 9px;
      font-size: 16px;
      width: 100%;
      transition: 0.15s;
      position: relative;
      &:hover {
        background: var(--surface-3);
        color: var(--text);
      }
      &.active {
        background: var(--blue-soft);
        color: var(--blue);
        .nav-count {
          background: var(--blue);
          color: #fff;
        }
      }
      .nav-icon {
        width: 20px;
        text-align: center;
        font-size: 18px;
      }
      .nav-count {
        margin-left: auto;
        font-size: 13px;
        padding: 1px 6px;
        border-radius: 10px;
        background: var(--surface-3);
        color: var(--text-2);
      }
    }
    .nav-bottom {
      margin-top: auto;
      border-top: 1px solid var(--line);
      padding: 8px;
      width: 100%;
      border: 0;
      border-top: 1px solid var(--line);
      background: transparent;
      text-align: left;
      cursor: pointer;
      .connection-mini {
        display: flex;
        align-items: center;
        justify-content: space-between;
        color: var(--text-2);
        font-size: 14px;
        .dot {
          width: 7px;
          height: 7px;
          border-radius: 50%;
          display: inline-block;
          background: var(--green);
          margin-right: 5px;
          &.off {
            background: var(--red);
          }
        }
      }
    }
  }
  .main {
    min-width: 0;
    flex: 1;
    display: flex;
    flex-direction: column;
    overflow: hidden;
    background: var(--surface);
  }
  .work-area {
    position: relative;
    isolation: isolate;

    .offline-overlay {
      position: absolute;
      z-index: 2;
      inset: 0;
      display: flex;
      align-items: center;
      justify-content: center;
      background: color-mix(in srgb, var(--surface) 76%, transparent);
      backdrop-filter: blur(2px);

      .workspace-btn {
        min-height: 40px;
        padding-inline: 16px;
        box-shadow: var(--shadow-sm);

        &:focus-visible {
          outline: 2px solid var(--blue);
          outline-offset: 3px;
        }
      }
    }
  }
  :deep(.workspace-btn) {
    border: 1px solid var(--workspace-btn-border, var(--line));
    background: var(--workspace-btn-background, var(--surface));
    color: var(--workspace-btn-color, var(--text-2));
    padding: 6px 11px;
    border-radius: 8px;
    font-size: 15px;
    display: inline-flex;
    align-items: center;
    gap: 5px;
    white-space: nowrap;
    transition: 0.15s;
  }
  :deep(.workspace-btn:hover) {
    border-color: var(--blue-border);
    background: var(--blue-soft);
    color: var(--blue);
  }
  :deep(.workspace-btn:disabled) {
    opacity: 0.5;
    cursor: not-allowed;
  }
  :deep(.workspace-btn.primary) {
    background: var(--blue);
    border-color: var(--blue);
    color: #fff;
  }
  :deep(.workspace-btn.primary:hover) {
    background: var(--blue-hover);
    border-color: var(--blue-hover);
    color: #fff;
  }
  :deep(.workspace-btn.small) {
    padding: 4px 9px;
    font-size: 14px;
    border-radius: 7px;
  }
  :deep(.workspace-row) {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  :deep(.workspace-spread) {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
  }
  :deep(.workspace-panel) {
    background: var(--surface);
    border: 1px solid var(--line);
    border-radius: var(--radius);
    box-shadow: var(--shadow-sm);
  }
  :deep(.workspace-notice) {
    margin: 0;
    padding: 7px 9px;
    background: var(--amber-bg);
    color: var(--amber);
    overflow-wrap: anywhere;
  }
  :deep(.workspace-pill) {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    border-radius: 20px;
    padding: 3px 9px;
    font-size: 13px;
    background: var(--surface-3);
    color: var(--text-2);
    white-space: nowrap;
  }
  :deep(.workspace-pill.blue) {
    background: var(--blue-soft);
    color: var(--blue);
  }
  :deep(.workspace-connection-state) {
    color: var(--connection-tone, var(--text-2));
  }
  :deep(.workspace-connection-state[data-connection-state="ready"]) {
    --connection-tone: var(--green);
    --connection-bg: var(--green-bg);
  }
  :deep(.workspace-connection-state[data-connection-state="login-required"]) {
    --connection-tone: var(--color-warning);
    --connection-bg: var(--amber-bg);
  }
  :deep(.workspace-connection-state[data-connection-state="unavailable"]) {
    --connection-tone: var(--red);
    --connection-bg: var(--red-bg);
  }
  :deep(.workspace-connection-state.workspace-pill) {
    background: var(--connection-bg, var(--surface-3));
  }
  :deep(.academy-seal) {
    display: grid;
    width: 27px;
    height: 27px;
    flex: none;
    place-items: center;
    border: 1px solid #d9b26f;
    border-radius: 6px;
    background: linear-gradient(145deg, var(--seal), var(--seal-deep));
    color: #fff3da;
    font-family: "Songti SC", SimSun, serif;
    font-size: 16px;
    line-height: 1;
  }
}

:root[data-theme="dark"] {
  .zhishu-workspace {
    --surface: #1a212e;
    --surface-2: #1f2736;
    --surface-3: #263042;
    --line: #2b3548;
    --line-strong: #3a475f;
    --text: #edf2f7;
    --text-2: #cbd5e1;
    --muted: #8b9bb4;
    --blue: #4e8df0;
    --blue-hover: #3c7be0;
    --blue-soft: #1e2f4d;
    --blue-border: #2c4875;
    --green: #34c38f;
    --green-bg: #14332a;
    --amber: #f1b44c;
    --amber-bg: #382b16;
    --red: #f46a6a;
    --red-bg: #3b1d22;
    --purple: #9d85ff;
    --purple-bg: #2a2247;
  }
}
</style>
