<template>
  <section class="assistant-workspace" aria-label="本地工作区">
    <div class="workspace-picker">
      <span>工作区</span>
      <div class="workspace-management">
        <button
          class="workspace-control"
          type="button"
          :disabled="saving"
          @click="chooseDirectory"
        >
          <FolderPlus :size="15" aria-hidden="true" />添加目录
        </button>
        <button
          class="workspace-control"
          type="button"
          :disabled="saving || !activeWorkspace"
          @click="editWorkspace"
        >
          编辑
        </button>
        <button
          v-if="activeWorkspace && activeId !== 'default'"
          class="workspace-control"
          type="button"
          :disabled="saving"
          @click="removeWorkspace"
        >
          移除
        </button>
      </div>
    </div>

    <form
      v-if="editor"
      class="workspace-editor"
      @submit.prevent="saveWorkspace"
    >
      <p v-if="editor.path" class="workspace-editor-path" :title="editor.path">
        {{ editor.path }}
      </p>
      <label class="workspace-editor-field">
        <span>名称</span>
        <input
          v-model.trim="editor.name"
          class="workspace-skill-select"
          maxlength="64"
          required
        />
      </label>
      <label class="workspace-editor-field">
        <span>分类</span>
        <input
          v-model.trim="editor.category"
          class="workspace-skill-select"
          :list="categoryListId"
          maxlength="40"
          placeholder="未分类"
        />
        <datalist :id="categoryListId">
          <option
            v-for="category in categories"
            :key="category"
            :value="category"
          />
        </datalist>
      </label>
      <div class="workspace-management">
        <button
          class="workspace-control"
          type="button"
          :disabled="saving"
          @click="editor = null"
        >
          取消
        </button>
        <button
          class="workspace-control workspace-save"
          type="submit"
          :disabled="saving || !editor.name"
        >
          保存
        </button>
      </div>
    </form>

    <template v-for="[category, items] in groups" :key="category">
      <details
        class="workspace-category"
        :open="items.some((item) => item.id === activeId)"
      >
        <summary class="workspace-category-label">{{ category }}</summary>
        <div v-for="item in items" :key="item.id" class="workspace-branch">
          <button
            class="workspace-control workspace-entry"
            type="button"
            :aria-expanded="item.id === activeId"
            :disabled="saving"
            :title="item.path || item.name"
            @click="selectWorkspace(item.id)"
          >
            <FolderOpen v-if="item.id === activeId" :size="15" />
            <Folder v-else :size="15" />
            <span>{{ item.name }}</span>
          </button>
          <div v-if="item.id === activeId" class="workspace-files">
            <div class="workspace-toolbar">
              <div class="workspace-location">
                <FolderOpen :size="18" aria-hidden="true" />
                <span :title="localPath">{{ path || "工作区根目录" }}</span>
              </div>
              <div class="workspace-actions">
                <button
                  class="workspace-control"
                  type="button"
                  :disabled="!path || loading"
                  @click="load(path.split('/').slice(0, -1).join('/'))"
                >
                  <ArrowUp :size="15" aria-hidden="true" />上一级
                </button>
                <button
                  class="workspace-control"
                  type="button"
                  :disabled="loading"
                  @click="load(path)"
                >
                  <RefreshCw :size="15" aria-hidden="true" />刷新
                </button>
                <button
                  class="workspace-control"
                  type="button"
                  :disabled="!localPath"
                  @click="openDirectory"
                >
                  <ExternalLink :size="15" aria-hidden="true" />在资源管理器打开
                </button>
              </div>
            </div>

            <div class="workspace-file-list" aria-label="文件列表">
              <p v-if="!entries.length" class="workspace-placeholder">
                {{ loading ? "正在读取目录…" : "这个目录没有文件。" }}
              </p>
              <button
                v-for="entry in entries"
                :key="entry.path"
                class="workspace-control workspace-entry"
                type="button"
                :aria-pressed="
                  entry.directory ? undefined : entry.path === selected
                "
                @click="
                  entry.directory ? load(entry.path) : previewFile(entry.path)
                "
              >
                <component
                  :is="entry.directory ? Folder : FileText"
                  :size="16"
                  aria-hidden="true"
                />
                <span :title="entry.name">{{ entry.name }}</span>
                <ChevronRight
                  v-if="entry.directory"
                  :size="14"
                  aria-hidden="true"
                />
              </button>
              <button
                v-if="nextOffset !== null"
                class="workspace-control"
                type="button"
                :disabled="loading"
                @click="load(path, nextOffset)"
              >
                加载更多
              </button>
            </div>
          </div>
        </div>
      </details>
    </template>
    <p v-if="error" class="workspace-error" role="alert">{{ error }}</p>
  </section>
</template>

<script setup>
import { computed, onMounted, ref, useId, watch } from "vue"
import {
  ArrowUp,
  ChevronRight,
  ExternalLink,
  FileText,
  Folder,
  FolderOpen,
  FolderPlus,
  RefreshCw
} from "lucide-vue-next"
import { assistantApi, systemApi } from "@/api"

const props = defineProps({
  busy: Boolean,
  revision: { type: String, default: "" },
  catalog: { type: Object, default: null }
})
const emit = defineEmits(["change-catalog", "preview"])
const activeId = computed(() => props.catalog?.activeId || "")
const activeWorkspace = computed(() =>
  props.catalog?.workspaces.find((item) => item.id === activeId.value)
)
const categories = computed(() => [
  ...new Set(
    (props.catalog?.workspaces || [])
      .map((item) => item.category)
      .filter(Boolean)
  )
])
const groups = computed(() => {
  const result = new Map()
  for (const workspace of props.catalog?.workspaces || []) {
    const category = workspace.category || "未分类"
    if (!result.has(category)) result.set(category, [])
    result.get(category).push(workspace)
  }
  return result
})
const categoryListId = `workspace-categories-${useId()}`
const editor = ref(null)
const saving = ref(false)
const path = ref("")
const localPath = ref("")
const entries = ref([])
const nextOffset = ref(null)
const selected = ref("")
const error = ref("")
const loading = ref(false)
let listRequest = 0
let previewRequest = 0

// 只应用最后一次目录和文件请求，快速切换时保留当前选择。
async function load(directory = "", offset = 0) {
  const request = ++listRequest
  loading.value = true
  error.value = ""
  try {
    const result = await assistantApi.workspaceFiles(
      directory,
      offset,
      activeId.value
    )
    if (request !== listRequest) return
    if (path.value !== directory) {
      ++previewRequest
      selected.value = ""
    }
    path.value = result.path
    localPath.value = result.localPath
    entries.value = offset
      ? [...entries.value, ...result.entries]
      : result.entries
    nextOffset.value = result.nextOffset
  } catch (cause) {
    if (request === listRequest) error.value = cause.message || String(cause)
  } finally {
    if (request === listRequest) loading.value = false
  }
}

async function previewFile(file) {
  const request = ++previewRequest
  selected.value = file
  emit("preview", { path: file, kind: "loading" })
  error.value = ""
  try {
    const result = await assistantApi.workspacePreview(file, activeId.value)
    if (request === previewRequest) emit("preview", result)
  } catch (cause) {
    if (request === previewRequest)
      emit("preview", {
        path: file,
        kind: "error",
        message: cause.message || String(cause)
      })
  }
}

async function openDirectory() {
  try {
    await systemApi.openPath({ path: localPath.value })
  } catch (cause) {
    error.value = cause.message || String(cause)
  }
}

// 目录选择和注册分开，保存前可以填写显示名称和分类。
async function chooseDirectory() {
  saving.value = true
  try {
    error.value = ""
    const picked = await systemApi.selectDirectory({ title: "选择工作区目录" })
    if (!picked) return
    editor.value = {
      path: picked,
      name: picked.split(/[\\/]/).filter(Boolean).at(-1).slice(0, 64),
      category: ""
    }
  } catch (cause) {
    error.value = cause.message || String(cause)
  } finally {
    saving.value = false
  }
}

function editWorkspace() {
  const { id, name, category, path } = activeWorkspace.value
  editor.value = { id, name, category, path }
}

// 以后台返回的工作区清单更新界面，操作失败时保留当前选择。
async function changeCatalog(action) {
  saving.value = true
  error.value = ""
  try {
    emit("change-catalog", await action())
    editor.value = null
  } catch (cause) {
    error.value = cause.message || String(cause)
  } finally {
    saving.value = false
  }
}

function saveWorkspace() {
  if (!editor.value?.name || saving.value) return
  const data = { ...editor.value }
  return changeCatalog(() =>
    data.id ? assistantApi.editWorkspace(data) : assistantApi.addWorkspace(data)
  )
}

function selectWorkspace(id) {
  if (id === activeId.value) return
  return changeCatalog(() => assistantApi.selectWorkspace(id))
}

function removeWorkspace() {
  const id = activeId.value
  return changeCatalog(() => assistantApi.removeWorkspace(id))
}

onMounted(async () => {
  if (props.catalog) return
  try {
    const catalog = await assistantApi.workspaceCatalog()
    if (!props.catalog) emit("change-catalog", catalog)
  } catch (cause) {
    error.value = cause.message || String(cause)
  }
})
watch(
  activeId,
  (id) => {
    ++listRequest
    ++previewRequest
    path.value = ""
    localPath.value = ""
    entries.value = []
    nextOffset.value = null
    selected.value = ""
    emit("preview", null)
    if (id) load()
  },
  { immediate: true }
)
watch(
  () => props.revision,
  async () => {
    if (props.busy || !activeId.value) return
    await load(path.value)
    if (
      selected.value &&
      entries.value.some((entry) => entry.path === selected.value)
    ) {
      await previewFile(selected.value)
    } else {
      selected.value = ""
    }
  }
)
</script>

<style scoped lang="less">
.assistant-workspace {
  display: flex;
  min-height: 0;
  height: 100%;
  flex-direction: column;
  gap: 12px;
  padding: 12px;
  border: 1px solid var(--color-line);
  border-radius: 8px;
  background: var(--color-panel);
  color: var(--color-text);
  overflow: auto;

  .workspace-category {
    .workspace-category-label {
      color: var(--color-text-muted);
      font-size: var(--font-size-sm);
      cursor: pointer;
    }

    .workspace-branch {
      margin-top: 4px;

      .workspace-entry {
        width: 100%;
        min-width: 0;
        min-height: 29px;
        border-color: transparent;
        text-align: start;
        overflow-wrap: anywhere;

        &[aria-expanded="true"],
        &[aria-pressed="true"] {
          background: var(--color-primary-soft);
          color: var(--color-primary);
        }
      }

      .workspace-files {
        padding: 4px 0 6px 12px;

        .workspace-file-list {
          display: flex;
          flex-direction: column;
          gap: 2px;

          .workspace-placeholder {
            margin: 6px 0;
            color: var(--color-text-muted);
            font-size: var(--font-size-sm);
          }
        }
      }
    }
  }

  .workspace-control,
  .workspace-skill-select {
    min-height: 32px;
    padding: 5px 9px;
    border: 1px solid var(--color-line);
    border-radius: 7px;
    background: var(--color-panel);
    color: inherit;
    font: inherit;
    font-size: var(--font-size-sm);
  }

  .workspace-control {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    cursor: pointer;

    &:hover:not(:disabled) {
      background: var(--color-panel-soft);
    }

    &:disabled {
      opacity: 0.55;
      cursor: default;
    }
  }

  .workspace-toolbar,
  .workspace-picker {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .workspace-picker,
  .workspace-editor {
    flex-wrap: wrap;

    .workspace-editor-field,
    .workspace-management {
      display: flex;
      flex-wrap: wrap;
      align-items: center;
      gap: 8px;
    }
  }

  .workspace-editor {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 10px 12px;
    border: 1px solid var(--color-line);
    border-radius: 8px;
    background: var(--color-panel-soft);

    .workspace-editor-path {
      flex: 1 0 100%;
      margin: 0;
      color: var(--color-text-muted);
      font-size: var(--font-size-xs);
      overflow-wrap: anywhere;
    }

    .workspace-management {
      margin-inline-start: auto;

      .workspace-save {
        border-color: var(--color-primary);
        color: var(--color-primary);
      }
    }
  }

  .workspace-toolbar {
    flex-wrap: wrap;

    .workspace-location,
    .workspace-actions {
      display: flex;
      min-width: 0;
      flex-wrap: wrap;
      align-items: center;
      gap: 6px;
    }

    .workspace-location {
      overflow-wrap: anywhere;
    }
  }

  .workspace-error {
    margin: 0;
    color: var(--color-danger);
  }

}
</style>
