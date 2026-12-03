<template>
  <section
    ref="workspacePanel"
    class="assistant-workspace"
    :class="{ 'workspace-dragging': dragging }"
    aria-label="本地工作区"
    data-translation-disabled
    @contextmenu.prevent="openMenu($event, { type: 'background' })"
    @pointerdown.capture="skipDragClick = false"
    @click.capture="guardDragClick"
  >
    <div>工作区</div>

    <section
      v-for="[category, items] in groups"
      :key="category"
      class="workspace-category"
      :class="{
        'workspace-drop-target': dropTarget === `category:${category}`
      }"
      :data-workspace-category="category"
    >
      <h3
        class="workspace-category-label"
        tabindex="0"
        @contextmenu.prevent.stop="
          openMenu($event, { type: 'category', category })
        "
        @keydown.shift.f10.prevent.stop="
          openMenu($event, { type: 'category', category })
        "
      >
        {{ category }}
      </h3>
      <div v-for="item in items" :key="item.id" class="workspace-branch">
        <button
          class="workspace-control workspace-entry"
          type="button"
          :class="{
            'workspace-entry-current': item.id === activeId,
            'workspace-drag-source':
              dragPreview?.key === folderKey(item.id, ''),
            'workspace-drop-target': dropTarget === folderKey(item.id, '')
          }"
          :aria-expanded="
            item.id === activeId && expanded.has(folderKey(item.id, ''))
          "
          :disabled="saving"
          :data-workspace-id="item.id"
          :data-workspace-entry="folderKey(item.id, '')"
          data-workspace-directory=""
          :title="item.path || item.name"
          @contextmenu.prevent.stop="
            openMenu($event, { type: 'workspace', item })
          "
          @pointerdown="startDrag($event, { type: 'workspace', item })"
          @click="openWorkspace(item.id)"
        >
          <ChevronRight
            :size="13"
            class="workspace-chevron"
            :class="{
              'workspace-chevron-open':
                item.id === activeId && expanded.has(folderKey(item.id, ''))
            }"
            aria-hidden="true"
          />
          <FolderOpen
            v-if="item.id === activeId && expanded.has(folderKey(item.id, ''))"
            :size="15"
            aria-hidden="true"
          />
          <Folder v-else :size="15" aria-hidden="true" />
          <span class="workspace-entry-name">{{ item.name }}</span>
        </button>
        <div
          v-if="item.id === activeId && expanded.has(folderKey(item.id, ''))"
          class="workspace-files"
          aria-label="文件列表"
        >
          <template v-for="row in visibleFolders.get(item.id)" :key="row.key">
            <button
              v-if="row.kind === 'entry'"
              class="workspace-control workspace-entry"
              type="button"
              :class="{
                'workspace-drag-source':
                  dragPreview?.key === folderKey(item.id, row.path),
                'workspace-drop-target':
                  dropTarget === folderKey(item.id, row.path)
              }"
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
              :data-workspace-id="item.id"
              :data-workspace-entry="folderKey(item.id, row.path)"
              :data-workspace-directory="row.directory ? row.path : undefined"
              :title="row.path"
              @contextmenu.prevent.stop="
                openMenu($event, { type: 'entry', item, row })
              "
              @pointerdown="startDrag($event, { type: 'entry', item, row })"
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
    </section>
    <p v-if="error && !editor" class="workspace-error" role="alert">
      {{ error }}
    </p>
    <Teleport v-if="dragPreview" to="body">
      <div
        ref="dragPreviewElement"
        class="workspace-drag-preview"
        :style="{
          transform: `translate(${dragPreview.x}px, ${dragPreview.y}px)`
        }"
        aria-hidden="true"
      >
        <component :is="dragPreview.directory ? Folder : FileText" :size="15" />
        <span class="workspace-drag-preview-name">{{ dragPreview.name }}</span>
      </div>
    </Teleport>
    <Teleport v-if="menu" to="body">
      <div
        ref="menuElement"
        class="workspace-context-menu"
        role="group"
        aria-label="工作区操作"
        :style="{ left: `${menu.x}px`, top: `${menu.y}px` }"
      >
        <button
          v-for="action in menuActions"
          :key="action.id"
          class="workspace-menu-action"
          :class="{ 'workspace-menu-danger': action.danger }"
          type="button"
          @click="runMenuAction(action.id)"
        >
          {{ action.label }}
        </button>
      </div>
    </Teleport>
    <dialog
      ref="dialog"
      class="workspace-dialog"
      :aria-labelledby="`${categoryListId}-title`"
      @close="!dialog.open && (editor = null)"
      @cancel="saving && $event.preventDefault()"
    >
      <form
        v-if="editor"
        class="workspace-editor"
        @submit.prevent="saveWorkspace"
      >
        <h2 :id="`${categoryListId}-title`" class="workspace-editor-title">
          {{ dialogTitles[editor.kind] }}
        </h2>
        <p v-if="editor.path" class="workspace-editor-path">
          {{ editor.path }}
        </p>
        <p
          v-if="editor.kind === 'workspace-remove'"
          class="workspace-editor-path"
        >
          从工作区列表移除「{{ editor.name }}」？
        </p>
        <p
          v-if="editor.kind === 'category-remove'"
          class="workspace-editor-path"
        >
          删除「{{ editor.category }}」后，其中的工作区将归到「项目」。
        </p>
        <p v-if="editor.kind === 'delete'" class="workspace-editor-path">
          将此项移到工作区回收目录？
        </p>
        <label v-if="editor.kind === 'move'" class="workspace-editor-field">
          <span>目标目录</span>
          <input
            v-model.trim="editor.destination"
            class="workspace-input"
            :list="`${categoryListId}-folders`"
            placeholder="留空表示工作区根目录"
            autofocus
          />
          <datalist :id="`${categoryListId}-folders`">
            <option
              v-for="path in knownDirectories"
              :key="path"
              :value="path"
            />
          </datalist>
        </label>
        <label
          v-else-if="
            ![
              'recategorize',
              'workspace-remove',
              'category-remove',
              'delete'
            ].includes(editor.kind)
          "
          class="workspace-editor-field"
        >
          <span>名称</span>
          <input
            v-model.trim="editor.name"
            class="workspace-input"
            :maxlength="editor.kind.startsWith('category-') ? 40 : 64"
            required
            autofocus
          />
        </label>
        <label
          v-if="
            ['workspace-add', 'workspace-edit', 'recategorize'].includes(
              editor.kind
            )
          "
          class="workspace-editor-field"
        >
          <span>分类</span>
          <select v-model="editor.category" class="workspace-input">
            <option
              v-for="category in categories"
              :key="category"
              :value="category"
            >
              {{ category }}
            </option>
          </select>
        </label>
        <p v-if="error" class="workspace-error" role="alert">{{ error }}</p>
        <div class="workspace-dialog-actions">
          <button
            class="workspace-control"
            type="button"
            :disabled="saving"
            @click="dialog.close()"
          >
            取消
          </button>
          <button
            class="workspace-control workspace-save"
            type="submit"
            :disabled="saving"
          >
            {{
              editor.kind === "delete" || editor.kind.endsWith("-remove")
                ? "确认"
                : "保存"
            }}
          </button>
        </div>
      </form>
    </dialog>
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
import { ChevronRight, FileText, Folder, FolderOpen } from "lucide-vue-next"
import { assistantApi, systemApi } from "@/api"

const props = defineProps({
  busy: Boolean,
  revision: { type: String, default: "" },
  catalog: { type: Object, default: null }
})
const emit = defineEmits([
  "change-catalog",
  "navigate",
  "preview",
  "select-workspace"
])
const activeId = computed(() => props.catalog?.activeId || "")
const activeWorkspace = computed(() =>
  props.catalog?.workspaces.find((item) => item.id === activeId.value)
)
const defaultCategory = "项目"
const categories = computed(() => [
  ...new Set(
    [
      ...(props.catalog?.categories || []),
      ...(props.catalog?.workspaces || []).map((item) => item.category)
    ].filter((category) => category && category !== defaultCategory)
  ).values(),
  defaultCategory
])
const groups = computed(() => {
  const result = new Map(categories.value.map((category) => [category, []]))
  for (const workspace of props.catalog?.workspaces || []) {
    const category = workspace.category || defaultCategory
    result.get(category).push(workspace)
  }
  return result
})
const categoryListId = `workspace-categories-${useId()}`
const workspacePanel = ref(null)
const editor = ref(null)
const dialog = ref(null)
const menu = ref(null)
const menuElement = ref(null)
const dragging = ref(false)
const dragPreview = ref(null)
const dragPreviewElement = ref(null)
const dropTarget = ref("")
const saving = ref(false)
const error = ref("")
const selectedFolder = ref("")
const selectedFile = ref("")
const expanded = reactive(new Set())
const folders = reactive(new Map())
let dragSource = null
let skipDragClick = false
let previewRequest = 0
let disposed = false
const dialogTitles = {
  "workspace-add": "添加工作区",
  "workspace-edit": "编辑工作区",
  "workspace-remove": "移除工作区",
  recategorize: "移动工作区到分类",
  "category-add": "新建分类",
  "category-rename": "重命名分类",
  "category-remove": "删除分类",
  create: "新建文件",
  mkdir: "新建文件夹",
  rename: "重命名",
  move: "移动到目录",
  delete: "删除"
}
const knownDirectories = computed(() => {
  const id = editor.value?.workspaceId
  if (!id) return []
  return [
    ...new Set(
      [...folders.entries()]
        .filter(([key]) => key.startsWith(`${id}:`))
        .flatMap(([, folder]) =>
          folder.entries
            .filter((entry) => entry.directory)
            .map((entry) => entry.path)
        )
    )
  ].sort()
})

const menuActions = computed(() => {
  const target = menu.value?.target
  if (!target) return []
  let ids
  if (target.type === "background") ids = ["choose-directory", "category-add"]
  else if (target.type === "category") {
    ids = ["choose-directory", "category-add"]
    if (target.category !== defaultCategory)
      ids.push("category-rename", "category-remove")
  } else if (target.type === "workspace") {
    ids = ["create", "mkdir", "workspace-edit", "recategorize"]
    if (target.item.id !== "default") ids.push("workspace-remove")
  } else {
    ids = target.row.directory ? ["create", "mkdir"] : []
    ids.push("rename", "move", "delete")
  }
  return ids.map((id) => ({
    id,
    label: id === "choose-directory" ? "添加目录" : dialogTitles[id],
    danger: id === "delete" || id.endsWith("-remove")
  }))
})

function folderKey(workspaceId, path) {
  return `${workspaceId}:${path}`
}

// 展开状态与请求结果按工作区和路径分别保存，浏览其他分支时保留已展开目录。
const visibleFolders = computed(() => {
  const result = new Map()
  if (activeWorkspace.value) {
    const workspace = activeWorkspace.value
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
  if (workspaceId === activeId.value && expanded.has(key)) {
    expanded.delete(key)
    return
  }
  return openFolder(path, workspaceId)
}

// 点击根目录同时切换对话归属，折叠目录不清除已选会话。
async function openWorkspace(id) {
  await toggleFolder(id, "")
  if (!disposed && id === activeId.value) emit("select-workspace", id)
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
async function chooseDirectory(category = defaultCategory) {
  saving.value = true
  try {
    error.value = ""
    const picked = await systemApi.selectDirectory({ title: "选择工作区目录" })
    if (!picked) return
    await showDialog("workspace-add", {
      path: picked,
      name: picked.split(/[\\/]/).filter(Boolean).at(-1).slice(0, 64),
      category
    })
  } catch (cause) {
    error.value = cause.message || String(cause)
  } finally {
    saving.value = false
  }
}

function editWorkspace(item) {
  showDialog("workspace-edit", {
    ...item,
    category: item.category || defaultCategory
  })
}

function createCategory() {
  showDialog("category-add", { name: "" })
}

async function showDialog(kind, data) {
  if (disposed) return
  error.value = ""
  editor.value = { ...data, kind }
  await nextTick()
  if (dialog.value && !dialog.value.open) dialog.value.showModal()
}

function closeDialog() {
  editor.value = null
  dialog.value?.close()
}

// 以后台返回的工作区清单更新界面，操作失败时保留当前选择。
async function changeCatalog(action) {
  saving.value = true
  error.value = ""
  try {
    const result = await action()
    if (disposed) return false
    emit("change-catalog", result)
    return true
  } catch (cause) {
    error.value = cause.message || String(cause)
    return false
  } finally {
    saving.value = false
  }
}

async function saveWorkspace() {
  if (!editor.value || saving.value) return
  const { kind, ...data } = editor.value
  let saved
  if (kind === "workspace-add")
    saved = await changeCatalog(() => assistantApi.addWorkspace(data))
  else if (kind === "workspace-edit")
    saved = await changeCatalog(() => assistantApi.editWorkspace(data))
  else if (kind === "workspace-remove")
    saved = await changeCatalog(() => assistantApi.removeWorkspace(data.id))
  else if (kind === "recategorize") {
    saved = await changeCatalog(() =>
      assistantApi.moveWorkspace(data.id, data.category)
    )
  } else if (kind.startsWith("category-")) {
    saved = await changeCatalog(() =>
      assistantApi.changeWorkspaceCategory(kind.slice(9), data)
    )
  } else {
    const joiningName = ["create", "mkdir", "rename"].includes(kind)
    if (joiningName && (!data.name || /[\\/]/.test(data.name))) {
      error.value = "请输入有效的名称"
      return
    }
    const name = kind === "move" ? data.path.split("/").at(-1) : data.name
    const directory = data.destination
      ?.replaceAll("\\", "/")
      .replace(/\/+$/, "")
    const destination = directory ? `${directory}/${name}` : name
    if (kind === "delete")
      saved = await changeEntry("delete", data.workspaceId, data.path)
    else if (kind === "move" || kind === "rename") {
      if (destination === data.path) saved = true
      else
        saved = await changeEntry(
          "move",
          data.workspaceId,
          data.path,
          destination
        )
    } else saved = await changeEntry(kind, data.workspaceId, destination)
  }
  if (saved && !disposed) closeDialog()
}

async function selectWorkspace(id) {
  if (saving.value) return false
  const selected = await changeCatalog(() => assistantApi.selectWorkspace(id))
  await nextTick()
  return selected
}

async function openMenu(event, target) {
  if (saving.value) return
  const origin = event.currentTarget.getBoundingClientRect()
  menu.value = {
    target,
    x: event.clientX || origin.left,
    y: event.clientY || origin.bottom
  }
  await nextTick()
  if (!menu.value || !menuElement.value) return
  const { width, height } = menuElement.value.getBoundingClientRect()
  menu.value.x = Math.max(
    4,
    Math.min(menu.value.x, window.innerWidth - width - 4)
  )
  menu.value.y = Math.max(
    4,
    Math.min(menu.value.y, window.innerHeight - height - 4)
  )
  menuElement.value.querySelector("button")?.focus()
}

function dismissMenu(event) {
  if (menu.value && !menuElement.value?.contains(event.target))
    menu.value = null
}

function dismissMenuWithEscape(event) {
  if (event.key === "Escape") menu.value = null
}

function runMenuAction(kind) {
  const { item, row, category } = menu.value.target
  menu.value = null
  if (kind === "choose-directory") return chooseDirectory(category)
  if (kind === "category-add") return createCategory()
  if (kind.startsWith("category-"))
    return showDialog(kind, { category, name: category })
  if (kind === "workspace-edit") return editWorkspace(item)
  if (kind === "workspace-remove" || kind === "recategorize") {
    return showDialog(kind, {
      ...item,
      category: item.category || defaultCategory
    })
  }
  const path = row?.path || ""
  const parent = path.split("/").slice(0, -1).join("/")
  showDialog(kind, {
    workspaceId: item.id,
    path,
    name: kind === "rename" ? row.name : "",
    destination: kind === "create" || kind === "mkdir" ? path : parent
  })
}

// 主窗口的原生文件拖放会接管 HTML5 拖放，目录树内部移动使用指针事件。
function startDrag(event, source) {
  if (
    saving.value ||
    !event.isPrimary ||
    event.button !== 0 ||
    event.pointerType === "touch"
  )
    return
  clearDrag()
  dragSource = {
    ...source,
    element: event.currentTarget,
    pointerId: event.pointerId,
    x: event.clientX,
    y: event.clientY
  }
}

function resetDragPointer() {
  dragSource = null
  dragging.value = false
  dropTarget.value = ""
}

function clearDrag() {
  resetDragPointer()
  dragPreview.value = null
}

function dragDestination(event, source) {
  const hit = document.elementFromPoint(event.clientX, event.clientY)
  if (saving.value || !hit || !workspacePanel.value?.contains(hit)) return null
  if (source.type === "workspace") {
    const element = hit.closest("[data-workspace-category]")
    const category = element?.dataset.workspaceCategory
    if (category && category !== (source.item.category || defaultCategory))
      return { category, key: `category:${category}`, element }
    return null
  }
  const folder = hit.closest("[data-workspace-directory]")
  if (!folder) return null
  const { workspaceId, workspaceDirectory } = folder.dataset
  if (canMoveTo(source, workspaceId, workspaceDirectory))
    return {
      directory: workspaceDirectory,
      key: folderKey(workspaceId, workspaceDirectory),
      element: folder
    }
  return null
}

function canMoveTo(source, workspaceId, directory) {
  if (source.item.id !== workspaceId || workspaceId !== activeId.value)
    return false
  const path = source.row.path
  const parent = path.split("/").slice(0, -1).join("/")
  return (
    directory !== parent &&
    directory !== path &&
    !directory.startsWith(`${path}/`)
  )
}

function updateDrag(event) {
  const source = dragSource
  if (event.pointerId !== source?.pointerId) return
  if (!(event.buttons & 1)) return clearDrag()
  if (
    !dragging.value &&
    Math.hypot(event.clientX - source.x, event.clientY - source.y) < 5
  )
    return
  dragging.value = true
  if (!dragPreview.value) {
    dragPreview.value = {
      key: folderKey(source.item.id, source.row?.path || ""),
      name: source.row?.name || source.item.name,
      directory: source.type === "workspace" || source.row?.directory,
      x: event.clientX + 12,
      y: event.clientY + 8
    }
  }
  dragPreview.value.x = event.clientX + 12
  dragPreview.value.y = event.clientY + 8
  dropTarget.value = dragDestination(event, source)?.key || ""
}

async function finishDrag(event) {
  const source = dragSource
  if (event.pointerId !== source?.pointerId) return
  const preview = dragPreview.value
  const target = dragging.value ? dragDestination(event, source) : null
  skipDragClick = dragging.value
  resetDragPointer()
  if (!preview) return
  let destination = ""
  let moved = false
  if (target) {
    if (source.type === "workspace") {
      moved = await changeCatalog(() =>
        assistantApi.moveWorkspace(source.item.id, target.category)
      )
    } else {
      destination = [target.directory, source.row.name]
        .filter(Boolean)
        .join("/")
      moved = await changeEntry(
        "move",
        source.item.id,
        source.row.path,
        destination
      )
    }
  }
  // 等目录树渲染完成后落位，取消或移动失败时回到原条目。
  await nextTick()
  if (dragPreview.value !== preview) return
  const card = dragPreviewElement.value
  const key = moved ? folderKey(source.item.id, destination) : preview.key
  const row = workspacePanel.value?.querySelector(
    `[data-workspace-entry="${CSS.escape(key)}"]`
  )
  const landing = row || (moved ? target.element : source.element)
  if (
    card &&
    landing?.isConnected &&
    !window.matchMedia("(prefers-reduced-motion: reduce)").matches
  ) {
    if (row) preview.key = key
    const from = card.getBoundingClientRect()
    const to = landing.getBoundingClientRect()
    const animation = card.animate(
      [
        { transform: `translate(${from.left}px, ${from.top}px)`, opacity: 1 },
        { transform: `translate(${to.left}px, ${to.top}px)`, opacity: 0 }
      ],
      { duration: 180, easing: "ease-out", fill: "forwards" }
    )
    await animation.finished.catch(() => undefined)
  }
  if (dragPreview.value === preview) dragPreview.value = null
}

function guardDragClick(event) {
  if (!skipDragClick || !event.detail) return
  event.stopPropagation()
  skipDragClick = false
}

async function changeEntry(operation, workspaceId, path, destination) {
  if (saving.value) return false
  saving.value = true
  error.value = ""
  try {
    await assistantApi.changeWorkspaceEntry({
      operation,
      workspaceId,
      path,
      destination,
      content: ""
    })
    if (disposed) return false
    const parent = path.split("/").slice(0, -1).join("/")
    const parents = new Set([parent])
    if (destination) parents.add(destination.split("/").slice(0, -1).join("/"))
    if (operation === "move" || operation === "delete") {
      const key = folderKey(workspaceId, path)
      for (const cached of folders.keys()) {
        if (cached === key || cached.startsWith(`${key}/`)) {
          folders.delete(cached)
          expanded.delete(cached)
        }
      }
      if (workspaceId === activeId.value) {
        if (
          selectedFolder.value === path ||
          selectedFolder.value.startsWith(`${path}/`)
        ) {
          selectedFolder.value = parent
          closePreview()
        } else if (selectedFile.value === path) closePreview()
      }
    }
    for (const directory of parents) {
      const key = folderKey(workspaceId, directory)
      folders.delete(key)
      if (workspaceId !== activeId.value) continue
      expanded.add(key)
      await loadFolder(workspaceId, directory)
    }
    return true
  } catch (cause) {
    error.value = cause.message || String(cause)
    return false
  } finally {
    saving.value = false
  }
}

onMounted(async () => {
  // 在窗口上收尾，松开时即使鼠标已离开侧栏也能清理拖拽状态。
  window.addEventListener("pointermove", updateDrag)
  window.addEventListener("pointerup", finishDrag)
  window.addEventListener("pointercancel", clearDrag)
  window.addEventListener("blur", clearDrag)
  document.addEventListener("pointerdown", dismissMenu)
  document.addEventListener("keydown", dismissMenuWithEscape)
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
  () => props.revision,
  () => {
    if (!props.busy) refresh()
  }
)
onBeforeUnmount(() => {
  disposed = true
  ++previewRequest
  clearDrag()
  window.removeEventListener("pointermove", updateDrag)
  window.removeEventListener("pointerup", finishDrag)
  window.removeEventListener("pointercancel", clearDrag)
  window.removeEventListener("blur", clearDrag)
  document.removeEventListener("pointerdown", dismissMenu)
  document.removeEventListener("keydown", dismissMenuWithEscape)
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
    border-radius: 7px;
    transition:
      background-color 140ms ease-out,
      box-shadow 140ms ease-out;

    &.workspace-drop-target {
      background: var(--color-primary-soft);
      box-shadow: inset 0 0 0 1px var(--color-primary);
    }

    .workspace-category-label {
      margin: 0 0 3px;
      padding: 3px 9px;
      border-radius: 6px;
      color: var(--color-text-muted);
      font: inherit;
      font-size: var(--font-size-sm);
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
        user-select: none;
        transition:
          background-color 140ms ease-out,
          border-color 140ms ease-out,
          opacity 140ms ease-out;

        &.workspace-drag-source {
          opacity: 0.45;
        }

        &.workspace-entry-current,
        &[aria-current="location"],
        &[aria-pressed="true"] {
          background: var(--color-primary-soft);
          color: var(--color-primary);
        }

        &.workspace-drop-target {
          border-color: var(--color-primary);
          background: var(--color-primary-soft);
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

  &.workspace-dragging .workspace-category .workspace-branch .workspace-entry {
    cursor: grabbing;
  }

  .workspace-chevron {
    width: 13px;
    flex: none;

    &.workspace-chevron-open {
      transform: rotate(90deg);
    }
  }

  .workspace-control,
  .workspace-dialog .workspace-input {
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

  .workspace-dialog {
    width: min(420px, calc(100vw - 32px));
    max-height: calc(100vh - 32px);
    padding: 18px;
    border: 1px solid var(--color-line);
    border-radius: 10px;
    background: var(--color-panel);
    color: var(--color-text);
    box-shadow: 0 14px 44px #0003;

    &::backdrop {
      background: #0005;
    }

    .workspace-editor {
      display: flex;
      flex-direction: column;
      gap: 12px;

      .workspace-editor-title {
        margin: 0;
        font-size: var(--font-size-lg);
      }

      .workspace-editor-path {
        margin: 0;
        color: var(--color-text-muted);
        font-size: var(--font-size-sm);
        overflow-wrap: anywhere;
      }

      .workspace-editor-field {
        display: flex;
        flex-direction: column;
        gap: 5px;
        font-size: var(--font-size-sm);
      }

      .workspace-dialog-actions {
        display: flex;
        justify-content: flex-end;
        gap: 8px;

        .workspace-save {
          border-color: var(--color-primary);
          color: var(--color-primary);
        }
      }
    }
  }

  .workspace-error {
    margin: 0;
    color: var(--color-danger);
  }
}

.workspace-drag-preview {
  position: fixed;
  z-index: 2201;
  inset: 0 auto auto 0;
  display: flex;
  box-sizing: border-box;
  max-width: 224px;
  align-items: center;
  gap: 7px;
  padding: 6px 10px;
  border: 1px solid var(--color-primary);
  border-radius: 7px;
  background: var(--color-panel);
  color: var(--color-text);
  box-shadow: var(--shadow-panel);
  font-size: var(--font-size-sm);
  pointer-events: none;

  .workspace-drag-preview-name {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
}

.workspace-context-menu {
  position: fixed;
  z-index: 2200;
  display: flex;
  min-width: 154px;
  flex-direction: column;
  gap: 2px;
  padding: 4px;
  border: 1px solid var(--color-line);
  border-radius: 8px;
  background: var(--color-panel);
  color: var(--color-text);
  box-shadow: 0 5px 20px #0003;

  .workspace-menu-action {
    padding: 6px 9px;
    border: 0;
    border-radius: 5px;
    background: transparent;
    color: inherit;
    font: inherit;
    font-size: var(--font-size-sm);
    text-align: start;
    cursor: pointer;

    &:hover,
    &:focus-visible {
      background: var(--color-primary-soft);
    }

    &.workspace-menu-danger {
      color: var(--color-danger);
    }
  }
}
</style>
