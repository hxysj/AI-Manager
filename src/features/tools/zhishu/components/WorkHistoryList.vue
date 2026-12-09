<template>
  <div class="work-history" :class="{ 'archive-view': archiveView }">
    <p v-if="!groups.length" class="history-empty">暂无{{ recordType }}记录</p>
    <section v-for="group in groups" :key="group.date" class="history-group">
      <h3 class="history-group-title">{{ group.date }}</h3>
      <ul class="history-list">
        <li
          v-for="{ record, time } in group.items"
          :key="record.id"
          class="history-row"
        >
          <button
            class="history-open"
            type="button"
            :aria-current="record.id === activeId ? 'true' : undefined"
            :disabled="disabled"
            @click="$emit('select', record)"
          >
            <span
              class="history-title"
              :title="archiveView ? record.title : undefined"
            >{{ record.title }}</span>
            <span class="history-meta">
              <span class="history-time">{{ time }}</span>
              <template v-if="archiveView">
                <span v-if="record.status" class="history-status">
                  {{ record.status }}
                </span>
                <span v-else-if="record.id === activeId" class="history-status">
                  当前记录
                </span>
                <span class="history-action">{{ openLabel }}</span>
              </template>
            </span>
          </button>
          <button
            class="history-delete"
            type="button"
            :aria-label="`删除${recordType}：${record.title}`"
            :disabled="disabled || record.deleteDisabled"
            @click="$emit('delete', record.id)"
          >
            删除
          </button>
        </li>
      </ul>
    </section>
  </div>
</template>

<script setup>
import { computed } from "vue"

const props = defineProps({
  records: { type: Array, required: true },
  activeId: { type: String, required: true },
  disabled: Boolean,
  archiveView: Boolean,
  recordType: { type: String, default: "策问" },
  openLabel: { type: String, default: "查看" }
})
defineEmits(["select", "delete"])

const dateFormat = new Intl.DateTimeFormat("zh-CN", { dateStyle: "long" })
const timeFormat = new Intl.DateTimeFormat("zh-CN", {
  hour: "2-digit",
  minute: "2-digit",
  hourCycle: "h23"
})
const groups = computed(() => {
  const byDate = new Map()
  // 旧记录用已保存的更新时间，之后以最后一条消息的时间归组。
  const sorted = props.records
    .map((record) => ({
      record,
      timestamp: Number(record.lastMessageAt ?? record.updatedAt) || 0
    }))
    .sort((a, b) => b.timestamp - a.timestamp)
  for (const { record, timestamp } of sorted) {
    const date = timestamp ? dateFormat.format(timestamp) : "日期未记录"
    if (!byDate.has(date)) byDate.set(date, [])
    byDate.get(date).push({
      record,
      time: timestamp ? timeFormat.format(timestamp) : "时间未记录"
    })
  }
  return Array.from(byDate, ([date, items]) => ({ date, items }))
})
</script>

<style scoped lang="less">
.work-history {
  color: var(--color-text);

  .history-empty {
    margin: 0;
    padding: 22px 0;
    color: var(--color-text-muted);
    text-align: center;
  }

  .history-group {
    .history-group-title {
      margin: 12px 0 5px;
      color: var(--color-text-muted);
      font: inherit;
      font-size: 13px;
    }

    .history-list {
      margin: 0;
      padding: 0;
      border: 1px solid var(--color-line);
      border-radius: 8px;
      list-style: none;
    }

    .history-row {
      display: flex;
      align-items: center;
      gap: 6px;
      padding: 5px 8px;

      & + .history-row {
        border-top: 1px solid var(--color-line);
      }

      .history-open,
      .history-delete {
        padding: 4px 8px;
        border: 0;
        border-radius: 5px;
        background: transparent;
        font: inherit;
        cursor: pointer;

        &:disabled {
          opacity: 0.55;
          cursor: default;
        }
      }

      .history-open {
        display: flex;
        min-width: 0;
        flex: 1;
        align-items: baseline;
        justify-content: space-between;
        gap: 10px;
        color: inherit;
        text-align: left;

        &:hover:not(:disabled),
        &[aria-current="true"] {
          background: var(--color-primary-soft);
        }

        .history-title {
          overflow: hidden;
          text-overflow: ellipsis;
          white-space: nowrap;
        }

        .history-meta {
          flex: none;
          .history-time {
            color: var(--color-text-muted);
            font-size: 12px;
            font-variant-numeric: tabular-nums;
          }
        }
      }

      .history-delete {
        flex: none;
        color: var(--color-danger);

        &:hover:not(:disabled) {
          background: var(--color-danger-soft);
        }
      }
    }
  }

  &.archive-view {
    .history-empty {
      display: grid;
      min-height: 160px;
      place-items: center;
      border: 1px solid var(--color-line);
      border-radius: 10px;
      background: var(--color-panel);
    }

    .history-group {
      & + .history-group {
        margin-top: 20px;
      }

      .history-group-title {
        display: flex;
        align-items: center;
        gap: 12px;
        margin: 0 0 8px;
        &::after {
          height: 1px;
          flex: 1;
          background: var(--color-line);
          content: "";
        }
      }

      .history-list {
        overflow: hidden;
        border-radius: 10px;
        background: var(--color-panel);
      }

      .history-row {
        gap: 2px;
        padding: 5px 7px;

        &:has(> .history-open:hover:not([aria-current="true"], :disabled)) {
          background: var(--color-panel-soft);
        }

        &:has(> .history-open[aria-current="true"]) {
          background: var(--color-primary-soft);
        }

        .history-open {
          min-height: 44px;
          flex-wrap: wrap;
          align-items: center;
          gap: 4px 12px;
          padding: 6px 9px;
          border-radius: 6px;

          &:hover:not(:disabled),
          &[aria-current="true"] {
            background: transparent;
          }

          .history-title {
            min-width: 0;
            flex: 1 1 9ch;
            font-size: 14px;
          }

          .history-meta {
            display: flex;
            max-width: 100%;
            flex-wrap: wrap;
            align-items: center;
            gap: 3px 10px;
            .history-status {
              padding: 2px 6px;
              border-radius: 5px;
              background: var(--color-panel-soft);
              color: var(--color-text-muted);
              font-size: 12px;
              white-space: nowrap;
            }
            .history-action {
              color: var(--color-primary);
              font-size: 13px;
              white-space: nowrap;
            }
          }
        }

        .history-delete {
          display: inline-flex;
          min-height: 32px;
          align-items: center;
          justify-content: center;
          padding: 0 8px;
          color: var(--color-text-muted);
          font-size: 13px;
          white-space: nowrap;
          &:hover:not(:disabled),
          &:focus-visible:not(:disabled) {
            background: var(--color-danger-soft);
            color: var(--color-danger);
          }
        }
      }
    }
  }
}
</style>
