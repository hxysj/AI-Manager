<template>
  <ul class="mcp-project-list" aria-label="已注册项目">
    <li v-for="project in projects" :key="project.id" class="mcp-project">
      <button
        class="mcp-project-row"
        type="button"
        :aria-expanded="project.id === selectedId"
        :disabled="busy"
        @click="$emit('toggle', project.id)"
      >
        <Folder :size="17" class="mcp-project-icon" aria-hidden="true" />
        <span class="mcp-project-identity">
          <strong>{{ project.name }}</strong>
          <span class="mcp-project-path" :title="project.root">
            {{ project.root }}
          </span>
        </span>
        <span class="mcp-project-grants">
          {{ grantSummary(project) }}
        </span>
        <ChevronDown
          :size="15"
          class="mcp-project-chevron"
          aria-hidden="true"
        />
      </button>
      <div v-if="project.id === selectedId" class="mcp-project-detail">
        <form
          v-for="item in providers"
          :key="item.id"
          class="mcp-grant-form"
          :aria-label="`${item.name} 项目授权`"
          @submit.prevent="
            $emit(
              'save-grant',
              item.id,
              grantRoots[item.id].trim(),
              grantWrites[item.id]
            )
          "
        >
          <div class="mcp-grant-head">
            <strong>{{ item.name }}</strong>
            <span
              class="mcp-grant-chip"
              :class="{ granted: project[item.id] !== null }"
            >
              {{
                project[item.id] === null
                  ? "未授权"
                  : project[item.id] || "整个项目"
              }}
            </span>
            <span v-if="project[item.id] !== null" class="mcp-grant-chip">
              {{ project.allowWrite?.[item.id] ? "可读写" : "只读" }}
            </span>
          </div>
          <div class="mcp-grant-controls">
            <label class="mcp-field mcp-grant-root">
              <span class="mcp-field-label">授权子目录</span>
              <input
                class="mcp-input"
                :value="grantRoots[item.id]"
                placeholder="例如 docs/specs"
                maxlength="1024"
                :disabled="grantDisabled(item.id)"
                @input="
                  grantRoots = { ...grantRoots, [item.id]: $event.target.value }
                "
              />
            </label>
            <button
              class="mcp-button mcp-accent-button"
              type="submit"
              :disabled="grantDisabled(item.id)"
            >
              保存授权
            </button>
            <button
              v-if="project[item.id] !== null"
              class="mcp-button"
              type="button"
              :disabled="grantDisabled(item.id)"
              @click="$emit('save-grant', item.id, null)"
            >
              撤销
            </button>
          </div>
          <label class="mcp-grant-write">
            <input
              type="checkbox"
              :checked="grantWrites[item.id]"
              :disabled="grantDisabled(item.id)"
              @change="
                grantWrites = {
                  ...grantWrites,
                  [item.id]: $event.target.checked
                }
              "
            />
            允许创建目录、修改和删除文件
          </label>
          <p v-if="item.id === 'chatgpt' && !hasChatgptTunnel" class="mcp-hint">
            先保存 ChatGPT 的 Tunnel ID 和 Runtime API Key。
          </p>
        </form>
        <div class="mcp-project-actions">
          <button
            class="mcp-button"
            type="button"
            :disabled="busy"
            @click="$emit('open-terminal')"
          >
            打开本机终端
          </button>
          <button
            class="mcp-button mcp-remove"
            type="button"
            :disabled="busy"
            @click="$emit('unregister')"
          >
            注销项目
          </button>
        </div>
      </div>
    </li>
  </ul>
</template>

<script setup>
import { ChevronDown, Folder } from "lucide-vue-next"

const props = defineProps({
  projects: { type: Array, required: true },
  providers: { type: Array, required: true },
  selectedId: { type: String, required: true },
  hasChatgptTunnel: { type: Boolean, required: true },
  busy: { type: Boolean, required: true }
})
const grantRoots = defineModel("grantRoots", { type: Object, required: true })
const grantWrites = defineModel("grantWrites", { type: Object, required: true })
defineEmits(["toggle", "save-grant", "open-terminal", "unregister"])

// 区分未授权和空字符串授权，空字符串表示整个项目。
function grantSummary(project) {
  if (project.chatgpt !== null && project.gemini !== null) return "已授权两端"
  if (project.chatgpt !== null) return "ChatGPT 已授权"
  if (project.gemini !== null) return "Gemini 已授权"
  return "未授权"
}

function grantDisabled(provider) {
  return props.busy || (provider === "chatgpt" && !props.hasChatgptTunnel)
}
</script>

<style scoped lang="less">
@import (reference) "@/features/tools/web-mcp/controls.less";

.mcp-project-list {
  display: flex;
  flex-direction: column;
  gap: 8px;
  margin: 0;
  padding: 0;
  list-style: none;

  .mcp-project {
    min-width: 0;
    border: 1px solid var(--color-line);
    border-radius: 9px;

    .mcp-project-row {
      display: flex;
      width: 100%;
      align-items: center;
      gap: 8px;
      padding: 8px 10px;
      border: 0;
      border-radius: 8px;
      background: transparent;
      color: var(--color-text);
      font: inherit;
      font-size: var(--font-size-sm);
      text-align: start;
      cursor: pointer;

      &:hover:not(:disabled),
      &[aria-expanded="true"] {
        background: var(--color-panel-soft);
      }

      &:focus-visible {
        outline: 2px solid var(--color-primary);
        outline-offset: -2px;
      }

      &:disabled {
        cursor: not-allowed;
      }

      .mcp-project-icon,
      .mcp-project-chevron {
        flex: none;
        color: var(--color-text-muted);
      }

      &[aria-expanded="true"] .mcp-project-chevron {
        transform: rotate(180deg);
      }

      .mcp-project-identity {
        display: flex;
        min-width: 0;
        flex: 1;
        flex-direction: column;
        overflow-wrap: anywhere;

        .mcp-project-path {
          overflow: hidden;
          color: var(--color-text-muted);
          font-size: var(--font-size-xs);
          text-overflow: ellipsis;
          white-space: nowrap;
        }
      }

      .mcp-project-grants {
        color: var(--color-text-muted);
        font-size: var(--font-size-xs);
      }
    }

    .mcp-project-detail {
      display: flex;
      flex-direction: column;
      gap: 10px;
      padding: 0 10px 10px;

      .mcp-grant-form {
        .mcp-grant-write {
          display: flex;
          align-items: center;
          gap: 6px;
          width: fit-content;
          font-size: 12px;

          input {
            margin: 0;
          }
        }

        display: flex;
        flex-direction: column;
        gap: 8px;
        padding: 10px 0 2px;
        border-top: 1px solid var(--color-line);

        .mcp-grant-head {
          display: flex;
          flex-wrap: wrap;
          align-items: baseline;
          gap: 5px 8px;
          font-size: var(--font-size-sm);

          .mcp-grant-chip {
            max-width: 100%;
            padding: 3px 8px;
            border-radius: 9px;
            background: var(--color-panel-soft);
            color: var(--color-text-muted);
            font-size: var(--font-size-xs);
            overflow-wrap: anywhere;

            &.granted {
              background: var(--color-success-soft);
              color: var(--color-success);
            }
          }
        }

        .mcp-grant-controls {
          display: flex;
          flex-wrap: wrap;
          align-items: flex-end;
          gap: 8px;

          .mcp-grant-root {
            display: flex;
            min-width: 0;
            flex: 1 1 132px;
            flex-direction: column;
            gap: 6px;

            .mcp-field-label {
              font-size: var(--font-size-sm);
            }

            .mcp-input {
              .mcp-input-style();
            }
          }

          .mcp-button {
            .mcp-button-style();
          }
        }

        .mcp-hint {
          margin: 0;
          color: var(--color-text-muted);
          font-size: var(--font-size-sm);
          line-height: 1.55;
        }
      }

      .mcp-project-actions {
        display: flex;
        flex-wrap: wrap;
        justify-content: flex-end;
        gap: 8px;

        .mcp-button {
          .mcp-button-style();

          &.mcp-remove {
            color: var(--color-danger);
          }
        }
      }
    }
  }
}
</style>
