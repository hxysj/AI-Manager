<template>
  <div class="consultation-history">
    <p v-if="!groups.length" class="history-empty">暂无策问记录</p>
    <section v-for="group in groups" :key="group.date" class="history-group">
      <h3>{{ group.date }}</h3>
      <ul>
        <li v-for="{ record, time } in group.items" :key="record.id">
          <button
            class="history-open"
            type="button"
            :aria-current="record.id === activeId ? 'true' : undefined"
            :disabled="disabled"
            @click="$emit('select', record)"
          >
            <span class="history-title">{{ record.title }}</span>
            <span class="history-time">{{ time }}</span>
          </button>
          <button
            class="history-delete"
            type="button"
            :aria-label="`删除策问：${record.title}`"
            :disabled="disabled"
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
  disabled: Boolean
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
.consultation-history {
  color: var(--color-text);

  .history-empty {
    margin: 0;
    padding: 22px 0;
    color: var(--color-text-muted);
    text-align: center;
  }

  .history-group {
    h3 {
      margin: 12px 0 5px;
      color: var(--color-text-muted);
      font: inherit;
      font-size: 13px;
    }

    ul {
      margin: 0;
      padding: 0;
      border: 1px solid var(--color-line);
      border-radius: 8px;
      list-style: none;
    }

    li {
      display: flex;
      align-items: center;
      gap: 6px;
      padding: 5px 8px;

      & + li {
        border-top: 1px solid var(--color-line);
      }

      button {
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

        .history-time {
          flex: none;
          color: var(--color-text-muted);
          font-size: 12px;
          font-variant-numeric: tabular-nums;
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
}
</style>
