<template>
  <article
    class="quick-note-card"
    :class="[
      `note-color-${note.color || 'sand'}`,
      { 'is-selected': selected, 'is-summarizing': summaryCapture }
    ]"
    @contextmenu.prevent.stop="$emit('context', $event, note)"
  >
    <div class="note-card-head">
      <label class="note-card-select">
        <input
          type="checkbox"
          class="note-card-checkbox"
          :checked="selected"
          aria-label="选择便签"
          @change="$emit('select', note.id)"
        />
        <span class="note-type-pill">
          <span class="note-accent-dot" aria-hidden="true"></span>
          {{ typeName }}
        </span>
        <span v-if="note.encrypted" class="note-type-pill" title="已加密便签">
          <Lock :size="11" aria-hidden="true" />
          加密
        </span>
      </label>

      <span class="note-card-location" :title="locationLabel">
        <Folder :size="13" aria-hidden="true" />
        <span class="note-card-location-text">{{ locationLabel }}</span>
      </span>

      <button
        class="note-card-pin"
        :class="{ 'is-pinned': note.pinned }"
        type="button"
        :title="note.pinned ? '取消置顶' : '置顶'"
        :aria-label="note.pinned ? '取消置顶' : '置顶'"
        @click="$emit('pin', note)"
      >
        <Pin :size="14" :fill="note.pinned ? 'currentColor' : 'none'" />
      </button>
    </div>

    <div v-if="summaryCapture" class="note-card-summary">
      <span class="note-card-summary-status" role="status">
        <Sparkles :size="14" aria-hidden="true" />
        正在生成工作小结…
      </span>
      <button
        v-if="summaryCapture.id"
        class="note-card-summary-cancel"
        type="button"
        @click="$emit('cancel-summary', summaryCapture)"
      >
        取消生成
      </button>
    </div>

    <button class="note-card-open" type="button" @click="$emit('open', note)">
      <span class="note-card-title">{{ note.title || "无标题便签" }}</span>
      <span v-if="note.content" class="note-card-body">{{ note.content }}</span>
    </button>

    <div v-if="workStatus" class="note-card-tracking">
      <span class="note-card-status" :data-status="note.workTracking.status">
        {{ workStatus }}
      </span>
      <template v-if="note.workTracking.progress != null">
        <progress
          class="note-card-progress"
          :value="note.workTracking.progress"
          max="100"
          aria-label="工作完成进度"
        />
        <span class="note-card-progress-text">
          {{ note.workTracking.progress }}%
        </span>
      </template>
    </div>

    <div
      v-if="note.type === 'worklog' && note.worklog?.result"
      class="note-card-result"
    >
      <span class="note-card-result-label">结果</span>
      <span class="note-card-result-text">{{ note.worklog.result }}</span>
    </div>

    <div v-if="note.tasks?.length" class="note-card-tasks">
      <label
        v-for="task in note.tasks.slice(0, 4)"
        :key="task.id"
        class="note-card-task"
        :class="{ 'is-done': task.status === 'completed' }"
      >
        <input
          type="checkbox"
          class="note-card-checkbox"
          :checked="task.status === 'completed'"
          :disabled="note.lifecycle !== 'active' || task.status === 'cancelled'"
          @change="$emit('task', note, task)"
        />
        <span class="note-task-text">{{ task.title }}</span>
        <span v-if="task.dueDate" class="note-task-date">
          {{ task.dueDate }}
        </span>
      </label>
      <span v-if="note.tasks.length > 4" class="note-card-more">
        另有 {{ note.tasks.length - 4 }} 项待办
      </span>
    </div>

    <p v-if="note.pendingTime" class="note-card-pending">
      <Clock3 :size="13" aria-hidden="true" />
      <span>提醒时间待确认</span>
    </p>

    <div v-if="uniqueTags.length" class="note-card-tags">
      <span
        v-for="tag in uniqueTags.slice(0, 5)"
        :key="tag"
        class="note-card-tag"
      >
        #{{ tag }}
      </span>
    </div>

    <footer class="note-card-footer">
      <span
        class="note-card-date"
        :title="`记录于 ${formatDateTime(note.createdAt)}`"
      >
        <CalendarDays :size="13" aria-hidden="true" />
        <span>{{ displayDate }}</span>
      </span>

      <div class="note-card-footer-actions">
        <button
          v-if="note.lifecycle === 'active'"
          class="note-card-reminder"
          :class="{ 'has-reminder': Boolean(nextReminder) }"
          type="button"
          :aria-label="nextReminder ? '管理提醒' : '添加提醒'"
          @click="$emit('reminder', note)"
        >
          <Bell :size="13" aria-hidden="true" />
          <span>{{
            nextReminder ? formatDateTime(nextReminder).slice(5, 16) : "提醒"
          }}</span>
        </button>
        <button
          class="note-card-detail-btn"
          type="button"
          title="在抽屉中查看详情"
          @click="$emit('open', note)"
        >
          <span>详情</span>
          <ArrowUpRight :size="14" aria-hidden="true" />
        </button>
      </div>
    </footer>
  </article>
</template>

<script setup>
import { computed } from "vue"
import {
  ArrowUpRight,
  Bell,
  CalendarDays,
  Clock3,
  Folder,
  Lock,
  Pin,
  Sparkles
} from "lucide-vue-next"
import { noteTypes, workStateLabel } from "@/features/quick-notes/constant"
import { formatDateTime } from "@/utils/formatters"

const props = defineProps({
  note: { type: Object, required: true },
  folders: { type: Array, default: () => [] },
  nextReminder: { type: Number, default: null },
  selected: Boolean,
  summaryCapture: { type: Object, default: null }
})
defineEmits([
  "open",
  "select",
  "pin",
  "task",
  "reminder",
  "cancel-summary",
  "context"
])

// 卡片只渲染公开记录，操作交给工作区统一保存和处理版本冲突。
const typeName = computed(
  () => noteTypes.find((type) => type.id === props.note.type)?.label || "便签"
)
const workStatus = computed(() =>
  props.note.type === "worklog" && props.note.workTracking
    ? workStateLabel(props.note.workTracking)
    : ""
)
const groupName = computed(
  () =>
    props.folders.find((folder) => folder.id === props.note.groupId)?.name ||
    "收件箱"
)
const categoryName = computed(
  () =>
    props.folders.find((folder) => folder.id === props.note.categoryId)?.name ||
    "未分类"
)
const locationLabel = computed(() =>
  categoryName.value && categoryName.value !== "未分类"
    ? `${groupName.value} · ${categoryName.value}`
    : groupName.value
)
const uniqueTags = computed(() => [...new Set(props.note.tags || [])])
const displayDate = computed(
  () =>
    props.note.occurredOn ||
    new Date(props.note.createdAt).toLocaleDateString("sv-SE")
)
</script>

<style scoped lang="less">
.quick-note-card {
  --note-accent: #d97706;
  box-sizing: border-box;
  display: flex;
  flex-direction: column;
  gap: 10px;
  min-width: 0;
  padding: 16px 18px 14px;
  border: 1px solid var(--color-line);
  border-radius: 12px;
  background: var(--color-panel);
  transition:
    border-color 0.16s ease,
    box-shadow 0.16s ease;

  &:hover {
    border-color: var(--color-line-strong);
    box-shadow: 0 8px 20px -12px rgba(15, 23, 42, 0.22);
  }

  &.note-color-mint {
    --note-accent: #0d9488;
  }

  &.note-color-sky {
    --note-accent: #2563eb;
  }

  &.note-color-rose {
    --note-accent: #e11d48;
  }

  &.note-color-lavender {
    --note-accent: #7c3aed;
  }

  &.is-selected {
    border-color: var(--color-primary);
    background: color-mix(
      in srgb,
      var(--color-primary-soft) 45%,
      var(--color-panel)
    );
  }

  &.is-summarizing {
    border-color: var(--color-primary);
    animation: note-summary-pulse 2s ease-in-out infinite;
  }

  .note-card-checkbox {
    width: 15px;
    height: 15px;
    flex: none;
    margin: 0;
    accent-color: var(--color-primary);
    cursor: pointer;
  }

  .note-card-head {
    display: flex;
    flex: none;
    align-items: center;
    gap: 8px;
    min-width: 0;
    min-height: 26px;

    .note-card-select {
      display: inline-flex;
      flex: none;
      align-items: center;
      gap: 8px;
      cursor: pointer;

      .note-type-pill {
        display: inline-flex;
        align-items: center;
        justify-content: center;
        gap: 5px;
        height: 22px;
        padding: 0 8px;
        border: 1px solid var(--color-line);
        border-radius: 999px;
        background: var(--color-panel-soft);
        color: var(--color-text-muted);
        font-size: var(--font-size-xs);
        line-height: 1.2;
        white-space: nowrap;

        :deep(.lucide) {
          display: block;
          flex: none;
          transform: translateY(-1px);
        }

        .note-accent-dot {
          width: 7px;
          height: 7px;
          flex: none;
          border-radius: 50%;
          background: var(--note-accent);
          transform: translateY(-1px);
        }
      }
    }

    .note-card-location {
      display: inline-flex;
      flex: 1;
      min-width: 0;
      align-items: center;
      justify-content: flex-end;
      gap: 5px;
      color: var(--color-text-muted);
      font-size: var(--font-size-xs);
      line-height: 1.35;

      :deep(.lucide) {
        display: block;
        flex: none;
        transform: translateY(-1px);
      }

      .note-card-location-text {
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
        line-height: 1.35;
      }
    }

    .note-card-pin {
      display: inline-grid;
      width: 26px;
      height: 26px;
      flex: none;
      place-items: center;
      padding: 0;
      border: 1px solid transparent;
      border-radius: 6px;
      background: transparent;
      color: var(--color-text-soft);
      cursor: pointer;
      transition:
        border-color 0.15s ease,
        background-color 0.15s ease,
        color 0.15s ease;

      :deep(.lucide) {
        display: block;
      }

      &:hover,
      &.is-pinned {
        border-color: var(--color-info-line);
        background: var(--color-primary-soft);
        color: var(--color-primary);
      }
    }
  }

  .note-card-summary {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 7px 10px;
    border-radius: 8px;
    background: var(--color-primary-soft);
    color: var(--color-primary);
    font-size: var(--font-size-xs);

    .note-card-summary-status {
      display: inline-flex;
      align-items: center;
      gap: 6px;
    }

    .note-card-summary-cancel {
      flex: none;
      padding: 2px 4px;
      border: 0;
      background: transparent;
      color: inherit;
      font: inherit;
      cursor: pointer;

      &:hover {
        text-decoration: underline;
      }
    }
  }

  .note-card-open {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-height: 0;
    overflow: hidden;
    gap: 6px;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--color-text);
    text-align: left;
    font: inherit;
    cursor: pointer;

    .note-card-title {
      color: var(--color-text);
      font-size: var(--font-size-base);
      line-height: 1.45;
      overflow: hidden;
      text-overflow: ellipsis;
      white-space: nowrap;
      transition: color 0.15s ease;
    }

    &:hover {
      .note-card-title {
        color: var(--color-primary);
      }
    }

    .note-card-body {
      display: -webkit-box;
      -webkit-line-clamp: 3;
      -webkit-box-orient: vertical;
      overflow: hidden;
      color: var(--color-text-muted);
      font-size: var(--font-size-sm);
      line-height: 1.65;
      white-space: pre-wrap;
      overflow-wrap: anywhere;
    }
  }

  .note-card-tracking {
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--color-text-muted);
    font-size: var(--font-size-xs);

    .note-card-status {
      padding: 2px 8px;
      border-radius: 6px;
      background: var(--color-panel-soft);
      white-space: nowrap;

      &[data-status="in_progress"] {
        background: var(--color-primary-soft);
        color: var(--color-primary);
      }

      &[data-status="blocked"] {
        background: var(--color-warning-soft);
        color: var(--color-warning);
      }

      &[data-status="completed"] {
        background: var(--color-success-soft);
        color: var(--color-success);
      }
    }

    .note-card-progress {
      flex: 1;
      min-width: 0;
      height: 6px;
      accent-color: var(--color-primary);
    }

    .note-card-progress-text {
      flex: none;
      font-variant-numeric: tabular-nums;
    }
  }

  .note-card-result {
    display: flex;
    align-items: baseline;
    gap: 8px;
    padding: 8px 10px;
    border-radius: 8px;
    background: var(--color-panel-soft);
    font-size: var(--font-size-xs);
    line-height: 1.55;

    .note-card-result-label {
      flex: none;
      color: var(--note-accent);
    }

    .note-card-result-text {
      min-width: 0;
      color: var(--color-text-muted);
      overflow-wrap: anywhere;
    }
  }

  .note-card-tasks {
    display: flex;
    flex-direction: column;
    gap: 7px;
    padding: 10px 12px;
    border: 1px solid var(--color-line);
    border-radius: 8px;
    background: var(--color-panel-soft);

    .note-card-task {
      display: flex;
      align-items: center;
      gap: 8px;
      padding: 3px 5px;
      border-radius: 6px;
      font-size: var(--font-size-sm);
      line-height: 1.45;
      cursor: pointer;
      transition: background-color 0.15s ease;

      &:hover {
        background: var(--color-panel);
      }

      &.is-done {
        color: var(--color-text-muted);
        text-decoration: line-through;
      }

      .note-task-text {
        flex: 1;
        min-width: 0;
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
      }

      .note-task-date {
        flex: none;
        color: var(--color-text-soft);
        font-size: var(--font-size-xs);
        font-variant-numeric: tabular-nums;
      }
    }

    .note-card-more {
      color: var(--color-text-muted);
      font-size: var(--font-size-xs);
    }
  }

  .note-card-pending {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    margin: 0;
    color: var(--color-warning);
    font-size: var(--font-size-xs);
  }

  .note-card-tags {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;

    .note-card-tag {
      padding: 2px 8px;
      border-radius: 999px;
      background: var(--color-panel-soft);
      color: var(--color-text-muted);
      font-size: var(--font-size-xs);
    }
  }

  .note-card-footer {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    margin-top: auto;
    padding-top: 10px;
    border-top: 1px solid var(--color-line);
    color: var(--color-text-muted);
    font-size: var(--font-size-xs);

    .note-card-date {
      display: inline-flex;
      align-items: center;
      gap: 6px;
      line-height: 1;
      font-variant-numeric: tabular-nums;

      :deep(.lucide) {
        display: block;
        flex: none;
        transform: translateY(-1px);
      }
    }

    .note-card-footer-actions {
      display: flex;
      align-items: center;
      gap: 8px;

      .note-card-reminder {
        display: inline-flex;
        align-items: center;
        gap: 5px;
        height: 26px;
        padding: 0 9px;
        border: 1px solid var(--color-line);
        border-radius: 6px;
        background: var(--color-panel);
        color: var(--color-text-muted);
        font: inherit;
        line-height: 1;
        white-space: nowrap;
        cursor: pointer;
        transition:
          border-color 0.15s ease,
          background-color 0.15s ease,
          color 0.15s ease;

        :deep(.lucide) {
          display: block;
          flex: none;
          transform: translateY(-1px);
        }

        &:hover,
        &.has-reminder {
          border-color: var(--color-info-line);
          background: var(--color-primary-soft);
          color: var(--color-primary);
        }
      }

      .note-card-detail-btn {
        display: inline-flex;
        align-items: center;
        gap: 3px;
        height: 26px;
        padding: 0 6px;
        border: 0;
        border-radius: 6px;
        background: transparent;
        color: var(--color-text-muted);
        font: inherit;
        line-height: 1;
        cursor: pointer;

        :deep(.lucide) {
          display: block;
          flex: none;
          transform: translateY(-1px);
        }

        transition:
          background-color 0.15s ease,
          color 0.15s ease;

        :deep(.lucide) {
          display: block;
          flex: none;
        }

        &:hover {
          background: var(--color-primary-soft);
          color: var(--color-primary);
        }
      }
    }
  }
}

@keyframes note-summary-pulse {
  0%,
  100% {
    border-color: var(--color-primary);
  }
  50% {
    border-color: color-mix(
      in srgb,
      var(--color-primary) 45%,
      var(--color-line)
    );
    box-shadow: 0 0 0 3px var(--color-primary-soft);
  }
}
</style>
