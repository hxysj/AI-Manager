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
        <li v-for="item in archiveRecords" :key="item.id">
          <button
            type="button"
            class="workspace-panel record-card record-open"
            :disabled="!canOpenWorkRecord(item)"
            @click="openWorkRecord(item)"
          >
            <span class="record-title"
              >{{ item.title
              }}<small class="record-date">{{
                item.updatedAt ? new Date(item.updatedAt).toLocaleString() : ""
              }}</small></span
            >
            <span v-if="item.council" class="workspace-pill blue">{{
              councilStages[item.council.stage] || "议事记录"
            }}</span>
            <span v-else class="record-tag">{{ item.turns.length }} 轮</span>
            <ChevronRight :size="16" aria-hidden="true" />
          </button>
        </li>
      </ul>
    </section>
  </main>
</template>

<script setup>
import { toRefs } from "vue"
import { Archive, ChevronRight } from "lucide-vue-next"
import { councilStages } from "../council"
import ConsultationHistory from "./ConsultationHistory.vue"

const props = defineProps({ workspace: { type: Object, required: true } })
const {
  archiveFilter,
  historyError,
  consultationRecords,
  activeId,
  working,
  opening,
  linking,
  canOpenWorkRecord,
  openWorkRecord,
  deleteConsultation,
  archiveRecords
} = toRefs(props.workspace)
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
        padding: 13px 15px;
        display: grid;
        gap: 7px;
        &.record-open {
          width: 100%;
          grid-template-columns: 1fr auto auto;
          align-items: center;
          text-align: left;
          cursor: pointer;
          &:disabled {
            opacity: 0.5;
            cursor: default;
          }
        }
        .record-title {
          flex: 1;
          overflow-wrap: anywhere;
          .record-date {
            display: block;
            color: var(--muted);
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
