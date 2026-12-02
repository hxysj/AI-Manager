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

    <section
      v-for="[category, items] in groups"
      :key="category"
      class="workspace-category"
    >
      <button
        class="workspace-control workspace-category-label"
        type="button"
        :aria-expanded="expandedCategories.has(category)"
        @click="
          expandedCategories.has(category)
            ? expandedCategories.delete(category)
            : expandedCategories.add(category)
        "
      >
        <ChevronRight
          :size="13"
          class="workspace-chevron"
          :class="{
            'workspace-chevron-open': expandedCategories.has(category)
          }"
          aria-hidden="true"
        />
        {{ category }}
      </button>
      <template v-if="expandedCategories.has(category)">
        <div v-for="item in items" :key="item.id" class="workspace-branch">
          <button
            class="workspace-control workspace-entry"
            type="button"
            :class="{ 'workspace-entry-current': item.id === activeId }"
            :aria-expanded="expanded.has(folderKey(item.id, ''))"
            :disabled="saving"
            :title="item.path || item.name"
            @click="toggleFolder(item.id, '')"
          >
            <ChevronRight
              :size="13"
              class="workspace-chevron"
              :class="{
                'workspace-chevron-open': expanded.has(folderKey(item.id, ''))
              }"
              aria-hidden="true"
            />
            <FolderOpen
              v-if="expanded.has(folderKey(item.id, ''))"
              :size="15"
              aria-hidden="true"
            />
            <Folder v-else :size="15" aria-hidden="true" />
            <span class="workspace-entry-name">{{ item.name }}</span>
          </button>
          <div
            v-if="expanded.has(folderKey(item.id, ''))"
            class="workspace-files"
            aria-label="文件列表"
          >
            <template v-for="row in visibleFolders.get(item.id)" :key="row.key">
              <button
                v-if="row.kind === 'entry'"
                class="workspace-control workspace-entry"
                type="button"
                :style="{ paddingInlineStart: `${9 + row.depth * 15}px` }"
                :aria-expanded="row.directory ? row.open : undefined"
                :aria-current="
                  row.directory &&
                  item.id === activeId &&
                  row.path === selectedFolder &&
                  !selectedFile
                    ? 'location'
                    : undefined
                "
                :aria-pressed="
                  row.directory
                    ? undefined
                    : item.id === activeId && row.path === selectedFile
                "
                :disabled="saving"
                :title="row.path"
                @click="
                  row.directory
                    ? toggleFolder(item.id, row.path)
                    : openFile(item.id, row.path)
                "
              >
                <ChevronRight
                  v-if="row.directory"
                  :size="13"
                  class="workspace-chevron"
                  :class="{ 'workspace-chevron-open': row.open }"
                  aria-hidden="true"
                />
                <span v-else class="workspace-chevron" aria-hidden="true" />
                <component
                  :is="
                    row.directory ? (row.open ? FolderOpen : Folder) : FileText
                  "
                  :size="15"
                  aria-hidden="true"
                />
                <span class="workspace-entry-name">{{ row.name }}</span>
              </button>
              <button
                v-else-if="row.kind === 'more' || row.kind === 'error'"
                class="workspace-control workspace-tree-action"
                type="button"
                :style="{ marginInlineStart: `${9 + row.depth * 15}px` }"
                :title="row.error"
                @click="loadFolder(item.id, row.path, row.offset)"
              >
                {{ row.kind === "more" ? "加载更多" : "读取失败，重试" }}
              </button>
              <p
                v-else
                class="workspace-placeholder"
                :style="{ paddingInlineStart: `${9 + row.depth * 15}px` }"
                role="status"
              >
                {{ row.kind === "loading" ? "正在读取目录…" : "空目录" }}
              </p>
            </template>
          </div>
        </div>
      </template>
    </section>
    <p v-if="error" class="workspace-error" role="alert">{{ error }}</p>
  </section>
</template>

<script setup>
import {
  computed,
  nextTick,
  onBeforeUnmount,
  onMounted,
  reactive,
  ref,
  useId,
  watch
} from "vue"
import {
  ChevronRight,
  FileText,
  Folder,
  FolderOpen,
  FolderPlus
} from "lucide-vue-next"
import { assistantApi, systemApi } from "@/api"

const props = defineProps({
  busy: Boolean,
  revision: { type: String, default: "" },
  catalog: { type: Object, default: null }
})
const emit = defineEmits(["change-catalog", "navigate", "preview"])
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
const error = ref("")
const selectedFolder = ref("")
const selectedFile = ref("")
const expandedCategories = reactive(new Set())
const expanded = reactive(new Set())
const folders = reactive(new Map())
let previewRequest = 0
let disposed = false

function folderKey(workspaceId, path) {
  return `${workspaceId}:${path}`
}

// 展开状态与请求结果按工作区和路径分别保存，浏览其他分支时保留已展开目录。
const visibleFolders = computed(() => {
  const result = new Map()
  for (const workspace of props.catalog?.workspaces || []) {
    const rows = []
    const visit = (path, depth) => {
      const key = folderKey(workspace.id, path)
      if (!expanded.has(key)) return
      const folder = folders.get(key)
      for (const entry of folder?.entries || []) {
        const entryKey = folderKey(workspace.id, entry.path)
        rows.push({
          ...entry,
          key: `entry:${entryKey}`,
          kind: "entry",
          open: expanded.has(entryKey),
          depth
        })
        if (entry.directory) visit(entry.path, depth + 1)
      }
      let kind = ""
      if (!folder || folder.loading) kind = "loading"
      else if (folder.error) kind = "error"
      else if (folder.nextOffset !== null) kind = "more"
      else if (!folder.entries.length) kind = "empty"
      if (kind) {
        rows.push({
          key: `status:${key}`,
          kind,
          path,
          depth,
          offset:
            kind === "more"
              ? folder.nextOffset
              : (folder?.requestedOffset ?? 0),
          error: folder?.error
        })
      }
    }
    visit("", 1)
    result.set(workspace.id, rows)
  }
  return result
})

async function loadFolder(workspaceId, path, offset = 0) {
  const key = folderKey(workspaceId, path)
  const previous = folders.get(key)
  const folder = reactive({
    entries: previous?.entries || [],
    nextOffset: previous?.nextOffset ?? null,
    localPath: previous?.localPath || "",
    requestedOffset: offset,
    loading: true,
    error: ""
  })
  folders.set(key, folder)
  try {
    const result = await assistantApi.workspaceFiles(path, offset, workspaceId)
    if (folders.get(key) !== folder || disposed) return
    folder.entries = offset
      ? [...folder.entries, ...result.entries]
      : result.entries
    folder.localPath = result.localPath
    folder.nextOffset = result.nextOffset
  } catch (cause) {
    folder.error = cause.message || String(cause)
  } finally {
    folder.loading = false
  }
}

async function openFolder(path, workspaceId = activeId.value) {
  if (workspaceId !== activeId.value && !(await selectWorkspace(workspaceId)))
    return
  if (disposed || workspaceId !== activeId.value) return
  expandedCategories.add(activeWorkspace.value.category || "未分类")
  selectedFolder.value = path
  closePreview()
  const parts = path ? path.split("/") : []
  for (let index = 0; index <= parts.length; index++) {
    const ancestor = parts.slice(0, index).join("/")
    const key = folderKey(workspaceId, ancestor)
    expanded.add(key)
    if (!folders.has(key)) loadFolder(workspaceId, ancestor)
  }
}

function toggleFolder(workspaceId, path) {
  const key = folderKey(workspaceId, path)
  if (expanded.has(key)) {
    expanded.delete(key)
    return
  }
  return openFolder(path, workspaceId)
}

async function openFile(workspaceId, path) {
  if (workspaceId !== activeId.value && !(await selectWorkspace(workspaceId)))
    return
  if (disposed || workspaceId !== activeId.value) return
  selectedFolder.value = path.split("/").slice(0, -1).join("/")
  selectedFile.value = path
  emit("navigate", { workspaceId, path })
  await previewFile(workspaceId, path)
}

function closePreview() {
  // 切换路径或返回对话时忽略尚未返回的文件预览。
  ++previewRequest
  selectedFile.value = ""
  emit("preview", null)
  emit("navigate", { workspaceId: activeId.value, path: selectedFolder.value })
}

async function previewFile(workspaceId, path) {
  const request = ++previewRequest
  emit("preview", { path, kind: "loading" })
  try {
    const result = await assistantApi.workspacePreview(path, workspaceId)
    if (request === previewRequest) emit("preview", result)
  } catch (cause) {
    if (request === previewRequest)
      emit("preview", {
        path,
        kind: "error",
        message: cause.message || String(cause)
      })
  }
}

async function openDirectory() {
  try {
    const id = activeId.value
    const path = selectedFolder.value
    const key = folderKey(id, path)
    if (!folders.get(key)?.localPath) await loadFolder(id, path)
    if (disposed || id !== activeId.value || path !== selectedFolder.value)
      return
    const folder = folders.get(key)
    if (folder.localPath) await systemApi.openPath({ path: folder.localPath })
    else error.value = folder.error
  } catch (cause) {
    error.value = cause.message || String(cause)
  }
}

async function refresh() {
  const workspaceId = activeId.value
  if (!workspaceId) return
  const path = selectedFolder.value
  const file = selectedFile.value
  const request = previewRequest
  await loadFolder(workspaceId, path)
  if (file && request === previewRequest) await previewFile(workspaceId, file)
}

defineExpose({ openFolder, openDirectory, refresh, closePreview })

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
    const result = await action()
    if (disposed) return false
    emit("change-catalog", result)
    editor.value = null
    return true
  } catch (cause) {
    error.value = cause.message || String(cause)
    return false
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

async function selectWorkspace(id) {
  if (saving.value) return false
  const selected = await changeCatalog(() => assistantApi.selectWorkspace(id))
  await nextTick()
  return selected
}

function removeWorkspace() {
  const id = activeId.value
  return changeCatalog(() => assistantApi.removeWorkspace(id))
}

onMounted(async () => {
  if (props.catalog) return
  try {
    const catalog = await assistantApi.workspaceCatalog()
    if (!disposed && !props.catalog) emit("change-catalog", catalog)
  } catch (cause) {
    error.value = cause.message || String(cause)
  }
})
watch(
  activeId,
  (id) => {
    if (id) openFolder("", id)
    else {
      ++previewRequest
      emit("preview", null)
      emit("navigate", null)
    }
  },
  { immediate: true }
)
watch(
  () => activeWorkspace.value?.category,
  (category) => {
    if (activeWorkspace.value) expandedCategories.add(category || "未分类")
  }
)
watch(
  () => props.revision,
  () => {
    if (!props.busy) refresh()
  }
)
onBeforeUnmount(() => {
  disposed = true
  ++previewRequest
})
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
      width: 100%;
      min-height: 26px;
      padding-block: 3px;
      border-color: transparent;
      color: var(--color-text-muted);
      font-size: var(--font-size-sm);
      text-align: start;
    }

    .workspace-branch {
      margin-inline-start: 8px;

      .workspace-entry {
        width: 100%;
        min-width: 0;
        min-height: 29px;
        border-color: transparent;
        text-align: start;
        overflow-wrap: anywhere;

        &.workspace-entry-current,
        &[aria-current="location"],
        &[aria-pressed="true"] {
          background: var(--color-primary-soft);
          color: var(--color-primary);
        }

        .workspace-entry-name {
          overflow: hidden;
          text-overflow: ellipsis;
          white-space: nowrap;
        }
      }

      .workspace-files {
        display: flex;
        flex-direction: column;
        gap: 2px;
        padding: 2px 0 4px;

        .workspace-placeholder {
          margin: 5px 0;
          color: var(--color-text-muted);
          font-size: var(--font-size-sm);
        }

        .workspace-tree-action {
          align-self: flex-start;
          min-height: 25px;
          padding-block: 2px;
          border-color: transparent;
          color: var(--color-primary);
        }
      }
    }
  }

  .workspace-chevron {
    width: 13px;
    flex: none;

    &.workspace-chevron-open {
      transform: rotate(90deg);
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

  .workspace-error {
    margin: 0;
    color: var(--color-danger);
  }
}
</style>
