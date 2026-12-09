<template>
  <main class="archive-page">
    <header class="page-head">
      <div class="view-toggle" role="group" aria-label="记录类型">
        <button
          class="view-toggle-button"
          type="button"
          :aria-pressed="archiveFilter === 'council'"
          @click="archiveFilter = 'council'"
        >
          议事记录
        </button>
        <button
          class="view-toggle-button"
          type="button"
          :aria-pressed="archiveFilter === 'consultation'"
          @click="archiveFilter = 'consultation'"
        >
          咨询记录
        </button>
      </div>
    </header>
    <section class="content" aria-label="史馆记录">
      <p
        v-if="archiveFilter === 'consultation' && historyError"
        class="workspace-notice"
        role="alert"
      >
        {{ historyError }}
      </p>
      <ConsultationHistory
        v-if="archiveFilter === 'consultation'"
        :records="consultationRecords"
        :active-id="activeId"
        :disabled="working || opening || linking"
        @select="openWorkRecord"
        @delete="deleteConsultation"
      />
      <div v-else-if="!archiveRecords.length" class="page-empty">
        <Archive :size="30" aria-hidden="true" />
        <p>暂无议事记录</p>
      </div>
      <ul v-else class="record-list">
        <li
          v-for="item in archiveRecords"
          :key="item.id"
          class="workspace-panel record-card"
        >
          <button
            type="button"
            class="record-open"
            @click="previewRecordId = item.id"
          >
            <span class="record-title"
              >{{ item.council.messages[0].text.slice(0, 48)
              }}<small class="record-date">{{
                item.updatedAt ? new Date(item.updatedAt).toLocaleString() : ""
              }}</small></span
            >
            <span class="workspace-pill blue">{{
              item.council.ruling
                ? item.council.ruling.verdict === "approved"
                  ? "已批准"
                  : "已驳回"
                : pendingCouncilLabels[councilTaskStatus(item.council)] ||
                  "议事记录"
            }}</span>
          </button>
          <button
            type="button"
            class="record-delete"
            :aria-label="`删除议事记录：${item.council.messages[0].text.slice(0, 48)}`"
            :disabled="!canDeleteCouncilHistory(item)"
            @click="confirmDeleteCouncil(item)"
          >
            删除
          </button>
        </li>
      </ul>
    </section>
    <ElDialog
      :model-value="Boolean(previewRecord)"
      title="议事记录"
      class="zhishu-archive-preview"
      width="min(1200px, calc(100vw - 32px))"
      append-to=".zhishu-workspace"
      align-center
      destroy-on-close
      @update:model-value="!$event && (previewRecordId = '')"
    >
      <CouncilWorkspace
        v-if="previewRecord"
        :key="previewRecord.id"
        :workspace="workspace"
        :record="previewRecord"
      />
      <template #footer>
        <ElButton @click="previewRecordId = ''">关闭</ElButton>
        <ElButton
          type="primary"
          :disabled="!previewRecord || !canOpenWorkRecord(previewRecord)"
          @click="restorePreviewRecord"
        >
          恢复
        </ElButton>
      </template>
    </ElDialog>
  </main>
</template>

<script setup>
import { computed, ref, toRefs } from "vue"
import { Archive } from "lucide-vue-next"
import { ElButton, ElDialog, ElMessageBox } from "element-plus"
import "element-plus/es/components/button/style/css"
import "element-plus/es/components/dialog/style/css"
import "element-plus/es/components/message-box/style/css"
import { createMessage } from "@/utils/message"
import ConsultationHistory from "./ConsultationHistory.vue"
import CouncilWorkspace from "./CouncilWorkspace.vue"
import { councilTaskStatus } from "../council"

const pendingCouncilLabels = {
  awaiting_input: "等待补充",
  ready_to_archive: "待确认归档"
}

const props = defineProps({ workspace: { type: Object, required: true } })
const {
  archiveFilter,
  historyError,
  consultationRecords,
  activeId,
  working,
  opening,
  linking,
  canDeleteCouncilHistory,
  canOpenWorkRecord,
  openWorkRecord,
  deleteConsultation,
  deleteCouncilHistory,
  archiveRecords
} = toRefs(props.workspace)

// 预览只引用史馆记录，恢复时才载入政事堂。
const previewRecordId = ref("")
const previewRecord = computed(() =>
  archiveRecords.value.find((item) => item.id === previewRecordId.value)
)

function restorePreviewRecord() {
  const item = previewRecord.value
  if (!item || !canOpenWorkRecord.value(item)) return
  previewRecordId.value = ""
  openWorkRecord.value(item)
}

async function confirmDeleteCouncil(item) {
  try {
    await ElMessageBox.confirm(
      `删除「${item.council.messages[0].text.slice(0, 48)}」的本地议事记录？`,
      "删除议事记录",
      {
        confirmButtonText: "删除",
        cancelButtonText: "取消",
        type: "warning"
      }
    )
  } catch {
    return
  }
  try {
    await deleteCouncilHistory.value(item.id)
  } catch (error) {
    createMessage.error(error?.message || "无法删除本地议事记录。")
  }
}
</script>

<style scoped lang="less">
.archive-page {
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
    .view-toggle {
      .view-toggle-button {
        line-height: 1.25;
      }
    }
  }
  .content {
    min-height: 0;
    flex: 1;
    overflow: auto;
    padding: 14px 18px;
    background: var(--surface);
    .record-list {
      display: grid;
      gap: 10px;
      padding: 0;
      list-style: none;
      .record-card {
        display: flex;
        align-items: center;
        gap: 8px;
        padding: 6px 10px;
        &:hover {
          background: var(--blue-soft);
        }
        .record-open,
        .record-delete {
          border: 0;
          border-radius: 6px;
          background: transparent;
          cursor: pointer;
          &:disabled {
            opacity: 0.5;
            cursor: default;
          }
        }
        .record-open {
          display: grid;
          min-width: 0;
          flex: 1;
          grid-template-columns: minmax(0, 1fr) auto;
          align-items: center;
          gap: 7px;
          padding: 7px 5px;
          color: inherit;
          text-align: left;
          .record-title {
            overflow-wrap: anywhere;
            .record-date {
              display: block;
              color: var(--muted);
            }
          }
        }
        .record-delete {
          flex: none;
          padding: 4px 8px;
          color: var(--red);
          &:hover:not(:disabled) {
            text-decoration: underline;
          }
        }
      }
    }
  }
  .page-empty {
    display: grid;
    min-height: 100px;
    flex: 1;
    place-content: center;
    justify-items: center;
    padding: 8px;
    color: var(--muted);
    text-align: center;
    min-height: 160px;
  }
}

.view-toggle {
  display: inline-flex;
  background: var(--surface-2);
  border: 1px solid var(--line);
  border-radius: 7px;
  padding: 2px;
  gap: 2px;
  .view-toggle-button {
    border: 0;
    background: transparent;
    padding: 3px 8px;
    border-radius: 5px;
    color: var(--text-2);
    font-size: 13px;
    white-space: nowrap;
    &[aria-pressed="true"] {
      background: var(--blue-soft);
      color: var(--blue);
    }
  }
}

.view-toggle-button {
  &:disabled {
    opacity: 0.5;
    cursor: default;
  }
}
</style>

<style lang="less">
.zhishu-archive-preview.el-dialog {
  --el-dialog-bg-color: var(--surface);
  display: flex;
  height: min(800px, calc(100dvh - 32px));
  flex-direction: column;

  .el-dialog__header,
  .el-dialog__footer {
    flex: none;
  }
  .el-dialog__body {
    display: flex;
    min-height: 0;
    flex: 1;
    padding: 0;
    overflow: hidden;
    border-block: 1px solid var(--line);
    color: var(--text);
  }
}
</style>
