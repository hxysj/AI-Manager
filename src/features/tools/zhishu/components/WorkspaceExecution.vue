<template>
  <main class="execution-page">
    <section class="content" aria-label="批准的执行方案">
      <div v-if="!executionRecords.length" class="page-empty">
        <ClipboardList :size="30" aria-hidden="true" />
        <p>暂无已批准的执行方案</p>
      </div>
      <ul v-else class="record-list">
        <li
          v-for="item in executionRecords"
          :key="item.id"
          class="workspace-panel record-card"
        >
          <div class="workspace-spread plan-header">
            <span class="record-title"
              >{{ item.title
              }}<small class="record-date">{{
                item.council.stage === "archived" ? "已归档" : "执行记录"
              }}</small></span
            >
            <span class="record-tag"
              >{{ item.council.execution.results.length }} /
              {{ item.council.ruling.tasks.length }} 已登记</span
            >
            <button
              class="record-action"
              type="button"
              :disabled="!canOpenWorkRecord(item)"
              @click="openWorkRecord(item)"
            >
              {{ item.council.stage === "execution" ? "进入执行" : "查看议事"
              }}<ChevronRight :size="14" aria-hidden="true" />
            </button>
          </div>
          <ul class="plan-tasks">
            <li
              v-for="task in item.council.ruling.tasks"
              :key="task.id"
              class="task-item"
            >
              <span>{{ task.title }}</span>
              <span>{{ executionTaskStatus(item, task) }}</span>
            </li>
          </ul>
        </li>
      </ul>
    </section>
  </main>
</template>

<script setup>
import { toRefs } from "vue"
import { ChevronRight, ClipboardList } from "lucide-vue-next"

const props = defineProps({ workspace: { type: Object, required: true } })
const {
  executionRecords,
  canOpenWorkRecord,
  openWorkRecord,
  executionTaskStatus
} = toRefs(props.workspace)
</script>

<style scoped lang="less">
.execution-page {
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
        padding: 13px 15px;
        display: grid;
        gap: 7px;
        .record-title {
          flex: 1;
          overflow-wrap: anywhere;
          .record-date {
            display: block;
            color: var(--muted);
          }
        }
        .plan-tasks {
          display: grid;
          gap: 5px;
          margin: 0;
          padding: 0;
          list-style: none;
          .task-item {
            display: flex;
            align-items: center;
            gap: 9px;
            padding: 8px 10px;
            border: 1px solid var(--line);
            border-radius: 8px;
            background: var(--surface-2);
            font-size: 14px;
            justify-content: space-between;
          }
        }
        .plan-header {
          .record-action {
            color: inherit;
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
  .record-action {
    &:disabled {
      opacity: 0.5;
      cursor: default;
    }
  }
}
</style>
