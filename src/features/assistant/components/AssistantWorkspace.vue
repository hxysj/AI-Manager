<template>
  <section class="assistant-workspace" aria-label="本地工作区">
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

    <label v-if="skills.length" class="workspace-skill">
      <span>回答使用的 Skill</span>
      <select
        class="workspace-skill-select"
        :value="skillId"
        :disabled="busy"
        @change="$emit('update:skillId', $event.target.value)"
      >
        <option value="">由助手按需选择</option>
        <option v-for="skill in skills" :key="skill.key" :value="skill.key">
          {{ skill.name }} · {{ skill.source === "software" ? "软件" : "助手" }}
        </option>
      </select>
    </label>
    <p v-if="error" class="workspace-error" role="alert">{{ error }}</p>

    <div class="workspace-content">
      <div class="workspace-file-list" aria-label="文件列表">
        <p v-if="!entries.length" class="workspace-placeholder">
          {{ loading ? "正在读取目录…" : "这个目录没有文件。" }}
        </p>
        <button
          v-for="entry in entries"
          :key="entry.path"
          class="workspace-control workspace-entry"
          type="button"
          :aria-pressed="entry.directory ? undefined : entry.path === selected"
          @click="entry.directory ? load(entry.path) : previewFile(entry.path)"
        >
          <component
            :is="entry.directory ? Folder : FileText"
            :size="16"
            aria-hidden="true"
          />
          <span :title="entry.name">{{ entry.name }}</span>
          <ChevronRight v-if="entry.directory" :size="14" aria-hidden="true" />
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
      <div
        class="workspace-preview"
        aria-label="文件预览"
        :aria-busy="previewing"
      >
        <p v-if="!preview" class="workspace-placeholder">
          {{ previewing ? "正在读取文件…" : "选择文件查看预览。" }}
        </p>
        <template v-else>
          <div class="workspace-preview-title">{{ preview.path }}</div>
          <pre v-if="preview.kind === 'text'" class="workspace-text">{{
            preview.content
          }}</pre>
          <img
            v-else-if="preview.kind === 'image'"
            class="workspace-image"
            :src="preview.url"
            :alt="preview.path"
          />
          <p v-else class="workspace-placeholder">此文件暂不支持内置预览。</p>
        </template>
      </div>
    </div>
  </section>
</template>

<script setup>
import { onMounted, ref, watch } from "vue"
import {
  ArrowUp,
  ChevronRight,
  ExternalLink,
  FileText,
  Folder,
  FolderOpen,
  RefreshCw
} from "lucide-vue-next"
import { assistantApi, systemApi } from "@/api"

const props = defineProps({
  busy: Boolean,
  revision: { type: String, default: "" },
  skillId: { type: String, default: "" },
  skills: { type: Array, default: () => [] }
})
defineEmits(["update:skillId"])
const path = ref("")
const localPath = ref("")
const entries = ref([])
const nextOffset = ref(null)
const selected = ref("")
const preview = ref(null)
const error = ref("")
const loading = ref(false)
const previewing = ref(false)
let listRequest = 0
let previewRequest = 0

// 只应用最后一次目录和文件请求，快速切换时保留当前选择。
async function load(directory = "", offset = 0) {
  const request = ++listRequest
  loading.value = true
  error.value = ""
  try {
    const result = await assistantApi.workspaceFiles(directory, offset)
    if (request !== listRequest) return
    if (path.value !== directory) {
      ++previewRequest
      selected.value = ""
      preview.value = null
      previewing.value = false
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
  preview.value = null
  previewing.value = true
  error.value = ""
  try {
    const result = await assistantApi.workspacePreview(file)
    if (request === previewRequest) preview.value = result
  } catch (cause) {
    if (request === previewRequest) error.value = cause.message || String(cause)
  } finally {
    if (request === previewRequest) previewing.value = false
  }
}

async function openDirectory() {
  try {
    await systemApi.openPath({ path: localPath.value })
  } catch (cause) {
    error.value = cause.message || String(cause)
  }
}

onMounted(() => load())
watch(
  () => props.revision,
  async () => {
    if (props.busy) return
    await load(path.value)
    if (
      selected.value &&
      entries.value.some((entry) => entry.path === selected.value)
    ) {
      await previewFile(selected.value)
    } else {
      selected.value = ""
      preview.value = null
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
  color: var(--color-text);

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
  .workspace-skill {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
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

  .workspace-index-hint,
  .workspace-skill {
    color: var(--color-text-muted);
    font-size: var(--font-size-sm);
  }

  .workspace-index-hint {
    margin: 0;
  }

  .workspace-error {
    margin: 0;
    color: var(--color-danger);
  }

  .workspace-content {
    display: flex;
    min-height: 0;
    flex: 1;
    border: 1px solid var(--color-line);
    border-radius: 9px;
    background: var(--color-panel);
    overflow: hidden;

    .workspace-file-list {
      display: flex;
      width: 215px;
      flex: 0 0 32%;
      flex-direction: column;
      gap: 3px;
      padding: 6px;
      border-right: 1px solid var(--color-line);
      overflow: auto;

      .workspace-entry {
        min-width: 0;
        flex: none;
        text-align: start;
        border-color: transparent;
        overflow-wrap: anywhere;

        &[aria-pressed="true"] {
          border-color: var(--color-line);
          background: var(--color-panel-soft);
          color: var(--color-primary);
        }
      }
    }

    .workspace-preview {
      display: flex;
      min-width: 0;
      flex: 1;
      flex-direction: column;
      overflow: auto;

      .workspace-preview-title {
        padding: 10px 13px;
        border-bottom: 1px solid var(--color-line);
        overflow-wrap: anywhere;
      }

      .workspace-text {
        margin: 0;
        padding: 12px;
        font-family: monospace;
        font-size: var(--font-size-sm);
        white-space: pre-wrap;
        overflow-wrap: anywhere;
      }

      .workspace-image {
        max-width: 100%;
        padding: 12px;
        align-self: center;
        object-fit: contain;
      }
    }

    .workspace-placeholder {
      margin: 10px;
      color: var(--color-text-muted);
      font-size: var(--font-size-sm);
    }
  }
}
</style>
