<template>
  <main class="archive-page">
    <header class="archive-header">
      <div class="archive-frame archive-heading">
        <h1 class="archive-title">史馆</h1>
        <div class="archive-filter" role="group" aria-label="记录类型">
          <button
            class="archive-filter-button"
            type="button"
            :aria-pressed="!isConsultation"
            @click="archiveFilter = 'council'"
          >
            议事记录
            <span class="filter-count">{{ archiveRecords.length }}</span>
          </button>
          <button
            class="archive-filter-button"
            type="button"
            :aria-pressed="isConsultation"
            @click="archiveFilter = 'consultation'"
          >
            咨询记录
            <span class="filter-count">{{ consultationRecords.length }}</span>
          </button>
        </div>
      </div>
    </header>
    <section class="archive-scroll" aria-label="史馆记录">
      <div class="archive-frame archive-content">
        <p
          v-if="isConsultation && historyError"
          class="workspace-notice archive-notice"
          role="alert"
        >
          {{ historyError }}
        </p>
        <WorkHistoryList
          archive-view
          :record-type="isConsultation ? '咨询' : '议事'"
          :open-label="isConsultation ? '查看' : '预览'"
          :records="visibleRecords"
          :active-id="isConsultation ? activeId : ''"
          :disabled="isConsultation && (working || opening || linking)"
          @select="
            isConsultation
              ? openWorkRecord($event)
              : (previewRecordId = $event.id)
          "
          @delete="
            isConsultation
              ? deleteConsultation($event)
              : confirmDeleteCouncil($event)
          "
        />
      </div>
    </section>
    <ElDialog
      :model-value="Boolean(previewRecord)"
      title="议事记录"
      class="zhishu-archive-preview"
      width="min(1200px, calc(100vw - 32px))"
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
import { ElButton, ElDialog, ElMessageBox } from "element-plus"
import "element-plus/es/components/button/style/css"
import "element-plus/es/components/dialog/style/css"
import "element-plus/es/components/message-box/style/css"
import { createMessage } from "@/utils/message"
import WorkHistoryList from "./WorkHistoryList.vue"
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

const isConsultation = computed(() => archiveFilter.value === "consultation")
const visibleRecords = computed(() => {
  if (isConsultation.value) return consultationRecords.value
  // 议事记录沿用归档页的更新时间和状态，转换为共用列表所需的字段。
  return archiveRecords.value.map((item) => ({
    id: item.id,
    title: item.council.messages[0].text,
    updatedAt: item.updatedAt,
    status: item.council.ruling
      ? item.council.ruling.verdict === "approved"
        ? "已批准"
        : "已驳回"
      : pendingCouncilLabels[councilTaskStatus(item.council)] || "议事记录",
    deleteDisabled: !canDeleteCouncilHistory.value(item)
  }))
})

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

async function confirmDeleteCouncil(id) {
  const item = archiveRecords.value.find((record) => record.id === id)
  if (!item || !canDeleteCouncilHistory.value(item)) return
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
  .archive-frame {
    width: min(100%, 900px);
    margin-inline: auto;
    padding-inline: clamp(12px, 3vw, 28px);
  }

  .archive-header {
    flex: none;
    border-bottom: 1px solid var(--line);
    background: var(--surface);

    .archive-heading {
      display: flex;
      min-height: 66px;
      flex-wrap: wrap;
      align-items: center;
      justify-content: space-between;
      gap: 10px 14px;
      padding-block: 12px;

      .archive-title {
        margin: 0;
        font-size: 21px;
        line-height: 1.2;
        color: var(--text);
      }

      .archive-filter {
        display: inline-flex;
        gap: 2px;
        padding: 2px;
        border: 1px solid var(--line);
        border-radius: 8px;
        background: var(--color-panel-soft);

        .archive-filter-button {
          display: inline-flex;
          height: var(--workspace-control-height);
          align-items: center;
          justify-content: center;
          gap: 6px;
          padding: 0 9px;
          border: 0;
          border-radius: 6px;
          background: transparent;
          color: var(--text-2);
          font-size: 13px;
          line-height: 1;
          white-space: nowrap;
          cursor: pointer;

          &[aria-pressed="true"] {
            background: var(--blue-soft);
            color: var(--blue);
            box-shadow: inset 0 0 0 1px var(--blue-border);
          }

          .filter-count {
            opacity: 0.8;
            font-size: 12px;
            font-variant-numeric: tabular-nums;
          }
        }
      }
    }
  }
  .archive-scroll {
    min-height: 0;
    flex: 1;
    overflow: auto;
    background: var(--color-panel-soft);

    .archive-content {
      padding-block: 20px 28px;
      .archive-notice {
        margin: 0 0 12px;
      }
    }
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
