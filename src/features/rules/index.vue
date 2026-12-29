<template>
  <section class="rules-view">
    <header class="rules-view-head">
      <div class="rules-view-title">
        <span class="rules-view-heading">规则管理</span>
        <span class="rules-view-count">{{ scopedPrompts.length }} 条</span>
      </div>

      <div class="rules-view-actions">
        <div
          v-if="visibleCliTargets.length"
          class="rules-import-wrap"
          @click.stop
        >
          <button
            class="rules-btn"
            type="button"
            :disabled="pending"
            title="从 CLI 全局 Prompt 文件导入"
            @click="showImportMenu = !showImportMenu"
          >
            <Download :size="15" />
            <span class="rules-btn-label">导入全局</span>
          </button>
          <div v-if="showImportMenu" class="rules-import-menu">
            <button
              v-for="cli in visibleCliTargets"
              :key="cli.id"
              class="rules-import-menu-item"
              type="button"
              @click="openImportDialog(cli.id)"
            >
              <AiIcon
                v-if="cli.icon"
                class="rules-import-menu-icon"
                :name="cli.icon"
                alt=""
              />
              <span class="rules-import-menu-label">{{ cli.name }}</span>
            </button>
          </div>
        </div>
        <button
          class="rules-btn is-primary"
          type="button"
          :disabled="pending"
          title="新建通用 Prompt 规则"
          @click="openCreatePrompt"
        >
          <Plus :size="15" />
          <span class="rules-btn-label">新建规则</span>
        </button>
      </div>
    </header>

    <section class="rules-list-shell">
      <div class="rules-list-bar">
        <span class="rules-list-bar-title">
          {{ isCommonTab ? "通用规则" : `${activeCliName} 规则` }}
        </span>
        <span class="rules-list-bar-count">
          共 {{ scopedPrompts.length }} 条规则
        </span>
        <ThemeSlot
          name="page.accent"
          :context="{ viewId: 'rules', align: 'end' }"
        />
      </div>

      <div v-if="scopedPrompts.length" class="rules-list">
        <article
          v-for="prompt in scopedPrompts"
          :key="prompt.id"
          class="rule-row"
          :class="{
            'is-selected': drawerPrompt?.id === prompt.id,
            'is-active': isPromptEnabledInCurrentScope(prompt),
            'is-modified': isPromptModifiedInCurrentScope(prompt)
          }"
          role="button"
          tabindex="0"
          @click="openDrawer(prompt.id)"
          @keydown.enter.prevent="openDrawer(prompt.id)"
        >
          <div class="rule-row-main">
            <div class="rule-row-title-line">
              <span
                class="rule-row-dot"
                :class="{
                  'is-modified': isPromptModifiedInCurrentScope(prompt),
                  'is-active':
                    isPromptEnabledInCurrentScope(prompt) &&
                    !isPromptModifiedInCurrentScope(prompt)
                }"
                aria-hidden="true"
              />
              <span class="rule-row-title" :title="prompt.name">
                {{ prompt.name }}
              </span>
              <span
                v-if="!isCommonTab && isPromptModifiedInCurrentScope(prompt)"
                class="rule-row-badge is-warning"
              >
                有外部差异
              </span>
              <span
                v-else-if="!isCommonTab && isPromptEnabledOnRuntime(prompt)"
                class="rule-row-badge is-success"
              >
                已启用
              </span>
            </div>
            <p class="rule-row-desc">
              {{ prompt.description || "未填写描述" }}
            </p>
            <div class="rule-row-meta">
              <span>{{ contentLineCount(prompt.content) }} 行</span>
              <span>·</span>
              <span>更新于 {{ formatShortTime(prompt.updatedAt) }}</span>
            </div>
          </div>

          <div class="rule-row-actions" @click.stop>
            <div v-if="isCommonTab" class="rule-row-targets">
              <button
                v-for="cli in visibleCliTargets"
                :key="cli.id"
                class="rule-target-btn"
                :class="{
                  'is-active': isPromptEnabledOnRuntime(prompt, cli.id),
                  'is-modified': isPromptModifiedOnRuntime(prompt, cli.id)
                }"
                type="button"
                :title="promptTargetTitle(prompt, cli)"
                :disabled="pending"
                @click="togglePromptTarget({ prompt, cli: cli.id })"
              >
                <AiIcon
                  v-if="cli.icon"
                  class="rule-target-icon"
                  :name="cli.icon"
                  :alt="`${cli.name} 图标`"
                />
                <span v-else>{{ cli.name.slice(0, 1) }}</span>
              </button>
            </div>

            <button
              v-if="showPromptCompareButton(prompt)"
              class="rule-row-action-btn is-warning"
              type="button"
              :disabled="pending"
              @click="openCompareDialog({ prompt, cli: activeRuntimeCli })"
            >
              <span class="rules-btn-label">对比差异</span>
            </button>

            <button
              v-if="!isCommonTab"
              class="rule-row-action-btn"
              :class="{ 'is-active': isPromptEnabledOnRuntime(prompt) }"
              type="button"
              :disabled="pending || !activeRuntimeCli"
              @click="togglePrompt(prompt)"
            >
              <span class="rules-btn-label">
                {{
                  isPromptEnabledOnRuntime(prompt) ? "取消启用" : "启用并同步"
                }}
              </span>
            </button>

            <button
              class="rule-row-icon-btn"
              type="button"
              title="查看详情"
              aria-label="查看详情"
              :disabled="pending"
              @click="openDrawer(prompt.id)"
            >
              <Eye :size="15" />
            </button>

            <button
              class="rule-row-icon-btn"
              type="button"
              title="编辑 Prompt"
              aria-label="编辑 Prompt"
              :disabled="pending"
              @click="openEditPrompt(prompt)"
            >
              <Pencil :size="15" />
            </button>

            <div
              v-if="confirmingDeleteId === prompt.id"
              class="rule-row-delete-confirm"
            >
              <button
                class="rule-row-confirm-btn"
                type="button"
                @click="confirmingDeleteId = ''"
              >
                <span class="rules-btn-label">取消</span>
              </button>
              <button
                class="rule-row-confirm-btn is-danger"
                type="button"
                :disabled="pending"
                @click="deletePrompt(prompt)"
              >
                <span class="rules-btn-label">确认删除</span>
              </button>
            </div>
            <button
              v-else
              class="rule-row-icon-btn is-danger"
              type="button"
              :title="
                isPromptActive(prompt) ? '请先取消启用后再删除' : '删除 Prompt'
              "
              aria-label="删除 Prompt"
              :disabled="pending || isPromptActive(prompt)"
              @click="confirmingDeleteId = prompt.id"
            >
              <Trash2 :size="15" />
            </button>
          </div>
        </article>
      </div>

      <div v-else class="rules-list-empty">
        <ThemeSlot name="empty.rules" />
        <p class="rules-list-empty-title">{{ emptyText }}</p>
        <div class="rules-list-empty-actions">
          <button
            class="rules-btn is-primary"
            type="button"
            :disabled="pending || !activeCli"
            @click="openCreatePrompt"
          >
            <Plus :size="15" />
            <span class="rules-btn-label">新建规则</span>
          </button>
        </div>
      </div>
    </section>

    <RuleInspector
      :prompt="drawerPrompt"
      :is-common-tab="isCommonTab"
      :active-runtime-cli="activeRuntimeCli"
      :has-runtime-cli="Boolean(activeRuntimeCli)"
      :scope-name="drawerPrompt ? promptScopeName(drawerPrompt.cli) : ''"
      :is-enabled="
        drawerPrompt ? isPromptEnabledInCurrentScope(drawerPrompt) : false
      "
      :is-modified="
        drawerPrompt ? isPromptModifiedInCurrentScope(drawerPrompt) : false
      "
      :is-active-anywhere="drawerPrompt ? isPromptActive(drawerPrompt) : false"
      :show-compare="
        drawerPrompt ? showPromptCompareButton(drawerPrompt) : false
      "
      :runtime-path="runtimePath"
      :runtime-path-text="inspectorRuntimePathText"
      :runtime-status-text="inspectorRuntimeStatusText"
      :cli-targets="visibleCliTargets"
      :is-enabled-on-cli="
        (cliId) =>
          drawerPrompt ? isPromptEnabledOnRuntime(drawerPrompt, cliId) : false
      "
      :is-modified-on-cli="
        (cliId) =>
          drawerPrompt ? isPromptModifiedOnRuntime(drawerPrompt, cliId) : false
      "
      :target-title="
        (cli) =>
          drawerPrompt ? promptTargetTitle(drawerPrompt, cli) : cli.name
      "
      :pending="pending"
      @close="closeDrawer"
      @toggle="togglePrompt"
      @toggle-target="togglePromptTarget"
      @compare="openCompareDialog"
      @edit="openEditPrompt"
      @delete="deletePrompt"
      @open-path="emit('open-path', $event)"
    />

    <BaseModal
      v-if="showEditor"
      :title="draft.id ? '编辑 Prompt' : '新增 Prompt'"
      :description="editorDescription"
      @close="closeEditor"
    >
      <form
        class="rules-editor-form"
        @submit.prevent="submitPrompt"
        @keydown="handleEditorKeydown"
      >
        <div class="rules-form-grid">
          <label class="rules-field">
            <span class="rules-field-label">所属范围</span>
            <select
              v-model="draft.cli"
              class="rules-field-control"
              :disabled="Boolean(draft.id)"
            >
              <option
                v-for="cli in promptScopeOptions"
                :key="cli.id"
                :value="cli.id"
              >
                {{ cli.name }}
              </option>
            </select>
          </label>
          <label class="rules-field">
            <span class="rules-field-label">规则名称</span>
            <input
              ref="editorNameInputRef"
              v-model.trim="draft.name"
              class="rules-field-control"
              type="text"
              placeholder="例如：代码审查规范"
            />
          </label>
          <label class="rules-field is-wide">
            <span class="rules-field-label">描述</span>
            <input
              v-model.trim="draft.description"
              class="rules-field-control"
              type="text"
              placeholder="简短说明该规则的适用场景（可选）"
            />
          </label>
          <label class="rules-field is-wide">
            <span class="rules-field-label-row">
              <span class="rules-field-label">Prompt 内容</span>
              <span class="rules-field-stat">
                {{ draftLineCount }} 行 · {{ draft.content.length }} 字符 ·
                Ctrl+S 保存
              </span>
            </span>
            <textarea
              v-model="draft.content"
              class="rules-field-textarea"
              rows="16"
              placeholder="输入 Markdown 或纯文本 Prompt 内容…"
              @keydown.tab.prevent="insertTextareaTab"
            ></textarea>
          </label>
        </div>

        <footer class="rules-modal-footer">
          <button class="rules-btn" type="button" @click="closeEditor">
            <span class="rules-btn-label">取消</span>
          </button>
          <button
            class="rules-btn is-primary"
            type="submit"
            :disabled="pending || !draft.name.trim()"
          >
            <span class="rules-btn-label">保存规则</span>
          </button>
        </footer>
      </form>
    </BaseModal>

    <BaseModal
      v-if="showImport"
      title="导入全局 Prompt"
      :description="`读取 ${activeCliName} 当前全局文件，并保存为 Monkey Thief Prompt 资产。导入后不会自动启用。`"
      @close="showImport = false"
    >
      <form class="rules-editor-form" @submit.prevent="submitImport">
        <div class="rules-form-grid">
          <label class="rules-field is-wide">
            <span class="rules-field-label">规则名称</span>
            <input
              v-model.trim="importDraft.name"
              class="rules-field-control"
              type="text"
              placeholder="输入导入后的规则名称"
            />
          </label>
          <label class="rules-field is-wide">
            <span class="rules-field-label">描述</span>
            <input
              v-model.trim="importDraft.description"
              class="rules-field-control"
              type="text"
              placeholder="补充规则用途说明（可选）"
            />
          </label>
        </div>

        <footer class="rules-modal-footer">
          <button class="rules-btn" type="button" @click="showImport = false">
            <span class="rules-btn-label">取消</span>
          </button>
          <button
            class="rules-btn is-primary"
            type="submit"
            :disabled="pending || !importDraft.name.trim()"
          >
            <span class="rules-btn-label">导入规则</span>
          </button>
        </footer>
      </form>
    </BaseModal>

    <BaseModal
      v-if="showDiff"
      class="rules-diff-modal"
      title="Prompt 差异对比"
      :description="diffDescription"
      @close="closeDiffDialog"
    >
      <div class="rules-diff-legend">
        <span>左侧：管理器版本</span>
        <span>右侧：当前全局文件版本</span>
      </div>
      <div ref="diffEditorRef" class="rules-diff-editor"></div>
      <footer class="rules-diff-footer">
        <button class="rules-btn" type="button" @click="closeDiffDialog">
          <span class="rules-btn-label">取消</span>
        </button>
        <button
          class="rules-btn"
          type="button"
          :disabled="pending || !canResolveDiff"
          @click="resolveDiff('runtime')"
        >
          <span class="rules-btn-label">
            {{
              diffMode === "import"
                ? "使用全局版本覆盖管理器"
                : "保留全局版本并导入管理器"
            }}
          </span>
        </button>
        <button
          class="rules-btn is-primary"
          type="button"
          :disabled="pending || !canResolveDiff"
          @click="resolveDiff('manager')"
        >
          <span class="rules-btn-label">
            {{
              diffMode === "import"
                ? "保留管理器版本"
                : "保留管理器版本并覆盖全局"
            }}
          </span>
        </button>
      </footer>
    </BaseModal>
  </section>
</template>

<script setup>
import ThemeSlot from "@/components/ThemeSlot.vue"
import { getThemeBaseMode } from "@/themes"
import {
  computed,
  nextTick,
  onBeforeUnmount,
  onMounted,
  reactive,
  ref,
  watch
} from "vue"
import * as monaco from "monaco-editor/esm/vs/editor/editor.api"
import {
  Download,
  Eye,
  FolderOpen,
  GitCompareArrows,
  Pencil,
  Plus,
  Trash2
} from "lucide-vue-next"
import AiIcon from "@/components/AiIcon.vue"
import BaseModal from "@/components/BaseModal.vue"
import { ruleApi } from "@/api"
import { useGlobalLoading } from "@/utils/global-loading"
import { createMessage } from "@/utils/message"
import { getFontSize } from "@/utils/typography"
import RuleInspector from "./components/RuleInspector.vue"

const props = defineProps({
  cliTargets: {
    type: Array,
    required: true
  },
  pending: {
    type: Boolean,
    required: true
  },
  rules: {
    type: Object,
    required: true
  }
})

const emit = defineEmits([
  "delete-rule",
  "enable-rule",
  "import-rule",
  "open-path",
  "resolve-import-conflict",
  "resolve-drift",
  "save-rule",
  "toggle-rule"
])

const { withGlobalLoading } = useGlobalLoading()
const COMMON_PROMPT_CLI = "common"
const commonPromptTab = { id: COMMON_PROMPT_CLI, name: "通用" }

const activeCli = ref(COMMON_PROMPT_CLI)
const showImportMenu = ref(false)
const importTargetCli = ref("")
const drawerPromptId = ref("")
const confirmingDeleteId = ref("")
const showEditor = ref(false)
const showImport = ref(false)
const showDiff = ref(false)
const diffEditorRef = ref(null)
const diffRuntimePath = ref("")
const diffMode = ref("")
const diffPrompt = ref(null)
const diffTargetCli = ref("")
const diffRuntimeContent = ref("")
const diffSimilarity = ref(0)

const editorNameInputRef = ref(null)

let diffEditor = null

const draft = reactive({
  id: "",
  cli: "",
  name: "",
  description: "",
  content: ""
})

const importDraft = reactive({
  name: "",
  description: ""
})

const draftLineCount = computed(() => contentLineCount(draft.content))

const diffDescription = computed(() => {
  if (diffMode.value === "import") {
    return `全局 Prompt 与「${diffPrompt.value?.name || "未知 Prompt"}」相似度 ${Math.round(diffSimilarity.value * 100)}%，请选择保存到管理器的版本。`
  }
  return diffRuntimePath.value || "当前没有全局 Runtime 文件"
})

const canResolveDiff = computed(() => {
  if (diffMode.value === "import") return Boolean(diffPrompt.value)
  return Boolean(diffTargetCli.value)
})

const supportedCliIds = computed(
  () => new Set((props.rules.supportedClis || []).map((item) => item.id))
)

const visibleCliTargets = computed(() => {
  const installedTargets = props.cliTargets.filter((item) =>
    supportedCliIds.value.has(item.id)
  )
  return installedTargets.length
    ? installedTargets
    : props.rules.supportedClis || []
})

const ruleTabs = computed(() => [...visibleCliTargets.value, commonPromptTab])

const promptScopeOptions = computed(() => [
  ...visibleCliTargets.value,
  commonPromptTab
])

const cliNameMap = computed(() =>
  Object.fromEntries(
    promptScopeOptions.value.map((item) => [item.id, item.name])
  )
)

const isCommonTab = computed(() => activeCli.value === COMMON_PROMPT_CLI)

const activeRuntimeCli = computed(() =>
  isCommonTab.value ? "" : activeCli.value
)

const activeCliName = computed(
  () => cliNameMap.value[activeCli.value] || activeCli.value || "Prompt"
)

const runtimeTitle = computed(() =>
  isCommonTab.value ? "通用规则说明" : `${activeCliName.value} 全局文件`
)

const runtimeState = computed(
  () => props.rules.runtimeState?.[activeRuntimeCli.value] || {}
)

const runtimePath = computed(() => runtimeState.value.runtimePath || "")

const runtimeStatus = computed(() => runtimeState.value.status || "NO_ACTIVE")

const isModifiedExternally = computed(
  () => runtimeStatus.value === "MODIFIED_EXTERNALLY"
)

const runtimePathText = computed(() => {
  if (isCommonTab.value) {
    return "点击规则右侧 CLI 图标，可将通用 Prompt 直接挂载或取消到对应 CLI。"
  }
  return runtimePath.value || "尚未发现全局 Prompt 文件路径"
})

const runtimeStatusText = computed(() => {
  const statusMap = {
    SYNCED: "已同步",
    MODIFIED_EXTERNALLY: "已被外部修改",
    DIRTY_MANAGER: "待同步到全局",
    CONFLICT: "版本冲突",
    NO_ACTIVE: "未启用规则"
  }
  return statusMap[runtimeStatus.value] || runtimeStatus.value
})

const editorDescription = computed(
  () =>
    `当前配置到 ${cliNameMap.value[draft.cli] || draft.cli || activeCliName.value}`
)

const emptyText = computed(() =>
  isCommonTab.value
    ? "当前还没有通用规则，先新建一个可挂载到多 CLI 的 Prompt。"
    : "当前 CLI 还没有规则，可新建或直接导入全局 Prompt。"
)

const scopedPrompts = computed(() =>
  (props.rules.prompts || []).filter((item) => item.cli === activeCli.value)
)

const activePromptId = computed(
  () => props.rules.profiles?.[activeRuntimeCli.value]?.activePromptId || ""
)

const activePromptInScope = computed(
  () =>
    scopedPrompts.value.find((item) => item.id === activePromptId.value) || null
)

const drawerPrompt = computed(() => {
  if (!drawerPromptId.value) return null
  return (
    scopedPrompts.value.find((item) => item.id === drawerPromptId.value) || null
  )
})

const inspectorRuntimePathText = computed(() => {
  if (isCommonTab.value) {
    return "通用 Prompt 通过 CLI 挂载芯片同步到各 CLI 的全局 Prompt 文件。"
  }
  return runtimePath.value || "未找到全局文件路径"
})

const inspectorRuntimeStatusText = computed(() => {
  if (!isCommonTab.value || !drawerPrompt.value) {
    return runtimeStatusText.value
  }
  const enabledTargets = visibleCliTargets.value.filter((cli) =>
    isPromptEnabledOnRuntime(drawerPrompt.value, cli.id)
  )
  const modifiedTargets = enabledTargets.filter((cli) =>
    isPromptModifiedOnRuntime(drawerPrompt.value, cli.id)
  )
  if (modifiedTargets.length) {
    return `${modifiedTargets.map((cli) => cli.name).join("、")} 与全局文件有差异`
  }
  if (enabledTargets.length) {
    return `已挂载到 ${enabledTargets.map((cli) => cli.name).join("、")}`
  }
  return "未挂载到任何 CLI"
})

function contentLineCount(text) {
  if (!text) return 0
  return String(text).split(/\r?\n/).length
}

function promptCountByCli(cliId) {
  return (props.rules.prompts || []).filter((item) => item.cli === cliId).length
}

function selectCli(cli) {
  activeCli.value = cli
  drawerPromptId.value = ""
  confirmingDeleteId.value = ""
}

function openDrawer(promptId) {
  confirmingDeleteId.value = ""
  drawerPromptId.value = promptId
}

function closeDrawer() {
  drawerPromptId.value = ""
}

function ensureActiveCli() {
  // 规则页统一使用通用 Prompt，通过右侧 CLI 图标直接挂载
  activeCli.value = COMMON_PROMPT_CLI
}

function hasDuplicatePromptName(name, cli, promptId = "") {
  const normalizedName = String(name || "")
    .trim()
    .toLowerCase()
  return (props.rules.prompts || []).some(
    (item) =>
      item.cli === cli &&
      item.id !== promptId &&
      item.name.trim().toLowerCase() === normalizedName
  )
}

function targetActivePromptId(cli) {
  return props.rules.profiles?.[cli]?.activePromptId || ""
}

function targetRuntimeState(cli) {
  return props.rules.runtimeState?.[cli] || {}
}

function isPromptEnabledOnRuntime(prompt, cli = activeRuntimeCli.value) {
  return prompt.id === targetActivePromptId(cli)
}

function isPromptModifiedOnRuntime(prompt, cli = activeRuntimeCli.value) {
  return (
    isPromptEnabledOnRuntime(prompt, cli) &&
    ["MODIFIED_EXTERNALLY", "DIRTY_MANAGER", "CONFLICT"].includes(
      targetRuntimeState(cli).status
    )
  )
}

function isPromptEnabledInCurrentScope(prompt) {
  if (!isCommonTab.value) return isPromptEnabledOnRuntime(prompt)
  return visibleCliTargets.value.some((cli) =>
    isPromptEnabledOnRuntime(prompt, cli.id)
  )
}

function isPromptModifiedInCurrentScope(prompt) {
  if (!isCommonTab.value) {
    return isModifiedExternally.value && isPromptEnabledOnRuntime(prompt)
  }
  return visibleCliTargets.value.some((cli) =>
    isPromptModifiedOnRuntime(prompt, cli.id)
  )
}

function isPromptActive(prompt) {
  return Object.values(props.rules.profiles || {}).some(
    (profile) => profile?.activePromptId === prompt.id
  )
}

function promptTargetTitle(prompt, cli) {
  const active = isPromptEnabledOnRuntime(prompt, cli.id)
  const modified = isPromptModifiedOnRuntime(prompt, cli.id)
  if (active && modified) return `${cli.name}：已挂载，和全局 Prompt 有差异`
  if (active) return `${cli.name}：已挂载，点击取消`
  return `${cli.name}：点击挂载并同步`
}

function promptScopeName(cli) {
  return cliNameMap.value[cli] || cli
}

function showPromptCompareButton(prompt) {
  return (
    !isCommonTab.value &&
    isModifiedExternally.value &&
    isPromptEnabledOnRuntime(prompt)
  )
}

function openCreatePrompt() {
  draft.id = ""
  draft.cli = activeCli.value
  draft.name = ""
  draft.description = ""
  draft.content = ""
  showEditor.value = true
  nextTick(() => {
    editorNameInputRef.value?.focus()
  })
}

function openEditPrompt(prompt) {
  draft.id = prompt.id
  draft.cli = prompt.cli
  draft.name = prompt.name
  draft.description = prompt.description || ""
  draft.content = prompt.content || ""
  showEditor.value = true
  nextTick(() => {
    editorNameInputRef.value?.focus()
  })
}

function closeEditor() {
  showEditor.value = false
}

function insertTextareaTab(event) {
  const el = event.target
  const start = el.selectionStart
  const end = el.selectionEnd
  draft.content =
    draft.content.slice(0, start) + "  " + draft.content.slice(end)
  nextTick(() => {
    el.selectionStart = el.selectionEnd = start + 2
  })
}

function handleEditorKeydown(event) {
  if (
    (event.ctrlKey || event.metaKey) &&
    (event.key.toLowerCase() === "s" || event.key === "Enter")
  ) {
    event.preventDefault()
    if (!props.pending && draft.name.trim()) {
      submitPrompt()
    }
  }
}

function submitPrompt() {
  if (!draft.name.trim()) {
    createMessage.error("请输入规则名称")
    return
  }
  if (hasDuplicatePromptName(draft.name, draft.cli, draft.id)) {
    createMessage.error("当前范围已存在同名规则")
    return
  }
  emit("save-rule", {
    id: draft.id || undefined,
    cli: draft.cli,
    name: draft.name,
    description: draft.description,
    content: draft.content
  })
  showEditor.value = false
}

function deletePrompt(prompt) {
  if (!prompt || isPromptActive(prompt)) return
  confirmingDeleteId.value = ""
  emit("delete-rule", prompt.id)
  if (drawerPromptId.value === prompt.id) {
    closeDrawer()
  }
}

function togglePrompt(prompt) {
  if (isPromptEnabledOnRuntime(prompt)) {
    emit("toggle-rule", {
      cli: activeRuntimeCli.value,
      ruleId: prompt.id,
      enabled: false
    })
    return
  }
  emit("enable-rule", {
    cli: activeRuntimeCli.value,
    ruleId: prompt.id
  })
}

function togglePromptTarget({ prompt, cli }) {
  if (isPromptEnabledOnRuntime(prompt, cli)) {
    emit("toggle-rule", {
      cli,
      ruleId: prompt.id,
      enabled: false
    })
    return
  }
  emit("enable-rule", {
    cli,
    ruleId: prompt.id
  })
}

async function openImportDialog(targetCli) {
  showImportMenu.value = false
  const cli = typeof targetCli === "string" && targetCli ? targetCli : ""
  if (!cli) return
  importTargetCli.value = cli
  await withGlobalLoading(async () => {
    try {
      const result = await ruleApi.previewImportGlobalRule({ cli })
      if (result.status === "SAME_CONTENT") {
        createMessage.warning(
          `当前全局 Prompt 已存在于「${result.prompt.name}」，无需重复导入`
        )
        return
      }
      if (result.status === "DIFF") {
        openImportDiffDialog(result)
        return
      }
      importDraft.name = `${cliNameMap.value[cli] || cli} Global Prompt`
      importDraft.description = ""
      showImport.value = true
    } catch (error) {
      createMessage.error(error.message || String(error))
    }
  })
}

function submitImport() {
  const cli = importTargetCli.value || visibleCliTargets.value[0]?.id || ""
  if (!cli) return
  if (!importDraft.name.trim()) {
    createMessage.error("请输入规则名称")
    return
  }
  if (hasDuplicatePromptName(importDraft.name, cli)) {
    createMessage.error("当前 CLI 已存在同名规则")
    return
  }
  emit("import-rule", {
    cli,
    name: importDraft.name,
    description: importDraft.description
  })
  showImport.value = false
}

async function openCompareDialog({ prompt, cli }) {
  const targetCli = cli || activeRuntimeCli.value
  if (!prompt || !targetCli) return
  await withGlobalLoading(async () => {
    try {
      const result = await ruleApi.compareRule({
        cli: targetCli,
        ruleId: prompt.id
      })
      diffMode.value = "drift"
      diffPrompt.value = prompt
      diffTargetCli.value = targetCli
      diffRuntimeContent.value = ""
      diffSimilarity.value = 0
      showDiff.value = true
      diffRuntimePath.value = result.runtimePath || ""
      await nextTick()
      renderDiff(result.managerContent || "", result.runtimeContent || "")
    } catch (error) {
      createMessage.error(error.message || String(error))
    }
  })
}

async function openImportDiffDialog(result) {
  diffMode.value = "import"
  diffPrompt.value = result.prompt
  diffTargetCli.value =
    importTargetCli.value || visibleCliTargets.value[0]?.id || ""
  diffRuntimeContent.value = result.runtimeContent || ""
  diffRuntimePath.value = result.runtimePath || ""
  diffSimilarity.value = result.similarity || 0
  showDiff.value = true
  await nextTick()
  renderDiff(result.managerContent || "", result.runtimeContent || "")
}

function closeDiffDialog() {
  showDiff.value = false
  diffMode.value = ""
  diffPrompt.value = null
  diffTargetCli.value = ""
  diffRuntimeContent.value = ""
  diffSimilarity.value = 0
  if (diffEditor) {
    diffEditor.dispose()
    diffEditor = null
  }
}

function renderDiff(managerContent, runtimeContent) {
  if (!diffEditorRef.value) return
  if (diffEditor) diffEditor.dispose()
  const isDark =
    getThemeBaseMode(document.documentElement.dataset.theme) === "dark"
  diffEditor = monaco.editor.createDiffEditor(diffEditorRef.value, {
    theme: isDark ? "vs-dark" : "vs",
    fontSize: getFontSize(),
    automaticLayout: true,
    minimap: { enabled: false },
    readOnly: true,
    renderSideBySide: true,
    scrollBeyondLastLine: false
  })
  diffEditor.setModel({
    original: monaco.editor.createModel(managerContent, "markdown"),
    modified: monaco.editor.createModel(runtimeContent, "markdown")
  })
}

function resolveDiff(source) {
  if (diffMode.value === "import") {
    emit("resolve-import-conflict", {
      ruleId: diffPrompt.value.id,
      source,
      runtimeContent: diffRuntimeContent.value
    })
    closeDiffDialog()
    return
  }
  emit("resolve-drift", {
    cli: diffTargetCli.value || activeRuntimeCli.value,
    source
  })
  closeDiffDialog()
}

function formatShortTime(value) {
  const date = new Date(value || Date.now())
  if (Number.isNaN(date.getTime())) return "—"
  return new Intl.DateTimeFormat("zh-CN", {
    month: "2-digit",
    day: "2-digit",
    hour: "2-digit",
    minute: "2-digit"
  }).format(date)
}

function handleKeydown(event) {
  const tag = event.target?.tagName
  const isEditing =
    tag === "INPUT" ||
    tag === "TEXTAREA" ||
    tag === "SELECT" ||
    event.target?.isContentEditable

  if (event.key === "Escape") {
    if (showDiff.value) {
      closeDiffDialog()
      return
    }
    if (showEditor.value) {
      closeEditor()
      return
    }
    if (showImport.value) {
      showImport.value = false
      return
    }
    if (drawerPromptId.value) {
      closeDrawer()
      return
    }
    if (confirmingDeleteId.value) {
      confirmingDeleteId.value = ""
    }
    return
  }

  if (showEditor.value || showImport.value || showDiff.value) return

  // 抽屉打开时允许用方向键在当前列表中快速切换规则
  if (
    !isEditing &&
    drawerPromptId.value &&
    (event.key === "ArrowDown" || event.key === "ArrowUp")
  ) {
    const list = scopedPrompts.value
    if (!list.length) return
    event.preventDefault()
    const delta = event.key === "ArrowDown" ? 1 : -1
    const idx = list.findIndex((item) => item.id === drawerPromptId.value)
    if (idx < 0) return
    const nextIdx = Math.min(Math.max(idx + delta, 0), list.length - 1)
    drawerPromptId.value = list[nextIdx].id
  }
}

watch(
  () => [visibleCliTargets.value, props.rules],
  () => {
    ensureActiveCli()
    if (
      drawerPromptId.value &&
      !scopedPrompts.value.some((item) => item.id === drawerPromptId.value)
    ) {
      drawerPromptId.value = ""
    }
  },
  { deep: true, immediate: true }
)

function closeImportMenu() {
  showImportMenu.value = false
}

onMounted(() => {
  window.addEventListener("keydown", handleKeydown)
  window.addEventListener("click", closeImportMenu)
})

onBeforeUnmount(() => {
  window.removeEventListener("keydown", handleKeydown)
  window.removeEventListener("click", closeImportMenu)
  if (diffEditor) diffEditor.dispose()
})
</script>

<style scoped lang="less">
.rules-view {
  display: flex;
  height: 100%;
  min-height: 0;
  flex-direction: column;
  gap: 12px;
  overflow: hidden;

  // 图标与计数徽标按盒子几何居中，而文字按行盒居中时墨迹整体偏上（拉丁字体与中文字体偏移量还不一致）。
  // 用 text-box 把文字行盒裁到「大写字高 ~ 基线」后再参与 flex 居中，图标、文字、徽标才会真正同轴；
  // 不支持 text-box 的旧内核会自动退回普通行盒居中，不影响布局。
  .rules-btn-label,
  .rules-view-tab-label,
  .rules-view-tab-badge-count {
    text-box: trim-both cap alphabetic;
  }

  .rules-view-head {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding-bottom: 10px;
    border-bottom: 1px solid var(--color-line);

    .rules-view-title {
      display: flex;
      min-width: 0;
      align-items: center;
      gap: 14px;

      .rules-view-heading {
        margin: 0;
        color: var(--color-text);
        font-size: var(--font-size-xl);
        line-height: 1.2;
        white-space: nowrap;
      }

      .rules-view-tabs {
        display: inline-flex;
        align-items: center;
        gap: 4px;
        padding: 3px;
        border: 1px solid var(--color-line);
        border-radius: 8px;
        background: var(--color-panel-soft);

        .rules-view-tab {
          display: inline-flex;
          align-items: center;
          gap: 6px;
          height: 34px;
          padding: 0 12px;
          border: 1px solid transparent;
          border-radius: 6px;
          background: transparent;
          color: var(--color-text-muted);
          cursor: pointer;
          font-size: var(--font-size-base);
          white-space: nowrap;
          transition:
            background-color 0.15s ease,
            color 0.15s ease,
            border-color 0.15s ease;

          &:hover {
            color: var(--color-text);
          }

          &.is-active {
            border-color: var(--color-line);
            background: var(--color-panel);
            color: var(--color-primary);
            box-shadow: 0 1px 2px rgba(15, 23, 42, 0.05);

            .rules-view-tab-badge {
              background: var(--color-primary-soft);
              color: var(--color-primary);
            }
          }

          .rules-view-tab-icon {
            width: 16px;
            height: 16px;
            flex: none;
          }

          .rules-view-tab-badge {
            display: inline-flex;
            box-sizing: border-box;
            height: 18px;
            align-items: center;
            justify-content: center;
            padding: 0 6px;
            border-radius: 999px;
            background: var(--color-panel-soft);
            color: var(--color-text-muted);
            font-size: var(--font-size-xs);
            font-variant-numeric: tabular-nums;
            line-height: 1;
          }
        }
      }
    }

    .rules-view-actions {
      display: flex;
      flex: none;
      align-items: center;
      gap: 8px;

      .rules-import-wrap {
        position: relative;

        .rules-import-menu {
          position: absolute;
          top: calc(100% + 6px);
          right: 0;
          z-index: 20;
          display: flex;
          min-width: 140px;
          flex-direction: column;
          padding: 4px;
          border: 1px solid var(--color-line);
          border-radius: 8px;
          background: var(--color-panel);
          box-shadow: var(--shadow-panel);

          .rules-import-menu-item {
            display: flex;
            align-items: center;
            gap: 8px;
            padding: 7px 10px;
            border: 0;
            border-radius: 6px;
            background: transparent;
            color: var(--color-text);
            font: inherit;
            font-size: var(--font-size-sm);
            text-align: left;
            cursor: pointer;

            &:hover {
              background: var(--color-panel-soft);
              color: var(--color-primary);
            }

            .rules-import-menu-icon {
              display: block;
              flex: none;
              width: 14px;
              height: 14px;
              object-fit: contain;
            }

            .rules-import-menu-label {
              white-space: nowrap;
            }
          }
        }
      }
    }
  }

  .rules-view-count {
    display: inline-flex;
    align-items: center;
    padding: 3px 9px;
    border: 1px solid var(--color-line);
    border-radius: 999px;
    background: var(--color-panel-soft);
    color: var(--color-text-muted);
    font-size: var(--font-size-xs);
    line-height: 1;
    white-space: nowrap;
  }

  .rules-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    height: 36px;
    padding: 0 12px;
    border: 1px solid var(--color-line);
    border-radius: 8px;
    background: var(--color-panel);
    color: var(--color-text);
    cursor: pointer;
    font-size: var(--font-size-sm);
    white-space: nowrap;
    transition:
      border-color 0.15s ease,
      background-color 0.15s ease,
      color 0.15s ease;

    &:hover:not(:disabled) {
      border-color: var(--color-primary);
      background: var(--color-primary-soft);
      color: var(--color-primary);
    }

    &.is-primary {
      border-color: var(--color-primary-solid);
      background: var(--color-primary-solid);
      color: #ffffff;

      &:hover:not(:disabled) {
        border-color: var(--color-primary-solid);
        background: var(--color-primary-solid);
        color: #ffffff;
        opacity: 0.92;
      }
    }

    &:disabled {
      cursor: not-allowed;
      opacity: 0.5;
    }
  }

  .rules-runtime-bar {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 10px 14px;
    border: 1px solid var(--color-line);
    border-radius: 10px;
    background: var(--color-panel);

    .rules-runtime-info {
      display: flex;
      min-width: 0;
      flex: 1;
      align-items: center;
      gap: 10px;

      .rules-runtime-label {
        flex: none;
        color: var(--color-text);
        font-size: var(--font-size-sm);
        white-space: nowrap;
      }

      .rules-runtime-path {
        min-width: 0;
        overflow: hidden;
        color: var(--color-text-muted);
        font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
        font-size: var(--font-size-sm);
        text-overflow: ellipsis;
        white-space: nowrap;
      }
    }

    .rules-runtime-right {
      display: flex;
      flex: none;
      align-items: center;
      gap: 8px;

      .rules-runtime-link,
      .rules-runtime-compare {
        display: inline-flex;
        align-items: center;
        gap: 5px;
        height: 30px;
        padding: 0 10px;
        border: 1px solid var(--color-line);
        border-radius: 7px;
        background: var(--color-panel);
        color: var(--color-text-muted);
        cursor: pointer;
        font-size: var(--font-size-sm);
        white-space: nowrap;

        &:hover:not(:disabled) {
          border-color: var(--color-primary);
          color: var(--color-primary);
        }
      }

      .rules-runtime-compare {
        border-color: var(--color-warning-line);
        background: var(--color-warning-soft);
        color: var(--color-warning);

        &:hover:not(:disabled) {
          border-color: var(--color-warning);
          color: var(--color-warning);
        }
      }

      .rules-runtime-status {
        padding: 3px 10px;
        border: 1px solid var(--color-line);
        border-radius: 999px;
        background: var(--color-panel-soft);
        color: var(--color-text-muted);
        font-size: var(--font-size-sm);
        white-space: nowrap;

        &.is-SYNCED {
          border-color: var(--color-success-line);
          background: var(--color-success-soft);
          color: var(--color-success);
        }

        &.is-MODIFIED_EXTERNALLY,
        &.is-DIRTY_MANAGER,
        &.is-CONFLICT {
          border-color: var(--color-warning-line);
          background: var(--color-warning-soft);
          color: var(--color-warning);
        }
      }
    }
  }

  .rules-list-shell {
    display: flex;
    min-width: 0;
    min-height: 0;
    flex: 1;
    flex-direction: column;
    overflow: hidden;
    border: 1px solid var(--color-line);
    border-radius: 10px;
    background: var(--color-panel);

    .rules-list-bar {
      display: flex;
      flex: none;
      align-items: center;
      justify-content: space-between;
      gap: 8px;
      padding: 10px 16px;
      border-bottom: 1px solid var(--color-line);

      .rules-list-bar-title {
        color: var(--color-text);
        font-size: var(--font-size-sm);
      }

      .rules-list-bar-count {
        color: var(--color-text-muted);
        font-size: var(--font-size-sm);
        font-variant-numeric: tabular-nums;
      }
    }

    .rules-list {
      display: flex;
      min-height: 0;
      flex: 1;
      flex-direction: column;
      overflow: auto;

      .rule-row {
        position: relative;
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 16px;
        padding: 14px 16px;
        border-bottom: 1px solid var(--color-line);
        background: var(--color-panel);
        color: var(--color-text);
        cursor: pointer;
        outline: none;
        transition: background-color 0.12s ease;

        &:hover {
          background: var(--color-panel-soft);
        }

        &.is-modified {
          background: color-mix(
            in srgb,
            var(--color-warning-soft) 55%,
            var(--color-panel)
          );
        }

        &.is-selected {
          background: var(--color-primary-soft);

          &::before {
            content: "";
            position: absolute;
            top: 0;
            bottom: 0;
            left: 0;
            width: 3px;
            background: var(--color-primary-solid);
          }
        }

        .rule-row-main {
          display: flex;
          min-width: 0;
          flex: 1;
          flex-direction: column;
          gap: 6px;

          .rule-row-title-line {
            display: flex;
            min-width: 0;
            align-items: center;
            gap: 8px;

            .rule-row-dot {
              width: 8px;
              height: 8px;
              flex: none;
              border-radius: 50%;
              background: var(--color-line-strong);

              &.is-active {
                background: var(--color-success);
              }

              &.is-modified {
                background: var(--color-warning);
              }
            }

            .rule-row-title {
              min-width: 0;
              overflow: hidden;
              color: var(--color-text);
              font-size: var(--font-size-base);
              text-overflow: ellipsis;
              white-space: nowrap;
            }

            .rule-row-badge {
              flex: none;
              padding: 1px 8px;
              border: 1px solid var(--color-line);
              border-radius: 999px;
              background: var(--color-panel);
              color: var(--color-text-muted);
              font-size: var(--font-size-xs);
              white-space: nowrap;

              &.is-success {
                border-color: var(--color-success-line);
                background: var(--color-success-soft);
                color: var(--color-success);
              }

              &.is-warning {
                border-color: var(--color-warning-line);
                background: var(--color-warning-soft);
                color: var(--color-warning);
              }
            }
          }

          .rule-row-desc {
            margin: 0;
            padding-left: 16px;
            overflow: hidden;
            color: var(--color-text-muted);
            font-size: var(--font-size-sm);
            text-overflow: ellipsis;
            white-space: nowrap;
          }

          .rule-row-meta {
            display: flex;
            align-items: center;
            gap: 6px;
            padding-left: 16px;
            color: var(--color-text-soft);
            font-size: var(--font-size-xs);
            font-variant-numeric: tabular-nums;
          }
        }

        .rule-row-actions {
          display: flex;
          flex: none;
          align-items: center;
          gap: 8px;

          .rule-row-targets {
            display: flex;
            align-items: center;
            gap: 6px;
            margin-right: 4px;

            .rule-target-btn {
              display: inline-grid;
              width: 32px;
              height: 32px;
              padding: 0;
              place-items: center;
              border: 1px solid var(--color-line);
              border-radius: 50%;
              background: var(--color-panel);
              color: var(--color-text-muted);
              cursor: pointer;
              font-size: var(--font-size-sm);

              &:hover:not(:disabled) {
                border-color: var(--color-primary);
              }

              &.is-active {
                border-color: var(--color-success-line);
                background: var(--color-success-soft);
                color: var(--color-success);
              }

              &.is-modified {
                border-color: var(--color-warning-line);
                background: var(--color-warning-soft);
                color: var(--color-warning);
              }

              &:disabled {
                cursor: not-allowed;
                opacity: 0.5;
              }

              .rule-target-icon {
                width: 17px;
                height: 17px;
                object-fit: contain;
              }
            }
          }

          .rule-row-action-btn {
            display: inline-flex;
            align-items: center;
            justify-content: center;
            height: 32px;
            padding: 0 12px;
            border: 1px solid var(--color-line);
            border-radius: 7px;
            background: var(--color-panel);
            color: var(--color-text);
            cursor: pointer;
            font-size: var(--font-size-sm);
            white-space: nowrap;
            transition:
              border-color 0.15s ease,
              background-color 0.15s ease,
              color 0.15s ease;

            &:hover:not(:disabled) {
              border-color: var(--color-primary);
              background: var(--color-primary-soft);
              color: var(--color-primary);
            }

            &.is-active {
              color: var(--color-text-muted);
            }

            &.is-warning {
              border-color: var(--color-warning-line);
              background: var(--color-warning-soft);
              color: var(--color-warning);

              &:hover:not(:disabled) {
                border-color: var(--color-warning);
                background: var(--color-warning-soft);
                color: var(--color-warning);
              }
            }

            &:disabled {
              cursor: not-allowed;
              opacity: 0.5;
            }
          }

          .rule-row-icon-btn {
            display: inline-grid;
            width: 32px;
            height: 32px;
            padding: 0;
            place-items: center;
            border: 1px solid var(--color-line);
            border-radius: 7px;
            background: var(--color-panel);
            color: var(--color-text-muted);
            cursor: pointer;

            &:hover:not(:disabled) {
              border-color: var(--color-primary);
              background: var(--color-primary-soft);
              color: var(--color-primary);
            }

            &.is-danger {
              color: var(--color-danger);

              &:hover:not(:disabled) {
                border-color: var(--color-danger);
                background: var(--color-danger-soft);
                color: var(--color-danger);
              }
            }

            &:disabled {
              cursor: not-allowed;
              opacity: 0.45;
            }
          }

          .rule-row-delete-confirm {
            display: inline-flex;
            align-items: center;
            gap: 6px;

            .rule-row-confirm-btn {
              display: inline-flex;
              align-items: center;
              justify-content: center;
              height: 30px;
              padding: 0 10px;
              border: 1px solid var(--color-line);
              border-radius: 6px;
              background: var(--color-panel);
              color: var(--color-text-muted);
              cursor: pointer;
              font-size: var(--font-size-sm);
              white-space: nowrap;

              &.is-danger {
                border-color: var(--color-danger);
                background: var(--color-danger);
                color: #ffffff;
              }
            }
          }
        }
      }
    }

    .rules-list-empty {
      display: flex;
      min-height: 220px;
      flex: 1;
      flex-direction: column;
      align-items: center;
      justify-content: center;
      gap: 12px;
      padding: 24px;
      color: var(--color-text-muted);
      text-align: center;

      .rules-list-empty-title {
        margin: 0;
        font-size: var(--font-size-base);
      }

      .rules-list-empty-actions {
        display: flex;
        align-items: center;
        gap: 8px;
      }
    }
  }

  .rules-editor-form {
    display: flex;
    min-height: 0;
    flex: 1;
    flex-direction: column;
    gap: 16px;
    padding-top: 8px;
    overflow: hidden;

    .rules-form-grid {
      display: flex;
      min-height: 0;
      flex: 1;
      flex-wrap: wrap;
      gap: 14px;
      overflow: auto;
      padding-right: 4px;

      .rules-field {
        display: flex;
        min-width: 0;
        flex: 1 1 calc(50% - 7px);
        flex-direction: column;
        gap: 6px;

        &.is-wide {
          flex-basis: 100%;
        }

        .rules-field-label-row {
          display: flex;
          align-items: center;
          justify-content: space-between;
          gap: 8px;
        }

        .rules-field-label {
          color: var(--color-text-muted);
          font-size: var(--font-size-sm);
        }

        .rules-field-stat {
          color: var(--color-text-soft);
          font-size: var(--font-size-xs);
          font-variant-numeric: tabular-nums;
        }

        .rules-field-control,
        .rules-field-textarea {
          min-width: 0;
          border: 1px solid var(--color-line);
          border-radius: 8px;
          background: var(--color-panel);
          color: var(--color-text);
          font: inherit;
          font-size: var(--font-size-base);
          outline: none;

          &:focus {
            border-color: var(--color-primary);
            box-shadow: 0 0 0 3px rgba(37, 99, 235, 0.12);
          }

          &:disabled {
            background: var(--color-panel-soft);
            color: var(--color-text-muted);
            cursor: not-allowed;
          }
        }

        .rules-field-control {
          height: 38px;
          padding: 0 12px;
        }

        .rules-field-textarea {
          min-height: 320px;
          padding: 12px;
          font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
          font-size: var(--font-size-sm);
          line-height: 1.65;
          resize: vertical;
        }
      }
    }

    .rules-modal-footer {
      display: flex;
      flex: none;
      align-items: center;
      justify-content: flex-end;
      gap: 8px;
      padding-top: 8px;
      border-top: 1px solid var(--color-line);
    }
  }

  .rules-diff-modal {
    :deep(.base-modal__panel) {
      width: 1140px;
    }

    .rules-diff-legend {
      display: flex;
      flex: none;
      align-items: center;
      justify-content: space-between;
      padding: 6px 2px 8px;
      color: var(--color-text-muted);
      font-size: var(--font-size-sm);
    }

    .rules-diff-editor {
      height: 540px;
      overflow: hidden;
      border: 1px solid var(--color-line);
      border-radius: 8px;
    }

    .rules-diff-footer {
      display: flex;
      flex: none;
      align-items: center;
      justify-content: flex-end;
      gap: 8px;
      padding-top: 12px;
    }
  }
}
</style>
