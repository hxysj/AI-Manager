<template>
  <div v-if="skill" class="skill-drawer">
    <div class="skill-drawer__overlay" @click="$emit('close')"></div>
    <aside class="skill-drawer__panel">
      <header class="skill-drawer__header">
        <div class="skill-drawer__hero">
          <div
            class="skill-drawer__icon"
            :style="{
              background: skill.icon ? '#ffffff' : hashColor(skill.name)
            }"
          >
            <img
              v-if="skill.icon"
              class="skill-drawer__icon-image"
              :src="toFileUrl(skill.icon)"
              :alt="skill.name"
            />
            <span v-else>{{ iconLetters(skill.name) }}</span>
          </div>
          <div class="skill-drawer__title-wrap">
            <p v-if="skill.repoName && skill.repoName !== 'Managed'">
              {{ skill.repoName }}
            </p>
            <h2>{{ skill.name }}</h2>
            <span
              :class="[
                'skill-drawer__headline-status',
                `skill-drawer__headline-status--${skill.status}`
              ]"
            >
              {{ formatStatusLabel(skill.status) }}
            </span>
          </div>
        </div>
        <div class="skill-drawer__header-actions">
          <button
            class="skill-drawer__folder-button"
            type="button"
            title="打开源目录"
            @click="$emit('open-path', skill.sourcePath)"
          >
            <FolderOpen :size="15" />
            打开目录
          </button>
          <button
            :class="[
              'skill-drawer__enable-button',
              { 'skill-drawer__enable-button--disabled': skill.disabled }
            ]"
            type="button"
            @click="
              $emit('set-enabled', {
                skillName: skill.name,
                enabled: skill.disabled
              })
            "
          >
            <Power v-if="skill.disabled" :size="15" />
            <PowerOff v-else :size="15" />
            {{ skill.disabled ? "恢复" : "禁用" }}
          </button>
          <button
            class="skill-drawer__close"
            type="button"
            title="关闭"
            @click="$emit('close')"
          >
            <X :size="18" />
          </button>
        </div>
      </header>

      <div class="skill-drawer__tabs">
        <button
          v-for="item in tabs"
          :key="item.id"
          :class="[
            'skill-drawer__tab',
            { 'skill-drawer__tab--active': activeTab === item.id }
          ]"
          type="button"
          @click="activeTab = item.id"
        >
          {{ item.label }}
          <span v-if="item.badge" class="skill-drawer__tab-badge">{{
            item.badge
          }}</span>
        </button>
      </div>

      <div class="skill-drawer__content">
        <section v-if="activeTab === 'overview'" class="skill-drawer__section">
          <div v-if="cliTargets.length" class="skill-drawer__block">
            <span>CLI 挂载状态（点击快捷切换）</span>
            <div class="skill-drawer__quick-pills">
              <button
                v-for="cli in cliTargets"
                :key="cli.id"
                :class="[
                  'skill-drawer__quick-pill',
                  `skill-drawer__quick-pill--${skill.installStates?.[cli.id]?.state || 'not-installed'}`
                ]"
                type="button"
                :disabled="
                  skill.disabled ||
                  !cli.installed ||
                  !cli.skillsPath ||
                  skill.installStates?.[cli.id]?.state === 'disabled'
                "
                :title="`${cli.name}：${formatStatusLabel(skill.installStates?.[cli.id]?.state)}${sharedHint(cli)}`"
                @click="toggleQuickTarget(cli)"
              >
                <AiIcon
                  v-if="cli.icon"
                  class="skill-drawer__quick-icon"
                  :name="cli.icon"
                  :alt="cli.name"
                />
                <span>{{ cli.name }}</span>
                <Link2
                  v-if="cli.isSharedSkillsDir"
                  :size="11"
                  aria-hidden="true"
                />
                <AlertCircle
                  v-if="skill.installStates?.[cli.id]?.state === 'broken-link'"
                  :size="12"
                />
              </button>
            </div>
          </div>
          <div class="skill-drawer__block">
            <span>描述</span>
            <p>{{ skill.description || "未提供描述。" }}</p>
          </div>

          <div class="skill-drawer__block">
            <span>详细内容</span>
            <pre class="skill-drawer__content-text">{{
              skillContentLoading
                ? "正在读取正文…"
                : skillContentError || skillContent || "未提供详细内容。"
            }}</pre>
          </div>

          <div class="skill-drawer__block">
            <span>标签</span>
            <div class="skill-drawer__tag-list">
              <span data-emphasis v-for="tag in skill.tags" :key="tag">{{
                tag
              }}</span>
              <span
                data-emphasis
                v-if="!skill.tags.length"
                class="skill-drawer__muted-tag"
              >
                暂无标签
              </span>
            </div>
          </div>

          <div class="skill-drawer__grid">
            <article>
              <span>Entry</span>
              <span data-emphasis>{{ skill.entry }}</span>
            </article>
            <article>
              <span>创建时间</span>
              <span data-emphasis>{{ formatDateTime(skill.createdAt) }}</span>
            </article>
            <article>
              <span>更新时间</span>
              <span data-emphasis>{{ formatDateTime(skill.updatedAt) }}</span>
            </article>
            <article>
              <span>作者</span>
              <span data-emphasis>{{ skill.author || "未声明" }}</span>
            </article>
          </div>
        </section>

        <section v-if="activeTab === 'targets'" class="skill-drawer__section">
          <article
            v-for="cli in cliTargets"
            :key="cli.id"
            class="skill-drawer__target-card"
          >
            <div class="skill-drawer__target-head">
              <div>
                <div class="skill-drawer__target-title-row">
                  <h3>{{ cli.name }}</h3>
                  <span
                    v-if="cli.isSharedSkillsDir"
                    class="skill-drawer__shared-badge"
                    :title="cli.canonicalSkillsPath || cli.skillsPath"
                  >
                    <Link2 :size="11" />
                    共享目录
                  </span>
                </div>
                <p :title="cli.skillsPath || '该 CLI 不支持 Skill 目录'">
                  {{ cli.skillsPath || "该 CLI 不支持 Skill 目录" }}
                </p>
                <p
                  v-if="cli.isSharedSkillsDir && cli.sharedWithNames?.length"
                  class="skill-drawer__shared-hint"
                >
                  与 {{ cli.sharedWithNames.join("、") }} 共用物理目录：{{
                    cli.canonicalSkillsPath || cli.skillsPath
                  }}
                </p>
                <p
                  v-if="cli.skillsHint"
                  class="skill-drawer__target-hint"
                  :title="cli.skillsHint"
                >
                  {{ cli.skillsHint }}
                </p>
              </div>
              <span
                :class="[
                  'skill-drawer__state-pill',
                  `skill-drawer__state-pill--${skill.installStates[cli.id]?.state}`
                ]"
              >
                {{ formatStatusLabel(skill.installStates[cli.id]?.state) }}
              </span>
            </div>
            <div class="skill-drawer__target-actions">
              <button
                v-if="skill.installStates[cli.id]?.state === 'installed'"
                class="action-button"
                type="button"
                @click="
                  $emit('uninstall', {
                    skillName: skill.name,
                    targetId: cli.id
                  })
                "
              >
                卸载
              </button>
              <button
                v-else-if="skill.installStates[cli.id]?.state === 'broken-link'"
                class="action-button action-button--alert"
                type="button"
                :disabled="skill.disabled"
                @click="
                  $emit('repair', {
                    skillName: skill.name,
                    targetId: cli.id
                  })
                "
              >
                修复链接
              </button>
              <button
                v-else
                class="action-button action-button--primary"
                type="button"
                :disabled="
                  skill.disabled ||
                  !cli.installed ||
                  !cli.skillsPath ||
                  skill.installStates[cli.id]?.state === 'disabled'
                "
                @click="
                  $emit('install', {
                    skillName: skill.name,
                    targetId: cli.id
                  })
                "
              >
                安装
              </button>
              <span v-if="skill.disabled" class="skill-drawer__target-note">
                已禁用，恢复后才能安装
              </span>
              <button
                class="action-button"
                type="button"
                :disabled="!cli.skillsPath"
                @click="$emit('open-path', cli.skillsPath)"
              >
                打开目录
              </button>
            </div>
          </article>
        </section>

        <section v-if="activeTab === 'files'" class="skill-drawer__section">
          <div class="skill-drawer__block">
            <span>源目录</span>
            <button
              class="skill-drawer__path-button"
              type="button"
              @click="$emit('open-path', skill.sourcePath)"
            >
              {{ skill.sourcePath }}
            </button>
          </div>
          <div class="skill-drawer__block">
            <span>入口文件</span>
            <button
              class="skill-drawer__path-button"
              type="button"
              @click="$emit('open-path', skill.entryPath)"
            >
              {{ skill.entryPath }}
            </button>
          </div>
          <div class="skill-drawer__block">
            <span>图标文件</span>
            <p>{{ skill.icon || "未提供 icon，将使用默认图标。" }}</p>
          </div>
          <div class="skill-drawer__file-browser">
            <div class="skill-drawer__file-tree">
              <div class="skill-drawer__file-tree-head">
                <span>目录内容</span>
                <span data-emphasis>{{ skillFileRows.length }} 项</span>
              </div>

              <div v-if="skillFilesLoading" class="skill-drawer__file-message">
                正在读取 Skill 目录...
              </div>
              <div
                v-else-if="skillFilesError"
                class="skill-drawer__file-message skill-drawer__file-message--error"
              >
                {{ skillFilesError }}
              </div>
              <div
                v-else-if="skillFileRows.length"
                class="skill-drawer__file-list"
              >
                <button
                  v-for="row in skillFileRows"
                  :key="row.path"
                  :class="[
                    'skill-drawer__file-row',
                    `skill-drawer__file-row--${row.type}`,
                    {
                      'skill-drawer__file-row--active':
                        selectedSkillFilePath === row.path
                    }
                  ]"
                  type="button"
                  :style="{ paddingLeft: `${row.depth * 14 + 10}px` }"
                  @click="selectSkillFile(row)"
                >
                  <Folder v-if="row.type === 'dir'" :size="14" />
                  <Link2 v-else-if="row.type === 'symlink'" :size="14" />
                  <FileText v-else :size="14" />
                  <span>{{ row.name }}</span>
                  <small v-if="row.type === 'file'">
                    {{ formatSkillFileSize(row.size) }}
                  </small>
                </button>
              </div>
              <div v-else class="skill-drawer__file-message">
                暂无目录内容。
              </div>
            </div>

            <div class="skill-drawer__file-preview">
              <div class="skill-drawer__file-preview-head">
                <span>{{ selectedSkillFile?.path || "未选择文件" }}</span>
                <div class="skill-drawer__file-preview-meta">
                  <button
                    v-if="
                      selectedSkillFile?.type === 'file' &&
                      selectedSkillFile.previewable
                    "
                    class="skill-drawer__copy-button"
                    type="button"
                    @click="copySelectedFile"
                  >
                    <Copy :size="13" />
                    复制
                  </button>
                  <span data-emphasis>{{
                    selectedSkillFile
                      ? formatSkillFileType(selectedSkillFile)
                      : "内容预览"
                  }}</span>
                </div>
              </div>

              <pre
                v-if="
                  selectedSkillFile?.type === 'file' &&
                  selectedSkillFile.previewable
                "
                class="skill-drawer__file-content"
                >{{ selectedSkillFile.content }}</pre
              >
              <div
                v-else-if="selectedSkillFile?.type === 'file'"
                class="skill-drawer__file-message"
              >
                该文件不可直接预览，可从源目录打开查看。
              </div>
              <div
                v-else-if="selectedSkillFile?.type === 'symlink'"
                class="skill-drawer__file-message"
              >
                链接目标：{{ selectedSkillFile.target }}
              </div>
              <div
                v-else-if="selectedSkillFile"
                class="skill-drawer__file-message"
              >
                目录项：{{ selectedSkillFile.path }}
              </div>
              <div v-else class="skill-drawer__file-message">
                选择左侧文件查看内容。
              </div>
            </div>
          </div>
        </section>
      </div>
    </aside>
  </div>
</template>

<script setup>
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue"
import {
  AlertCircle,
  Copy,
  FileText,
  Folder,
  FolderOpen,
  Link2,
  Power,
  PowerOff,
  X
} from "lucide-vue-next"
import { skillApi } from "@/api"
import AiIcon from "@/components/AiIcon.vue"
import {
  formatDateTime,
  formatStatusLabel,
  hashColor,
  iconLetters
} from "@/utils/formatters"
import { createMessage } from "@/utils/message"

const props = defineProps({
  cliTargets: {
    type: Array,
    required: true
  },
  skill: {
    type: Object,
    default: null
  }
})

const emit = defineEmits([
  "close",
  "install",
  "uninstall",
  "repair",
  "open-path",
  "set-enabled"
])

const installedTargetCount = computed(() => {
  if (!props.skill) return 0
  return props.cliTargets.filter(
    (cli) => props.skill.installStates?.[cli.id]?.state === "installed"
  ).length
})

const tabs = computed(() => [
  { id: "overview", label: "概览" },
  {
    id: "targets",
    label: "安装目标",
    badge: `${installedTargetCount.value}/${props.cliTargets.length}`
  },
  { id: "files", label: "目录文件" }
])

const activeTab = ref("overview")
const skillContent = ref("")
const skillContentLoading = ref(false)
const skillContentError = ref("")
const skillFiles = ref([])
const skillFilesLoading = ref(false)
const skillFilesError = ref("")
const selectedSkillFilePath = ref("")

const skillFileRows = computed(() =>
  skillFiles.value.map((item) => ({
    ...item,
    depth: item.path.split("/").length - 1
  }))
)
const selectedSkillFile = computed(() => {
  return (
    skillFiles.value.find(
      (item) => item.path === selectedSkillFilePath.value
    ) || null
  )
})

watch(
  () => props.skill?.name,
  async (name, previousName, onCleanup) => {
    activeTab.value = "overview"
    skillFiles.value = []
    skillFilesError.value = ""
    selectedSkillFilePath.value = ""
    skillContent.value = ""
    skillContentError.value = ""
    skillContentLoading.value = false
    if (!name) return
    // 切换或关闭详情后，忽略上一条请求的结果。
    let active = true
    onCleanup(() => {
      active = false
    })
    skillContentLoading.value = true
    try {
      const result = await skillApi.getSkillContent({ skillName: name })
      if (active) skillContent.value = result.content || ""
    } catch (error) {
      if (active) skillContentError.value = error.message || String(error)
    } finally {
      if (active) skillContentLoading.value = false
    }
  },
  { immediate: true }
)

watch(activeTab, (value) => {
  if (value === "files") {
    loadSkillFiles()
  }
})

function handleKeydown(event) {
  if (event.key === "Escape" && props.skill) {
    emit("close")
  }
}

onMounted(() => {
  document.addEventListener("keydown", handleKeydown)
})

onBeforeUnmount(() => {
  document.removeEventListener("keydown", handleKeydown)
})

function sharedHint(cli) {
  if (!cli.isSharedSkillsDir || !cli.sharedWithNames?.length) return ""
  return `（与 ${cli.sharedWithNames.join("、")} 共享目录）`
}

function toggleQuickTarget(cli) {
  if (!props.skill || props.skill.disabled || !cli.installed) return
  const state = props.skill.installStates?.[cli.id]?.state
  const payload = {
    skillName: props.skill.name,
    targetId: cli.id
  }
  if (state === "installed") {
    emit("uninstall", payload)
  } else if (state === "broken-link") {
    emit("repair", payload)
  } else {
    emit("install", payload)
  }
}

async function copySelectedFile() {
  if (!selectedSkillFile.value?.content) return
  try {
    await navigator.clipboard.writeText(selectedSkillFile.value.content)
    createMessage.success("文件内容已复制。")
  } catch {
    createMessage.error("复制文件内容失败。")
  }
}

function toFileUrl(value) {
  return encodeURI(`file:///${String(value).replace(/\\/g, "/")}`)
}

async function loadSkillFiles() {
  if (!props.skill) {
    return
  }

  skillFilesLoading.value = true
  skillFilesError.value = ""

  try {
    const result = await skillApi.getSkillFiles({
      skillName: props.skill.name
    })
    skillFiles.value = result.entries || []

    const entryFile =
      skillFiles.value.find((item) => item.path === props.skill.entry) ||
      skillFiles.value.find((item) => item.path === "SKILL.md")
    const previewFile = skillFiles.value.find((item) => item.previewable)
    const firstFile = skillFiles.value.find((item) => item.type === "file")
    selectedSkillFilePath.value =
      (entryFile || previewFile || firstFile || skillFiles.value[0])?.path || ""
  } catch (error) {
    skillFiles.value = []
    selectedSkillFilePath.value = ""
    skillFilesError.value = error.message || String(error)
  } finally {
    skillFilesLoading.value = false
  }
}

function selectSkillFile(file) {
  selectedSkillFilePath.value = file.path
}

function formatSkillFileSize(value) {
  const size = Number(value || 0)

  if (size < 1024) {
    return `${size} B`
  }

  if (size < 1024 * 1024) {
    return `${(size / 1024).toFixed(1)} KB`
  }

  return `${(size / 1024 / 1024).toFixed(1)} MB`
}

function formatSkillFileType(file) {
  if (file.type === "dir") {
    return "目录"
  }

  if (file.type === "symlink") {
    return "链接"
  }

  return file.previewable ? "文本内容" : "不可预览"
}
</script>

<style scoped lang="less">
.skill-drawer {
  position: fixed;
  inset: 0;
  z-index: 30;

  &__overlay {
    position: absolute;
    inset: 0;
    background: rgba(15, 23, 42, 0.24);
  }

  &__panel {
    position: absolute;
    top: 0;
    right: 0;
    bottom: 0;
    display: flex;
    width: 620px;
    flex-direction: column;
    border-left: 1px solid var(--color-line);
    background: var(--color-panel);
    box-shadow: var(--shadow-panel);
  }

  &__header {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 18px;
    padding: 20px 22px 16px;
    border-bottom: 1px solid var(--color-line);
    background: var(--color-panel-soft);
  }

  &__hero {
    display: flex;
    min-width: 0;
    gap: 14px;
  }

  &__header-actions {
    display: flex;
    flex: none;
    align-items: center;
    gap: 8px;
  }

  &__icon {
    display: grid;
    width: 56px;
    height: 56px;
    flex: 0 0 56px;
    place-items: center;
    border: 1px solid var(--color-line);
    border-radius: 8px;
    color: var(--color-text-muted);
    font-size: var(--font-size-lg);
    letter-spacing: 0.08em;
    overflow: hidden;
  }

  &__icon-image {
    width: 100%;
    height: 100%;
    object-fit: contain;
  }

  &__title-wrap {
    min-width: 0;
  }

  &__title-wrap p {
    overflow: hidden;
    margin: 0 0 5px;
    color: var(--color-text-soft);
    font-size: var(--font-size-xs);
    letter-spacing: 0.14em;
    text-overflow: ellipsis;
    text-transform: uppercase;
    white-space: nowrap;
  }

  &__title-wrap h2 {
    overflow: hidden;
    margin: 0 0 8px;
    color: var(--color-text);
    font-size: var(--font-size-xl);
    line-height: 1.18;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  &__headline-status,
  &__state-pill {
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    padding: 4px 10px;
    border-radius: 999px;
    font-size: var(--font-size-xs);
    line-height: 1;
    white-space: nowrap;
  }

  &__headline-status--installed,
  &__state-pill--installed {
    background: var(--color-success-soft);
    color: var(--color-success);
  }

  &__headline-status--not-installed,
  &__state-pill--not-installed {
    background: var(--color-primary-soft);
    color: var(--color-text-muted);
  }

  &__headline-status--broken-link,
  &__state-pill--broken-link {
    background: var(--color-danger-soft);
    color: var(--color-danger);
  }

  &__headline-status--disabled,
  &__state-pill--disabled {
    background: var(--color-primary-soft);
    color: var(--color-text-soft);
  }

  &__close {
    display: grid;
    width: 34px;
    height: 34px;
    flex: 0 0 34px;
    place-items: center;
    border: 1px solid var(--color-line);
    border-radius: 8px;
    background: var(--color-panel);
    color: var(--color-text-muted);
    cursor: pointer;
  }

  &__folder-button {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    height: 34px;
    padding: 0 11px;
    border: 1px solid var(--color-line);
    border-radius: 8px;
    background: var(--color-panel);
    color: var(--color-text);
    cursor: pointer;
    font-size: var(--font-size-sm);
    white-space: nowrap;

    &:hover {
      border-color: var(--color-info-line);
      color: var(--color-primary);
    }
  }

  &__enable-button {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 7px;
    height: 34px;
    padding: 0 11px;
    border: 1px solid var(--color-danger-line);
    border-radius: 8px;
    background: var(--color-danger-soft);
    color: var(--color-danger);
    cursor: pointer;
    font-size: var(--font-size-sm);
    white-space: nowrap;
  }

  &__enable-button:hover {
    border-color: var(--color-danger-line);
    background: var(--color-danger-soft);
  }

  &__enable-button--disabled {
    border-color: var(--color-line);
    background: var(--color-primary-soft);
    color: var(--color-primary);
  }

  &__close:hover {
    border-color: var(--color-line-strong);
    background: var(--color-primary-soft);
    color: var(--color-primary);
  }

  &__tabs {
    display: flex;
    gap: 6px;
    padding: 10px 22px 0;
    border-bottom: 1px solid var(--color-line);
    background: var(--color-panel);
  }

  &__tab {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    position: relative;
    padding: 9px 10px;
    border: 0;
    background: transparent;
    color: var(--color-text-muted);
    cursor: pointer;
    font-size: var(--font-size-base);
  }

  &__tab-badge {
    padding: 1px 6px;
    border-radius: 999px;
    background: var(--color-panel-soft);
    color: var(--color-text-muted);
    font-size: 11px;
    line-height: 1.4;
    font-variant-numeric: tabular-nums;
  }

  &__tab--active {
    color: var(--color-text);
  }

  &__tab--active::after {
    content: "";
    position: absolute;
    left: 0;
    right: 0;
    bottom: -1px;
    height: 2px;
    border-radius: 999px;
    background: var(--color-primary-solid);
  }

  &__content {
    flex: 1;
    min-height: 0;
    overflow: auto;
    padding: 16px 22px 22px;
    background: var(--color-page);
  }

  &__section {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  &__block {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 14px;
    border: 1px solid var(--color-line);
    border-radius: 8px;
    background: var(--color-panel);
    box-shadow: 0 8px 22px rgba(34, 56, 83, 0.04);
  }

  &__block span:not([data-emphasis]) {
    color: var(--color-text-muted);
    font-size: var(--font-size-xs);
  }

  &__quick-pills {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }

  &__quick-pill {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 30px;
    padding: 0 11px;
    border: 1px solid var(--color-line);
    border-radius: 999px;
    background: var(--color-panel-soft);
    color: var(--color-text-muted);
    font: inherit;
    font-size: var(--font-size-xs);
    font-weight: 500;
    cursor: pointer;
    transition:
      border-color 0.15s ease,
      background-color 0.15s ease,
      color 0.15s ease;

    &:hover:not(:disabled) {
      border-color: var(--color-primary);
      background: var(--color-primary-soft);
      color: var(--color-primary);
    }

    &:disabled {
      cursor: not-allowed;
      opacity: 0.48;
    }

    &--installed {
      border-color: color-mix(in srgb, var(--color-success) 55%, transparent);
      background: color-mix(
        in srgb,
        var(--color-success) 14%,
        var(--color-panel)
      );
      color: var(--color-success);
    }

    &--broken-link {
      border-color: color-mix(in srgb, var(--color-danger) 55%, transparent);
      background: color-mix(
        in srgb,
        var(--color-danger) 14%,
        var(--color-panel)
      );
      color: var(--color-danger);
    }

    &--not-installed {
      .skill-drawer__quick-icon {
        filter: grayscale(0.8);
        opacity: 0.65;
      }
    }
  }

  &__quick-icon {
    width: 14px;
    height: 14px;
    object-fit: contain;
  }

  &__block p {
    margin: 0;
    color: var(--color-text-muted);
    font-size: var(--font-size-base);
    line-height: 1.55;
  }

  &__content-text {
    max-height: 360px;
    margin: 0;
    overflow: auto;
    color: var(--color-text-muted);
    font-family: inherit;
    font-size: var(--font-size-base);
    line-height: 1.55;
    white-space: pre-wrap;
    word-break: break-word;
  }

  &__tag-list {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
  }

  &__tag-list [data-emphasis] {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-height: 24px;
    padding: 4px 9px;
    border-radius: 999px;
    background: var(--color-primary-soft);
    color: var(--color-text-muted);
    font-size: var(--font-size-sm);
  }

  &__muted-tag {
    color: var(--color-text-soft);
  }

  &__grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 10px;
  }

  &__grid article,
  &__target-card {
    padding: 14px;
    border: 1px solid var(--color-line);
    border-radius: 8px;
    background: var(--color-panel);
    box-shadow: 0 8px 22px rgba(34, 56, 83, 0.04);
  }

  &__grid article span:not([data-emphasis]) {
    display: block;
    margin-bottom: 6px;
    color: var(--color-text-muted);
    font-size: var(--font-size-xs);
  }

  &__grid article [data-emphasis] {
    color: var(--color-text);
    font-size: var(--font-size-base);
    line-height: 1.45;
    word-break: break-word;
  }

  &__target-card {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  &__target-head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 12px;
  }

  &__target-head h3 {
    margin: 0;
    color: var(--color-text);
    font-size: var(--font-size-lg);
    line-height: 1.2;
  }

  &__target-title-row {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-bottom: 6px;
  }

  &__shared-badge {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 2px 7px;
    border-radius: 999px;
    background: var(--color-primary-soft);
    color: var(--color-primary);
    font-size: var(--font-size-xs);
    font-weight: 500;
    line-height: 1.3;
  }

  &__shared-hint {
    color: var(--color-primary) !important;
    white-space: normal !important;
    word-break: break-all;
  }

  &__target-head p {
    overflow: hidden;
    margin: 0;
    color: var(--color-text-muted);
    font-size: var(--font-size-sm);
    line-height: 1.45;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  &__target-hint {
    white-space: normal !important;
    word-break: break-word;
    color: var(--color-danger) !important;
  }

  &__target-head > div {
    min-width: 0;
  }

  &__target-actions {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  &__target-note {
    color: var(--color-text-soft);
    font-size: var(--font-size-sm);
  }

  &__path-button {
    overflow: hidden;
    padding: 8px 10px;
    border: 1px solid var(--color-line);
    border-radius: 8px;
    background: var(--color-panel-soft);
    color: var(--color-primary);
    cursor: pointer;
    font-size: var(--font-size-sm);
    line-height: 1.45;
    text-align: left;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  &__path-button:hover {
    border-color: var(--color-line-strong);
    background: var(--color-primary-soft);
  }

  &__file-browser {
    display: grid;
    grid-template-columns: 220px minmax(0, 1fr);
    gap: 10px;
    min-height: 380px;
  }

  &__file-tree,
  &__file-preview {
    display: flex;
    min-height: 0;
    flex-direction: column;
    border: 1px solid var(--color-line);
    border-radius: 8px;
    background: var(--color-panel);
    overflow: hidden;
    box-shadow: 0 8px 22px rgba(34, 56, 83, 0.04);
  }

  &__file-tree-head,
  &__file-preview-head {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    min-height: 38px;
    padding: 0 10px;
    border-bottom: 1px solid var(--color-line);
    background: var(--color-panel-soft);
  }

  &__file-tree-head span:not([data-emphasis]),
  &__file-preview-head span:not([data-emphasis]) {
    min-width: 0;
    overflow: hidden;
    color: var(--color-text-muted);
    font-size: var(--font-size-sm);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  &__file-tree-head [data-emphasis],
  &__file-preview-head [data-emphasis] {
    flex: none;
    color: var(--color-text-soft);
    font-size: var(--font-size-xs);
  }

  &__file-preview-meta {
    display: inline-flex;
    flex: none;
    align-items: center;
    gap: 8px;
  }

  &__copy-button {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    height: 24px;
    padding: 0 8px;
    border: 1px solid var(--color-line);
    border-radius: 6px;
    background: var(--color-panel);
    color: var(--color-text-muted);
    font: inherit;
    font-size: var(--font-size-xs);
    cursor: pointer;

    &:hover {
      border-color: var(--color-info-line);
      color: var(--color-primary);
    }
  }

  &__file-list {
    flex: 1;
    min-height: 0;
    overflow: auto;
    padding: 6px;
  }

  &__file-row {
    display: flex;
    width: 100%;
    align-items: center;
    gap: 7px;
    min-height: 30px;
    border: 0;
    border-radius: 6px;
    background: transparent;
    color: var(--color-text-muted);
    cursor: pointer;
    font-size: var(--font-size-sm);
    text-align: left;
  }

  &__file-row:hover,
  &__file-row--active {
    background: var(--color-primary-soft);
    color: var(--color-primary);
  }

  &__file-row svg {
    flex: 0 0 auto;
  }

  &__file-row span:not([data-emphasis]) {
    min-width: 0;
    overflow: hidden;
    flex: 1;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  &__file-row small {
    flex: none;
    color: var(--color-text-soft);
    font-size: var(--font-size-xs);
  }

  &__file-row--dir {
    color: var(--color-text);
  }

  &__file-content {
    flex: 1;
    min-height: 0;
    margin: 0;
    overflow: auto;
    padding: 12px;
    background: var(--color-panel);
    color: var(--color-text);
    font-family: "JetBrains Mono", "Consolas", monospace;
    font-size: var(--font-size-sm);
    line-height: 1.55;
    white-space: pre-wrap;
    word-break: break-word;
  }

  &__file-message {
    display: grid;
    flex: 1;
    min-height: 120px;
    place-items: center;
    padding: 14px;
    color: var(--color-text-muted);
    font-size: var(--font-size-sm);
    line-height: 1.55;
    text-align: center;
    word-break: break-word;
  }

  &__file-message--error {
    color: var(--color-danger);
  }
}

.action-button {
  height: 34px;
  padding: 0 12px;
  border: 1px solid var(--color-line);
  border-radius: 8px;
  background: var(--color-panel);
  color: var(--color-primary);
  cursor: pointer;
  font-size: var(--font-size-base);

  &:hover {
    border-color: var(--color-line-strong);
    background: var(--color-primary-soft);
  }

  &--primary {
    border-color: var(--color-primary);
    background: var(--color-primary-solid);
    color: #fff;
  }

  &--primary:hover {
    border-color: var(--color-primary-solid);
    background: var(--color-primary-solid);
  }

  &--alert {
    border-color: var(--color-danger-soft);
    background: var(--color-danger-soft);
    color: var(--color-danger);
  }

  &--alert:hover {
    border-color: var(--color-danger-line);
    background: var(--color-danger-soft);
  }

  &:disabled {
    cursor: not-allowed;
    opacity: 0.46;
  }
}
</style>
