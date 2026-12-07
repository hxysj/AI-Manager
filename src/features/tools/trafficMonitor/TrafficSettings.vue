<template>
  <ElDialog
    :model-value="true"
    :title="isRules ? '分流规则' : '代理服务器'"
    :width="isRules ? '710px' : '500px'"
    :close-on-click-modal="false"
    append-to-body
    @update:model-value="
      (value) => {
        if (!value) emit('close')
      }
    "
  >
    <section class="traffic-settings">
      <div class="settings-workspace">
        <div class="settings-table-scroll">
          <table class="settings-table">
            <thead v-if="isRules">
              <tr>
                <th>规则名称</th>
                <th>应用程序</th>
                <th>目标主机</th>
                <th>目标端口</th>
                <th>动作</th>
              </tr>
            </thead>
            <thead v-else>
              <tr>
                <th>地址</th>
                <th>端口</th>
                <th>类型</th>
              </tr>
            </thead>
            <tbody v-if="isRules">
              <tr
                v-for="row in config.rules"
                :key="row.id"
                :class="{ selected: row.id === selectedId }"
                @click="select(row)"
                @dblclick="edit(row)"
              >
                <td>
                  <label>
                    <input
                      v-model="row.enabled"
                      type="checkbox"
                      :aria-label="`启用 ${row.name}`"
                    />
                    <button
                      type="button"
                      class="table-select"
                      @click="select(row)"
                    >
                      {{ row.name }}
                    </button>
                  </label>
                </td>
                <td>{{ row.applications || "任意" }}</td>
                <td>{{ row.hosts || "任意" }}</td>
                <td>{{ row.ports || "任意" }}</td>
                <td>{{ actionName(row.action) }}</td>
              </tr>
              <tr class="default-rule">
                <td>默认</td>
                <td>任意</td>
                <td>任意</td>
                <td>任意</td>
                <td>
                  <select v-model="config.defaultAction" aria-label="默认动作">
                    <option
                      v-for="action in actions"
                      :key="action.value"
                      :value="action.value"
                    >
                      {{ action.label }}
                    </option>
                  </select>
                </td>
              </tr>
            </tbody>
            <tbody v-else>
              <tr
                v-for="row in config.proxies"
                :key="row.id"
                :class="{ selected: row.id === selectedId }"
                @click="select(row)"
                @dblclick="edit(row)"
              >
                <td>
                  <button
                    type="button"
                    class="table-select"
                    @click="select(row)"
                  >
                    {{ row.address }}
                  </button>
                </td>
                <td>{{ row.port }}</td>
                <td>SOCKS5</td>
              </tr>
              <tr v-if="!config.proxies.length">
                <td colspan="3" class="empty-settings">暂无代理服务器</td>
              </tr>
            </tbody>
          </table>
        </div>
        <div v-if="isRules" class="settings-order" aria-label="规则顺序">
          <button
            type="button"
            aria-label="上移规则"
            :disabled="selectedIndex <= 0"
            @click="move(-1)"
          >
            <ChevronUp :size="15" aria-hidden="true" />
          </button>
          <button
            type="button"
            aria-label="下移规则"
            :disabled="selectedIndex < 0 || selectedIndex >= rows.length - 1"
            @click="move(1)"
          >
            <ChevronDown :size="15" aria-hidden="true" />
          </button>
        </div>
        <div v-else class="settings-actions proxy-actions">
          <button type="button" @click="edit()">添加…</button>
          <button type="button" :disabled="!selected" @click="edit(selected)">
            编辑…
          </button>
          <button type="button" :disabled="!selected" @click="remove">
            删除
          </button>
          <button
            type="button"
            :disabled="!selected || checking"
            @click="checkProxy"
          >
            {{ checking ? "检查中…" : "检查端口…" }}
          </button>
        </div>
      </div>

      <div v-if="isRules" class="settings-actions rule-actions">
        <button type="button" @click="edit()">添加…</button>
        <button
          type="button"
          :disabled="!selected"
          @click="edit({ ...selected, id: '', name: `${selected.name} 副本` })"
        >
          复制…
        </button>
        <button type="button" :disabled="!selected" @click="edit(selected)">
          编辑…
        </button>
        <button type="button" :disabled="!selected" @click="remove">
          删除
        </button>
      </div>

      <form
        v-if="editor"
        class="settings-editor"
        @submit.prevent="commitEditor"
      >
        <div v-if="isRules" class="editor-fields">
          <label
            ><span>规则名称</span
            ><input
              v-model.trim="editor.name"
              required
              maxlength="80"
              autofocus
          /></label>
          <label
            ><span>应用程序</span
            ><input
              v-model.trim="editor.applications"
              placeholder="程序名或完整路径"
          /></label>
          <label
            ><span>目标主机</span
            ><input v-model.trim="editor.hosts" placeholder="留空为任意"
          /></label>
          <label
            ><span>目标端口</span
            ><input v-model.trim="editor.ports" placeholder="留空为任意"
          /></label>
          <label>
            <span>动作</span>
            <select v-model="editor.action">
              <option
                v-for="action in actions"
                :key="action.value"
                :value="action.value"
              >
                {{ action.label }}
              </option>
            </select>
          </label>
        </div>
        <div v-else class="editor-fields">
          <label
            ><span>地址</span
            ><input
              v-model.trim="editor.address"
              required
              maxlength="253"
              placeholder="IP 地址或主机名"
              autofocus
          /></label>
          <label
            ><span>端口</span
            ><input
              v-model.number="editor.port"
              type="number"
              min="1"
              max="65535"
              required
          /></label>
        </div>
        <div class="settings-actions editor-actions">
          <button type="submit">确定</button>
          <button type="button" @click="editor = null">取消编辑</button>
        </div>
      </form>
      <p
        v-if="feedback"
        class="settings-feedback"
        :class="{ 'is-error': failed }"
        role="status"
      >
        {{ feedback }}
      </p>
      <p class="settings-note">
        {{
          isRules
            ? "规则按从上到下的顺序匹配。当前保存的是草稿，应用分流需要 Windows 后台服务。"
            : "检查端口只验证 TCP 连通。当前保存的是草稿，应用分流需要 Windows 后台服务。"
        }}
      </p>
    </section>
    <template #footer>
      <div class="traffic-settings">
        <div class="settings-actions dialog-actions">
          <button type="button" :disabled="Boolean(editor)" @click="save">
            保存草稿
          </button>
          <button type="button" @click="emit('close')">取消</button>
        </div>
      </div>
    </template>
  </ElDialog>
</template>

<script setup>
import { computed, ref } from "vue"
import { ElDialog } from "element-plus"
import { ChevronDown, ChevronUp } from "lucide-vue-next"
import { trafficMonitorApi } from "@/api/modules/traffic-monitor"

const props = defineProps({
  mode: { type: String, required: true }
})
const emit = defineEmits(["close"])
const storageKey = "traffic-monitor:settings-draft"
const config = ref({ rules: [], proxies: [], defaultAction: "direct" })
const selectedId = ref("")
const editor = ref(null)
const feedback = ref("")
const failed = ref(false)
const checking = ref(false)
let checkId = 0

const isRules = computed(() => props.mode === "rules")
const rows = computed(() =>
  isRules.value ? config.value.rules : config.value.proxies
)
const selectedIndex = computed(() =>
  rows.value.findIndex((row) => row.id === selectedId.value)
)
const selected = computed(() => rows.value[selectedIndex.value])
const actions = computed(() => [
  { value: "direct", label: "直连" },
  { value: "block", label: "阻断" },
  ...config.value.proxies.map((proxy) => ({
    value: proxy.id,
    label: `SOCKS5 ${proxy.address.includes(":") ? `[${proxy.address}]` : proxy.address}:${proxy.port}`
  }))
])

try {
  const draft = localStorage.getItem(storageKey)
  if (draft) config.value = JSON.parse(draft)
} catch {
  notify("无法读取已保存的配置草稿", true)
}

function notify(message, isError = false) {
  feedback.value = message
  failed.value = isError
}

function actionName(value) {
  return (
    actions.value.find((action) => action.value === value)?.label ||
    "代理不存在"
  )
}

function select(row) {
  if (selectedId.value === row.id) return
  selectedId.value = row.id
  checkId += 1
  checking.value = false
  notify("")
}

function edit(row) {
  if (row?.id) select(row)
  notify("")
  editor.value = row
    ? { ...row }
    : isRules.value
      ? {
          id: "",
          enabled: true,
          name: "",
          applications: "",
          hosts: "",
          ports: "",
          action: "direct"
        }
      : { id: "", address: "", port: "" }
}

function commitEditor() {
  const entry = { ...editor.value }
  if (isRules.value) {
    if (!entry.name) return notify("请输入规则名称", true)
  } else {
    const address = entry.address.replace(/^\[([^\]]+)\]$/, "$1")
    if (!address || /[\s/?#@\[\]]/.test(address))
      return notify("请输入 IP 地址或主机名", true)
    if (!Number.isInteger(entry.port) || entry.port < 1 || entry.port > 65535) {
      return notify("端口须在 1 至 65535 之间", true)
    }
    entry.address = address
  }
  const index = rows.value.findIndex((row) => row.id === entry.id)
  if (index === -1) {
    entry.id = crypto.randomUUID()
    rows.value.push(entry)
  } else {
    rows.value.splice(index, 1, entry)
  }
  checkId += 1
  checking.value = false
  selectedId.value = entry.id
  editor.value = null
  notify("")
}

function move(offset) {
  const from = selectedIndex.value
  const to = from + offset
  if (from < 0 || to < 0 || to >= rows.value.length) return
  const [row] = rows.value.splice(from, 1)
  rows.value.splice(to, 0, row)
}

function remove() {
  const index = selectedIndex.value
  if (index < 0) return
  if (
    !isRules.value &&
    (config.value.defaultAction === selectedId.value ||
      config.value.rules.some((row) => row.action === selectedId.value))
  ) {
    return notify("请先修改引用此代理的分流规则", true)
  }
  if (editor.value?.id === selectedId.value) editor.value = null
  rows.value.splice(index, 1)
  checkId += 1
  checking.value = false
  selectedId.value =
    rows.value[Math.min(index, rows.value.length - 1)]?.id || ""
  notify("")
}

async function checkProxy() {
  if (!selected.value || checking.value) return
  const { address, port } = selected.value
  const requestId = ++checkId
  notify("")
  checking.value = true
  try {
    await trafficMonitorApi.checkProxy({ address, port })
    if (requestId === checkId) notify(`${address} 的 TCP ${port} 端口可达`)
  } catch (reason) {
    if (requestId === checkId) notify(String(reason?.message || reason), true)
  } finally {
    if (requestId === checkId) checking.value = false
  }
}

function save() {
  try {
    // 只保存未生效的编辑内容，供下次打开工具时继续配置。
    localStorage.setItem(storageKey, JSON.stringify(config.value))
    emit("close")
  } catch {
    notify("无法保存配置草稿", true)
  }
}
</script>

<style scoped lang="less">
.traffic-settings {
  color: var(--color-text);
  font:
    12px/1.45 "Segoe UI",
    "Microsoft YaHei UI",
    sans-serif;

  button,
  input,
  select {
    border: 1px solid var(--color-line-strong);
    border-radius: 2px;
    background: var(--color-panel);
    color: inherit;
    font: inherit;
  }

  button {
    min-width: 65px;
    min-height: 24px;
    padding: 1px 8px;
    background: var(--color-panel-soft);
    cursor: pointer;

    &:hover:not(:disabled),
    &:focus-visible {
      border-color: var(--color-primary);
      background: var(--color-primary-soft);
    }

    &:disabled {
      opacity: 0.45;
      cursor: default;
    }
  }

  input[type="checkbox"] {
    accent-color: var(--color-primary-solid);
  }

  .settings-workspace {
    display: flex;
    gap: 10px;

    .settings-table-scroll {
      height: 208px;
      min-width: 0;
      flex: 1;
      overflow: auto;
      border: 1px solid var(--color-line-strong);
      background: var(--color-panel);

      .settings-table {
        width: 100%;
        border-collapse: separate;
        border-spacing: 0;

        th,
        td {
          height: 25px;
          padding: 2px 7px;
          border-right: 1px solid var(--color-line);
          border-bottom: 1px solid var(--color-line);
          text-align: left;
          overflow-wrap: anywhere;
        }

        th {
          position: sticky;
          top: 0;
          background: var(--color-panel-soft);
          white-space: nowrap;
        }

        .selected td {
          background: var(--color-primary-soft);
        }
        .selected td:first-child {
          box-shadow: inset 2px 0 var(--color-primary);
        }
        .default-rule {
          color: var(--color-text-muted);
        }
        .empty-settings {
          height: 42px;
          color: var(--color-text-muted);
        }
        label {
          display: flex;
          align-items: center;
          gap: 5px;
        }
        select {
          width: 100%;
          min-height: 23px;
        }

        .table-select {
          min-width: 0;
          min-height: 0;
          padding: 0;
          border-color: transparent;
          background: transparent;
          text-align: left;
          overflow-wrap: anywhere;
        }
      }
    }

    .settings-order {
      display: flex;
      flex-direction: column;
      align-self: center;
      gap: 4px;

      button {
        display: grid;
        min-width: 24px;
        place-items: center;
        padding: 0;
      }
    }
  }

  .settings-actions {
    display: flex;
    flex-wrap: wrap;
    gap: 7px;
  }
  .proxy-actions {
    flex-direction: column;
    align-self: flex-start;
  }
  .rule-actions {
    margin-top: 9px;
  }
  .dialog-actions {
    justify-content: end;
  }

  .settings-editor {
    margin-top: 10px;
    padding: 8px;
    border: 1px solid var(--color-line);
    background: var(--color-panel-soft);

    .editor-fields {
      display: grid;
      grid-template-columns: repeat(auto-fit, minmax(175px, 1fr));
      gap: 6px;

      label {
        display: grid;
        gap: 2px;
      }
      input,
      select {
        width: 100%;
        height: 25px;
        padding: 1px 5px;
      }
    }

    .editor-actions {
      justify-content: end;
      margin-top: 7px;
    }
  }

  .settings-note {
    margin: 8px 0 0;
    color: var(--color-text-muted);
  }
  .settings-feedback {
    margin: 8px 0 0;
    color: var(--color-success);
    overflow-wrap: anywhere;

    &.is-error {
      color: var(--color-danger);
    }
  }
}
</style>
