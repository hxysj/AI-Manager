<template>
  <section class="skill-repository-list">
    <header class="repo-header">
      <button class="repo-button" type="button" @click="$emit('back')">
        <ArrowLeft :size="15" />
        <span class="btn-label">返回</span>
      </button>
      <div class="repo-title-group">
        <h1 class="repo-title-text">Skill 仓库</h1>
        <span class="repo-title-desc">
          {{ repositorySkillGroups.length }} 个 Skill，{{
            repositorySkillItems.length
          }}
          个来源
        </span>
      </div>
      <div class="repo-header-actions">
        <button class="repo-button" type="button" @click="$emit('refresh')">
          <RefreshCw :size="15" />
          <span class="btn-label">刷新</span>
        </button>
        <button
          class="repo-button primary-button"
          type="button"
          @click="$emit('open-manager')"
        >
          <Library :size="15" />
          <span class="btn-label">仓库管理</span>
        </button>
      </div>
    </header>

    <section class="repo-filter-card">
      <label class="filter-field search-field">
        <span class="field-label">搜索</span>
        <div class="search-control">
          <Search :size="15" />
          <input
            v-model.trim="searchQuery"
            class="search-input"
            type="text"
            placeholder="搜索名称、描述或路径"
          />
          <button
            v-if="searchQuery"
            class="search-clear"
            type="button"
            aria-label="清除搜索"
            @click="searchQuery = ''"
          >
            <X :size="13" />
          </button>
        </div>
      </label>

      <label class="filter-field select-field">
        <span class="field-label">仓库</span>
        <select v-model="repositoryFilter" class="select-control">
          <option value="all">全部仓库</option>
          <option
            v-for="repository in repositories"
            :key="repository.id"
            :value="repository.id"
          >
            {{ repository.name }}
          </option>
        </select>
      </label>

      <div class="filter-field status-field">
        <span class="field-label">安装状态</span>
        <div class="segmented-control" role="group" aria-label="安装状态筛选">
          <button
            v-for="item in installFilterOptions"
            :key="item.id"
            class="segment-button"
            :class="{ 'is-active': installFilter === item.id }"
            type="button"
            :aria-pressed="installFilter === item.id"
            @click="installFilter = item.id"
          >
            <span class="btn-label">{{ item.label }}</span>
          </button>
        </div>
      </div>
    </section>

    <div class="repo-result-bar">
      <span class="result-count">
        {{ filteredRepositorySkillItems.length }} /
        {{ repositorySkillGroups.length }} 个 Skill
      </span>
      <span v-if="repositoryErrorCount" class="result-error">
        {{ repositoryErrorCount }} 个仓库访问异常
      </span>
    </div>

    <div v-if="filteredRepositorySkillItems.length" class="repo-grid">
      <article
        v-for="skill in filteredRepositorySkillItems"
        :key="skill.skillKey"
        class="repo-card"
        tabindex="0"
        @click="openSkillDetail(skill)"
        @keydown.enter="openSkillDetail(skill)"
      >
        <div class="card-head">
          <span class="card-name" :title="skill.name">{{ skill.name }}</span>
          <span class="card-status" :class="skillStatusClass(skill)">
            {{ formatRepositorySkillStatus(skill) }}
          </span>
        </div>

        <p class="card-desc" :title="skill.description">
          {{ skill.description || "未提供描述" }}
        </p>

        <div class="card-path" :title="skill.displayPath">
          <FolderOpen :size="13" />
          <span class="path-text">{{ skill.displayPath }}</span>
        </div>

        <div class="card-footer">
          <div class="card-tags">
            <span class="card-tag">
              <Library :size="12" />
              <span class="tag-text"
                >{{ skill.repositorySources.length }} 个仓库</span
              >
            </span>
            <span class="card-tag">
              <GitBranch :size="12" />
              <span class="tag-text">{{
                skill.repositoryBranch || "默认分支"
              }}</span>
            </span>
          </div>

          <div class="card-actions" @click.stop>
            <button
              class="card-action-button"
              type="button"
              @click="openSkillDetail(skill)"
            >
              <Eye :size="14" />
              <span class="btn-label">查看</span>
            </button>
            <button
              class="card-action-button"
              :class="installButtonClass(skill)"
              type="button"
              :disabled="
                isRepositorySkillInstalled(skill) ||
                isRepositorySkillDisabled(skill)
              "
              @click="$emit('install-skill', skill)"
            >
              <Check v-if="isRepositorySkillInstalled(skill)" :size="14" />
              <Download v-else :size="14" />
              <span class="btn-label">{{
                formatRepositorySkillAction(skill)
              }}</span>
            </button>
          </div>
        </div>
      </article>
    </div>

    <div v-else class="repo-empty">
      <span class="empty-title">{{ emptyTitle }}</span>
      <span class="empty-desc">{{ emptyDescription }}</span>
    </div>

    <section
      v-if="repositoryDetailSkill"
      class="detail-backdrop"
      @click.self="closeSkillDetail"
    >
      <div
        class="detail-dialog"
        role="dialog"
        aria-modal="true"
        :aria-label="repositoryDetailSkill.name"
      >
        <header class="detail-header">
          <div class="detail-title-group">
            <div class="detail-brand-icon">
              <FileCode2 :size="18" />
            </div>
            <div class="detail-heading-copy">
              <div class="detail-name-row">
                <h2 class="detail-name">{{ repositoryDetailSkill.name }}</h2>
                <span
                  class="detail-status-pill"
                  :class="skillStatusClass(repositoryDetailSkill)"
                >
                  {{ formatRepositorySkillStatus(repositoryDetailSkill) }}
                </span>
              </div>
              <span class="detail-subtitle">
                {{
                  activeDetailSource?.repositoryName ||
                  repositoryDetailSkill.repositoryName
                }}
                ·
                {{
                  activeDetailSource?.repositoryBranch ||
                  repositoryDetailSkill.repositoryBranch ||
                  "默认分支"
                }}
              </span>
            </div>
          </div>

          <div class="detail-header-actions">
            <div
              v-if="filteredRepositorySkillItems.length > 1"
              class="detail-nav-group"
            >
              <button
                class="detail-icon-button"
                type="button"
                title="上一个 Skill"
                aria-label="上一个 Skill"
                :disabled="!canStepPrev"
                @click="stepDetailSkill(-1)"
              >
                <ChevronLeft :size="16" />
              </button>
              <span class="detail-nav-index">
                {{ detailSkillIndex + 1 }} /
                {{ filteredRepositorySkillItems.length }}
              </span>
              <button
                class="detail-icon-button"
                type="button"
                title="下一个 Skill"
                aria-label="下一个 Skill"
                :disabled="!canStepNext"
                @click="stepDetailSkill(1)"
              >
                <ChevronRight :size="16" />
              </button>
            </div>

            <button
              class="repo-button"
              :class="installButtonClass(repositoryDetailSkill)"
              type="button"
              :disabled="
                isRepositorySkillInstalled(repositoryDetailSkill) ||
                isRepositorySkillDisabled(repositoryDetailSkill)
              "
              @click="$emit('install-skill', activeInstallPayload)"
            >
              <Check
                v-if="isRepositorySkillInstalled(repositoryDetailSkill)"
                :size="15"
              />
              <Download v-else :size="15" />
              <span class="btn-label">{{
                formatRepositorySkillAction(repositoryDetailSkill)
              }}</span>
            </button>

            <button
              class="detail-icon-button"
              type="button"
              title="关闭"
              aria-label="关闭"
              @click="closeSkillDetail"
            >
              <X :size="16" />
            </button>
          </div>
        </header>

        <div class="detail-workspace">
          <aside class="detail-sidebar">
            <section class="meta-card">
              <div class="meta-card-title">简介</div>
              <p class="meta-description">
                {{ repositoryDetailSkill.description || "未提供描述。" }}
              </p>
            </section>

            <section class="meta-card">
              <div class="meta-card-header">
                <span class="meta-card-title">来源仓库</span>
                <span class="meta-count"
                  >{{ repositoryDetailSkill.repositorySources.length }} 个</span
                >
              </div>
              <div class="source-list">
                <button
                  v-for="source in repositoryDetailSkill.repositorySources"
                  :key="source.repositoryId"
                  class="source-item"
                  :class="{
                    'is-active':
                      activeDetailSource?.repositoryId === source.repositoryId
                  }"
                  type="button"
                  :title="source.repositorySource"
                  @click="selectDetailSource(source)"
                >
                  <div class="source-top">
                    <Library :size="13" />
                    <span class="source-name">{{ source.repositoryName }}</span>
                  </div>
                  <span class="source-branch">
                    <GitBranch :size="12" />
                    <span class="branch-text">{{
                      source.repositoryBranch || "默认分支"
                    }}</span>
                  </span>
                </button>
              </div>
            </section>

            <section class="meta-card">
              <div class="meta-card-title">技术信息</div>
              <div class="info-list">
                <div class="info-row">
                  <span class="info-label">入口文件</span>
                  <span class="info-value">{{
                    repositoryDetailSkill.entry || "SKILL.md"
                  }}</span>
                </div>
                <div class="info-row path-info-row">
                  <div class="info-label-row">
                    <span class="info-label">仓库目录</span>
                    <button
                      class="copy-inline-btn"
                      type="button"
                      title="复制路径"
                      @click="
                        copyText(
                          activeDetailSource?.displayPath ||
                            repositoryDetailSkill.displayPath,
                          '目录路径'
                        )
                      "
                    >
                      <Copy :size="12" />
                      <span class="btn-label">复制</span>
                    </button>
                  </div>
                  <span
                    class="info-path-value"
                    :title="
                      activeDetailSource?.displayPath ||
                      repositoryDetailSkill.displayPath
                    "
                  >
                    {{
                      activeDetailSource?.displayPath ||
                      repositoryDetailSkill.displayPath
                    }}
                  </span>
                </div>
              </div>
            </section>

            <section class="meta-card">
              <div class="meta-card-title">标签</div>
              <div class="tag-list">
                <span
                  v-for="tag in repositoryDetailSkill.tags"
                  :key="tag"
                  class="detail-tag"
                >
                  {{ tag }}
                </span>
                <span
                  v-if="!repositoryDetailSkill.tags?.length"
                  class="detail-tag is-empty"
                >
                  暂无标签
                </span>
              </div>
            </section>
          </aside>

          <main class="detail-document">
            <div class="document-toolbar">
              <div class="document-file-title">
                <FileText :size="15" />
                <span class="file-name">{{
                  repositoryDetailSkill.entry || "SKILL.md"
                }}</span>
              </div>
              <div class="document-toolbar-right">
                <div
                  class="view-mode-switch"
                  role="tablist"
                  aria-label="文档查看模式"
                >
                  <button
                    class="mode-btn"
                    :class="{ 'is-active': detailViewMode === 'preview' }"
                    type="button"
                    role="tab"
                    :aria-selected="detailViewMode === 'preview'"
                    @click="detailViewMode = 'preview'"
                  >
                    <span class="btn-label">渲染预览</span>
                  </button>
                  <button
                    class="mode-btn"
                    :class="{ 'is-active': detailViewMode === 'source' }"
                    type="button"
                    role="tab"
                    :aria-selected="detailViewMode === 'source'"
                    @click="detailViewMode = 'source'"
                  >
                    <span class="btn-label">源码</span>
                  </button>
                </div>
                <button
                  class="doc-action-btn"
                  type="button"
                  :disabled="!detailContent || detailContentLoading"
                  @click="copyText(detailContent, 'SKILL.md 内容')"
                >
                  <Copy :size="13" />
                  <span class="btn-label">复制全文</span>
                </button>
              </div>
            </div>

            <div class="document-body">
              <div v-if="detailContentLoading" class="document-state">
                <RefreshCw :size="18" class="is-spinning" />
                <span class="state-text">正在读取 SKILL.md 正文…</span>
              </div>

              <div
                v-else-if="detailContentError"
                class="document-state is-error"
              >
                <span class="state-text">{{ detailContentError }}</span>
                <button
                  class="repo-button"
                  type="button"
                  @click="loadDetailContent"
                >
                  <RefreshCw :size="14" />
                  <span class="btn-label">重试读取</span>
                </button>
              </div>

              <div v-else-if="!detailContent" class="document-state">
                <span class="state-text">未提供详细内容。</span>
              </div>

              <div
                v-else-if="detailViewMode === 'preview'"
                class="document-markdown"
              >
                <MarkdownContent :text="detailContent" />
              </div>

              <pre v-else class="document-source">{{ detailContent }}</pre>
            </div>
          </main>
        </div>
      </div>
    </section>
  </section>
</template>

<script setup>
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue"
import {
  ArrowLeft,
  Check,
  ChevronLeft,
  ChevronRight,
  Copy,
  Download,
  Eye,
  FileCode2,
  FileText,
  FolderOpen,
  GitBranch,
  Library,
  RefreshCw,
  Search,
  X
} from "lucide-vue-next"
import { skillApi } from "@/api"
import MarkdownContent from "@/components/MarkdownContent.vue"
import { createMessage } from "@/utils/message"

const props = defineProps({
  repositories: {
    type: Array,
    default: () => []
  },
  skills: {
    type: Array,
    required: true
  }
})

defineEmits(["back", "install-skill", "open-manager", "refresh"])

const searchQuery = ref("")
const repositoryFilter = ref("all")
const installFilter = ref("all")
const installFilterOptions = [
  { id: "all", label: "全部" },
  { id: "not-installed", label: "未安装" },
  { id: "installed", label: "已安装" }
]
const repositoryDetailSkill = ref(null)
const selectedDetailSourceId = ref("")
const detailViewMode = ref("preview")
const detailContent = ref("")
const detailContentLoading = ref(false)
const detailContentError = ref("")
let detailLoadSeq = 0

const activeDetailSource = computed(() => {
  const skill = repositoryDetailSkill.value
  if (!skill) return null
  return (
    skill.repositorySources.find(
      (source) => source.repositoryId === selectedDetailSourceId.value
    ) ||
    skill.repositorySources[0] ||
    null
  )
})

const activeInstallPayload = computed(() => {
  const skill = repositoryDetailSkill.value
  const source = activeDetailSource.value
  if (!skill) return null
  if (!source) return skill
  return {
    ...skill,
    id: source.id,
    repositoryId: source.repositoryId,
    repositoryName: source.repositoryName,
    repositoryBranch: source.repositoryBranch,
    repositorySource: source.repositorySource,
    skillPath: source.skillPath,
    displayPath: source.displayPath
  }
})

async function loadDetailContent() {
  const skill = repositoryDetailSkill.value
  const source = activeDetailSource.value
  const currentSeq = ++detailLoadSeq
  detailContent.value = ""
  detailContentError.value = ""
  detailContentLoading.value = false
  if (!skill) return
  const repositoryId = source?.repositoryId || skill.repositoryId
  const skillPath = source?.skillPath || skill.skillPath
  detailContentLoading.value = true
  try {
    const result = await skillApi.getSkillContent({ repositoryId, skillPath })
    if (currentSeq === detailLoadSeq) {
      detailContent.value = result.content || ""
    }
  } catch (error) {
    if (currentSeq === detailLoadSeq) {
      detailContentError.value = error.message || String(error)
    }
  } finally {
    if (currentSeq === detailLoadSeq) {
      detailContentLoading.value = false
    }
  }
}

// 仓库列表只保存元数据，打开详情或切换来源仓库时从压缩包读取正文。
watch(
  () => [
    repositoryDetailSkill.value?.skillKey,
    activeDetailSource.value?.repositoryId
  ],
  () => {
    loadDetailContent()
  }
)

function openSkillDetail(skill) {
  repositoryDetailSkill.value = skill
  selectedDetailSourceId.value =
    skill.repositoryId || skill.repositorySources[0]?.repositoryId || ""
  detailViewMode.value = "preview"
}

function closeSkillDetail() {
  repositoryDetailSkill.value = null
  selectedDetailSourceId.value = ""
}

function selectDetailSource(source) {
  selectedDetailSourceId.value = source.repositoryId
}

async function copyText(text, label) {
  if (!text) return
  try {
    await navigator.clipboard.writeText(text)
    createMessage.success(`已复制${label}`)
  } catch {
    createMessage.error("复制失败，请检查剪贴板权限")
  }
}

function handleDetailKeydown(event) {
  if (!repositoryDetailSkill.value) return
  if (event.key === "Escape") {
    event.stopPropagation()
    closeSkillDetail()
  }
}

onMounted(() => {
  document.addEventListener("keydown", handleDetailKeydown, true)
})

onBeforeUnmount(() => {
  document.removeEventListener("keydown", handleDetailKeydown, true)
})

const repositorySkillItems = computed(() => {
  return props.repositories.flatMap((repository) =>
    (Array.isArray(repository.skills) ? repository.skills : []).map(
      (skill) => ({
        ...skill,
        repositoryId: repository.id,
        repositoryName: repository.name,
        repositoryBranch: repository.branch,
        repositorySource: repository.source
      })
    )
  )
})

const repositorySkillGroups = computed(() => {
  const groups = []
  const groupMap = new Map()

  for (const skill of repositorySkillItems.value) {
    const skillKey = skill.name.toLowerCase()
    const source = {
      id: skill.id,
      repositoryId: skill.repositoryId,
      repositoryName: skill.repositoryName,
      repositoryBranch: skill.repositoryBranch,
      repositorySource: skill.repositorySource,
      displayPath: skill.displayPath,
      skillPath: skill.skillPath
    }
    const group = groupMap.get(skillKey)

    if (!group) {
      const nextGroup = {
        ...skill,
        skillKey,
        sources: [source],
        repositorySources: [source]
      }
      groups.push(nextGroup)
      groupMap.set(skillKey, nextGroup)
      continue
    }

    group.sources.push(source)
    if (
      !group.repositorySources.some(
        (repositorySource) =>
          repositorySource.repositoryId === skill.repositoryId
      )
    ) {
      group.repositorySources.push(source)
    }
    group.tags = [...new Set([...(group.tags || []), ...(skill.tags || [])])]
  }

  return groups
})

const repositoryErrorCount = computed(() => {
  return props.repositories.filter(
    (repository) => repository.status === "error"
  ).length
})

const filteredRepositorySkillItems = computed(() => {
  const keyword = searchQuery.value.toLowerCase()

  return repositorySkillGroups.value
    .map((skill) => {
      const matchedSources =
        repositoryFilter.value === "all"
          ? skill.sources
          : skill.sources.filter(
              (source) => source.repositoryId === repositoryFilter.value
            )

      if (!matchedSources.length) return null

      const selectedSource = matchedSources[0]
      return {
        ...skill,
        id: selectedSource.id,
        repositoryId: selectedSource.repositoryId,
        repositoryName: selectedSource.repositoryName,
        repositoryBranch: selectedSource.repositoryBranch,
        repositorySource: selectedSource.repositorySource,
        skillPath: selectedSource.skillPath,
        displayPath: selectedSource.displayPath
      }
    })
    .filter((skill) => {
      if (!skill) return false

      const installed = isRepositorySkillInstalled(skill)
      const searchSource = [
        skill.name,
        skill.description,
        ...skill.sources.map((source) => source.displayPath),
        ...skill.repositorySources.map((source) => source.repositoryName),
        ...(skill.tags || [])
      ]
        .join(" ")
        .toLowerCase()
      const matchKeyword = !keyword || searchSource.includes(keyword)
      const matchInstall =
        installFilter.value === "all" ||
        (installFilter.value === "installed" && installed) ||
        (installFilter.value === "not-installed" && !installed)

      return matchKeyword && matchInstall
    })
})

const detailSkillIndex = computed(() => {
  if (!repositoryDetailSkill.value) return -1
  return filteredRepositorySkillItems.value.findIndex(
    (item) => item.skillKey === repositoryDetailSkill.value.skillKey
  )
})

const canStepPrev = computed(() => detailSkillIndex.value > 0)
const canStepNext = computed(
  () =>
    detailSkillIndex.value >= 0 &&
    detailSkillIndex.value < filteredRepositorySkillItems.value.length - 1
)

function stepDetailSkill(delta) {
  const nextIndex = detailSkillIndex.value + delta
  const target = filteredRepositorySkillItems.value[nextIndex]
  if (target) openSkillDetail(target)
}

const emptyTitle = computed(() => {
  if (!props.repositories.length) return "暂无技能仓库"
  return "没有匹配的 Skill"
})

const emptyDescription = computed(() => {
  if (!props.repositories.length)
    return "进入仓库管理添加 GitHub 仓库后会自动扫描。"
  return "调整搜索内容、仓库或安装状态后再试。"
})

function isRepositorySkillInstalled(skill) {
  return props.skills.some((item) => item.name === skill.name && !item.disabled)
}

function isRepositorySkillDisabled(skill) {
  return props.skills.some((item) => item.name === skill.name && item.disabled)
}

function formatRepositorySkillStatus(skill) {
  if (isRepositorySkillDisabled(skill)) return "已禁用"
  return isRepositorySkillInstalled(skill) ? "已安装" : "未安装"
}

function formatRepositorySkillAction(skill) {
  if (isRepositorySkillDisabled(skill)) return "已禁用"
  return isRepositorySkillInstalled(skill) ? "已安装" : "安装"
}

function skillStatusClass(skill) {
  if (isRepositorySkillDisabled(skill)) return "is-disabled"
  return isRepositorySkillInstalled(skill) ? "is-installed" : "is-available"
}

function installButtonClass(skill) {
  if (isRepositorySkillDisabled(skill)) return "disabled-button"
  if (isRepositorySkillInstalled(skill)) return "installed-button"
  return "primary-button"
}
</script>

<style scoped lang="less">
.skill-repository-list {
  --sr-accent: #2563eb;
  --sr-accent-hover: #1d4ed8;
  --sr-accent-soft: rgba(37, 99, 235, 0.09);
  --sr-accent-border: rgba(37, 99, 235, 0.28);
  --sr-teal: #0d9488;
  --sr-teal-soft: rgba(13, 148, 136, 0.11);
  --sr-teal-border: rgba(13, 148, 136, 0.26);
  --sr-amber: #d97706;
  --sr-amber-soft: rgba(217, 119, 6, 0.11);
  --sr-rose: #e11d48;
  --sr-rose-soft: rgba(225, 29, 72, 0.09);

  position: relative;
  display: flex;
  min-height: 0;
  flex: 1;
  flex-direction: column;
  gap: 14px;
  color: var(--color-text);

  .repo-button {
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    gap: 6px;
    padding: 8px 13px;
    border: 1px solid var(--color-line);
    border-radius: 9px;
    background: var(--color-panel);
    color: var(--color-text);
    font-size: 13px;
    cursor: pointer;
    transition:
      background-color 0.15s ease,
      border-color 0.15s ease,
      color 0.15s ease;

    :deep(.lucide) {
      display: block;
      flex: none;
      transform: translateY(-1px);
    }

    .btn-label {
      line-height: 1;
    }

    &:hover:not(:disabled) {
      border-color: var(--sr-accent-border);
      background: var(--color-panel-soft);
    }

    &:disabled {
      opacity: 0.6;
      cursor: not-allowed;
    }

    &.primary-button {
      border-color: var(--sr-accent);
      background: var(--sr-accent);
      color: #fff;

      &:hover:not(:disabled) {
        border-color: var(--sr-accent-hover);
        background: var(--sr-accent-hover);
      }
    }

    &.installed-button {
      border-color: var(--sr-teal-border);
      background: var(--sr-teal-soft);
      color: var(--sr-teal);
    }

    &.disabled-button {
      border-color: var(--color-line);
      background: var(--color-panel-soft);
      color: var(--color-text-muted);
    }
  }

  .repo-header {
    display: flex;
    flex: none;
    align-items: center;
    gap: 14px;

    .repo-title-group {
      display: flex;
      min-width: 0;
      flex: 1;
      flex-direction: column;
      gap: 3px;

      .repo-title-text {
        margin: 0;
        font-size: 20px;
        line-height: 1.2;
      }

      .repo-title-desc {
        color: var(--color-text-muted);
        font-size: 12px;
      }
    }

    .repo-header-actions {
      display: flex;
      flex: none;
      align-items: center;
      gap: 8px;
    }
  }

  .repo-filter-card {
    display: flex;
    flex: none;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: 12px;
    padding: 12px 14px;
    border: 1px solid var(--color-line);
    border-radius: 12px;
    background: var(--color-panel);

    .filter-field {
      display: flex;
      flex-direction: column;
      gap: 6px;

      .field-label {
        color: var(--color-text-muted);
        font-size: 12px;
        line-height: 1;
      }

      &.search-field {
        min-width: 240px;
        flex: 1;

        .search-control {
          display: flex;
          height: 36px;
          align-items: center;
          gap: 8px;
          padding: 0 10px;
          border: 1px solid var(--color-line);
          border-radius: 8px;
          background: var(--color-panel-soft);
          color: var(--color-text-muted);

          &:focus-within {
            border-color: var(--sr-accent);
            background: var(--color-panel);
          }

          .search-input {
            min-width: 0;
            flex: 1;
            border: none;
            background: transparent;
            color: var(--color-text);
            font-size: 13px;
            outline: none;
          }

          .search-clear {
            display: inline-flex;
            width: 20px;
            height: 20px;
            align-items: center;
            justify-content: center;
            border: none;
            border-radius: 50%;
            background: transparent;
            color: var(--color-text-muted);
            cursor: pointer;

            &:hover {
              background: var(--color-line);
              color: var(--color-text);
            }
          }
        }
      }

      &.select-field {
        width: 190px;

        .select-control {
          height: 36px;
          padding: 0 10px;
          border: 1px solid var(--color-line);
          border-radius: 8px;
          background: var(--color-panel-soft);
          color: var(--color-text);
          font-size: 13px;
          cursor: pointer;
        }
      }

      &.status-field {
        .segmented-control {
          display: flex;
          height: 36px;
          align-items: center;
          gap: 4px;
          padding: 3px;
          border: 1px solid var(--color-line);
          border-radius: 8px;
          background: var(--color-panel-soft);

          .segment-button {
            display: inline-flex;
            height: 100%;
            align-items: center;
            justify-content: center;
            padding: 0 10px;
            border: none;
            border-radius: 6px;
            background: transparent;
            color: var(--color-text-muted);
            font-size: 12px;
            cursor: pointer;

            .btn-label {
              line-height: 1;
            }

            &:hover {
              color: var(--color-text);
            }

            &.is-active {
              background: var(--color-panel);
              color: var(--sr-accent);
              box-shadow: 0 1px 2px rgba(15, 23, 42, 0.08);
            }
          }
        }
      }
    }
  }

  .repo-result-bar {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    font-size: 12px;

    .result-count {
      color: var(--color-text-muted);
    }

    .result-error {
      padding: 3px 8px;
      border-radius: 999px;
      background: var(--sr-rose-soft);
      color: var(--sr-rose);
    }
  }

  .repo-grid {
    display: grid;
    min-height: 0;
    flex: 1;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    align-content: start;
    gap: 12px;
    padding-bottom: 12px;
    overflow-y: auto;

    .repo-card {
      display: flex;
      flex-direction: column;
      gap: 10px;
      padding: 16px 18px;
      border: 1px solid var(--color-line);
      border-radius: 14px;
      background: var(--color-panel);
      cursor: pointer;
      transition:
        border-color 0.15s ease,
        box-shadow 0.15s ease;

      &:hover {
        border-color: var(--sr-accent-border);
        box-shadow: 0 4px 12px rgba(37, 99, 235, 0.06);
      }

      .card-head {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 10px;

        .card-name {
          min-width: 0;
          flex: 1;
          overflow: hidden;
          color: var(--color-text);
          font-size: 15px;
          text-overflow: ellipsis;
          white-space: nowrap;
        }

        .card-status {
          flex: none;
          padding: 4px 9px;
          border-radius: 999px;
          background: var(--color-panel-soft);
          color: var(--color-text-muted);
          font-size: 11px;
          line-height: 1;

          &.is-installed {
            background: var(--sr-teal-soft);
            color: var(--sr-teal);
          }

          &.is-disabled {
            background: var(--sr-amber-soft);
            color: var(--sr-amber);
          }
        }
      }

      .card-desc {
        display: -webkit-box;
        margin: 0;
        overflow: hidden;
        color: var(--color-text-muted);
        font-size: 13px;
        line-height: 1.5;
        -webkit-box-orient: vertical;
        -webkit-line-clamp: 2;
      }

      .card-path {
        display: flex;
        align-items: center;
        gap: 6px;
        color: var(--sr-accent);
        font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
        font-size: 12px;

        :deep(.lucide) {
          display: block;
          flex: none;
          transform: translateY(-1px);
        }

        .path-text {
          min-width: 0;
          overflow: hidden;
          text-overflow: ellipsis;
          white-space: nowrap;
        }
      }

      .card-footer {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 10px;
        margin-top: auto;
        padding-top: 10px;
        border-top: 1px solid var(--color-line);

        .card-tags {
          display: flex;
          min-width: 0;
          flex-wrap: wrap;
          align-items: center;
          gap: 6px;

          .card-tag {
            display: inline-flex;
            align-items: center;
            gap: 4px;
            padding: 4px 8px;
            border-radius: 999px;
            background: var(--color-panel-soft);
            color: var(--color-text-muted);
            font-size: 11px;

            :deep(.lucide) {
              display: block;
              flex: none;
              transform: translateY(-1px);
            }

            .tag-text {
              line-height: 1;
            }
          }
        }

        .card-actions {
          display: flex;
          flex: none;
          align-items: center;
          gap: 8px;

          .card-action-button {
            display: inline-flex;
            align-items: center;
            justify-content: center;
            gap: 5px;
            padding: 7px 11px;
            border: 1px solid var(--color-line);
            border-radius: 8px;
            background: var(--color-panel);
            color: var(--color-text);
            font-size: 12px;
            cursor: pointer;

            :deep(.lucide) {
              display: block;
              flex: none;
              transform: translateY(-1px);
            }

            .btn-label {
              line-height: 1;
            }

            &:hover:not(:disabled) {
              border-color: var(--sr-accent-border);
              background: var(--color-panel-soft);
            }

            &:disabled {
              opacity: 0.65;
              cursor: not-allowed;
            }

            &.primary-button {
              border-color: var(--sr-accent);
              background: var(--sr-accent);
              color: #fff;

              &:hover:not(:disabled) {
                border-color: var(--sr-accent-hover);
                background: var(--sr-accent-hover);
              }
            }

            &.installed-button {
              border-color: var(--sr-teal-border);
              background: var(--sr-teal-soft);
              color: var(--sr-teal);
            }

            &.disabled-button {
              background: var(--color-panel-soft);
              color: var(--color-text-muted);
            }
          }
        }
      }
    }
  }

  .repo-empty {
    display: flex;
    flex: 1;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 8px;
    padding: 40px 24px;
    border: 1px dashed var(--color-line);
    border-radius: 14px;
    background: var(--color-panel);
    text-align: center;

    .empty-title {
      color: var(--color-text);
      font-size: 15px;
    }

    .empty-desc {
      color: var(--color-text-muted);
      font-size: 13px;
    }
  }

  .detail-backdrop {
    position: fixed;
    inset: 0;
    z-index: 60;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 24px;
    background: rgba(15, 23, 42, 0.45);
    backdrop-filter: blur(2px);

    .detail-dialog {
      display: flex;
      width: 980px;
      max-width: calc(100vw - 48px);
      height: 660px;
      max-height: calc(100vh - 48px);
      flex-direction: column;
      border: 1px solid var(--color-line);
      border-radius: 16px;
      background: var(--color-panel);
      box-shadow: 0 20px 50px rgba(15, 23, 42, 0.22);
      overflow: hidden;

      .detail-header {
        display: flex;
        flex: none;
        align-items: center;
        justify-content: space-between;
        gap: 16px;
        padding: 14px 20px;
        border-bottom: 1px solid var(--color-line);
        background: var(--color-panel);

        .detail-title-group {
          display: flex;
          min-width: 0;
          flex: 1;
          align-items: center;
          gap: 12px;

          .detail-brand-icon {
            display: flex;
            width: 38px;
            height: 38px;
            flex: none;
            align-items: center;
            justify-content: center;
            border-radius: 10px;
            background: var(--sr-accent-soft);
            color: var(--sr-accent);
          }

          .detail-heading-copy {
            display: flex;
            min-width: 0;
            flex-direction: column;
            gap: 4px;

            .detail-name-row {
              display: flex;
              align-items: center;
              gap: 8px;

              .detail-name {
                min-width: 0;
                margin: 0;
                overflow: hidden;
                font-size: 16px;
                line-height: 1.2;
                text-overflow: ellipsis;
                white-space: nowrap;
              }

              .detail-status-pill {
                flex: none;
                padding: 4px 9px;
                border-radius: 999px;
                background: var(--color-panel-soft);
                color: var(--color-text-muted);
                font-size: 11px;
                line-height: 1;

                &.is-installed {
                  background: var(--sr-teal-soft);
                  color: var(--sr-teal);
                }

                &.is-disabled {
                  background: var(--sr-amber-soft);
                  color: var(--sr-amber);
                }
              }
            }

            .detail-subtitle {
              color: var(--color-text-muted);
              font-size: 12px;
            }
          }
        }

        .detail-header-actions {
          display: flex;
          flex: none;
          align-items: center;
          gap: 8px;

          .detail-nav-group {
            display: inline-flex;
            align-items: center;
            gap: 4px;
            padding: 2px;
            border: 1px solid var(--color-line);
            border-radius: 9px;
            background: var(--color-panel-soft);

            .detail-nav-index {
              min-width: 44px;
              color: var(--color-text-muted);
              font-size: 12px;
              text-align: center;
            }
          }

          .detail-icon-button {
            display: inline-flex;
            width: 32px;
            height: 32px;
            flex: none;
            align-items: center;
            justify-content: center;
            border: 1px solid var(--color-line);
            border-radius: 8px;
            background: var(--color-panel);
            color: var(--color-text-muted);
            cursor: pointer;

            &:hover:not(:disabled) {
              border-color: var(--sr-accent-border);
              background: var(--color-panel-soft);
              color: var(--color-text);
            }

            &:disabled {
              opacity: 0.45;
              cursor: not-allowed;
            }
          }
        }
      }

      .detail-workspace {
        display: flex;
        min-height: 0;
        flex: 1;
        overflow: hidden;

        .detail-sidebar {
          display: flex;
          width: 288px;
          flex: none;
          flex-direction: column;
          gap: 12px;
          padding: 16px;
          border-right: 1px solid var(--color-line);
          background: var(--color-panel-soft);
          overflow-y: auto;

          .meta-card {
            display: flex;
            flex-direction: column;
            gap: 10px;
            padding: 14px;
            border: 1px solid var(--color-line);
            border-radius: 12px;
            background: var(--color-panel);

            .meta-card-header {
              display: flex;
              align-items: center;
              justify-content: space-between;
              gap: 8px;

              .meta-count {
                color: var(--color-text-muted);
                font-size: 11px;
              }
            }

            .meta-card-title {
              color: var(--color-text-muted);
              font-size: 12px;
              line-height: 1;
            }

            .meta-description {
              margin: 0;
              color: var(--color-text);
              font-size: 13px;
              line-height: 1.6;
            }

            .source-list {
              display: flex;
              flex-direction: column;
              gap: 6px;

              .source-item {
                display: flex;
                flex-direction: column;
                gap: 5px;
                padding: 9px 10px;
                border: 1px solid var(--color-line);
                border-radius: 9px;
                background: var(--color-panel-soft);
                color: var(--color-text);
                text-align: left;
                cursor: pointer;
                transition:
                  border-color 0.15s ease,
                  background-color 0.15s ease;

                &:hover {
                  border-color: var(--sr-accent-border);
                }

                &.is-active {
                  border-color: var(--sr-accent);
                  background: var(--sr-accent-soft);
                  color: var(--sr-accent);
                }

                .source-top {
                  display: flex;
                  align-items: center;
                  gap: 6px;
                  font-size: 12px;

                  :deep(.lucide) {
                    display: block;
                    flex: none;
                    transform: translateY(-1px);
                  }

                  .source-name {
                    min-width: 0;
                    overflow: hidden;
                    text-overflow: ellipsis;
                    white-space: nowrap;
                  }
                }

                .source-branch {
                  display: inline-flex;
                  align-items: center;
                  gap: 4px;
                  color: var(--color-text-muted);
                  font-size: 11px;

                  :deep(.lucide) {
                    display: block;
                    flex: none;
                    transform: translateY(-1px);
                  }

                  .branch-text {
                    line-height: 1;
                  }
                }
              }
            }

            .info-list {
              display: flex;
              flex-direction: column;
              gap: 10px;

              .info-row {
                display: flex;
                align-items: center;
                justify-content: space-between;
                gap: 8px;
                font-size: 12px;

                .info-label {
                  color: var(--color-text-muted);
                }

                .info-value {
                  color: var(--color-text);
                  font-family:
                    ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
                }

                &.path-info-row {
                  flex-direction: column;
                  align-items: stretch;
                  gap: 6px;

                  .info-label-row {
                    display: flex;
                    align-items: center;
                    justify-content: space-between;
                    gap: 8px;

                    .copy-inline-btn {
                      display: inline-flex;
                      align-items: center;
                      gap: 4px;
                      padding: 3px 7px;
                      border: 1px solid var(--color-line);
                      border-radius: 6px;
                      background: var(--color-panel-soft);
                      color: var(--color-text-muted);
                      font-size: 11px;
                      cursor: pointer;

                      :deep(.lucide) {
                        display: block;
                        flex: none;
                        transform: translateY(-1px);
                      }

                      .btn-label {
                        line-height: 1;
                      }

                      &:hover {
                        border-color: var(--sr-accent-border);
                        color: var(--sr-accent);
                      }
                    }
                  }

                  .info-path-value {
                    padding: 7px 9px;
                    border-radius: 7px;
                    background: var(--color-panel-soft);
                    color: var(--color-text);
                    font-family:
                      ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
                    font-size: 11px;
                    line-height: 1.45;
                    word-break: break-all;
                  }
                }
              }
            }

            .tag-list {
              display: flex;
              flex-wrap: wrap;
              gap: 6px;

              .detail-tag {
                padding: 4px 9px;
                border-radius: 999px;
                background: var(--sr-accent-soft);
                color: var(--sr-accent);
                font-size: 11px;
                line-height: 1;

                &.is-empty {
                  background: var(--color-panel-soft);
                  color: var(--color-text-muted);
                }
              }
            }
          }
        }

        .detail-document {
          display: flex;
          min-width: 0;
          min-height: 0;
          flex: 1;
          flex-direction: column;
          background: var(--color-panel);

          .document-toolbar {
            display: flex;
            flex: none;
            align-items: center;
            justify-content: space-between;
            gap: 12px;
            padding: 10px 18px;
            border-bottom: 1px solid var(--color-line);
            background: var(--color-panel);

            .document-file-title {
              display: inline-flex;
              align-items: center;
              gap: 7px;
              color: var(--sr-accent);
              font-size: 13px;

              :deep(.lucide) {
                display: block;
                flex: none;
                transform: translateY(-1px);
              }

              .file-name {
                color: var(--color-text);
                font-family:
                  ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
                line-height: 1;
              }
            }

            .document-toolbar-right {
              display: flex;
              align-items: center;
              gap: 8px;

              .view-mode-switch {
                display: flex;
                align-items: center;
                gap: 3px;
                padding: 2px;
                border: 1px solid var(--color-line);
                border-radius: 8px;
                background: var(--color-panel-soft);

                .mode-btn {
                  display: inline-flex;
                  align-items: center;
                  justify-content: center;
                  padding: 5px 9px;
                  border: none;
                  border-radius: 6px;
                  background: transparent;
                  color: var(--color-text-muted);
                  font-size: 12px;
                  cursor: pointer;

                  .btn-label {
                    line-height: 1;
                  }

                  &:hover {
                    color: var(--color-text);
                  }

                  &.is-active {
                    background: var(--color-panel);
                    color: var(--sr-accent);
                    box-shadow: 0 1px 2px rgba(15, 23, 42, 0.08);
                  }
                }
              }

              .doc-action-btn {
                display: inline-flex;
                align-items: center;
                gap: 5px;
                padding: 6px 10px;
                border: 1px solid var(--color-line);
                border-radius: 8px;
                background: var(--color-panel);
                color: var(--color-text);
                font-size: 12px;
                cursor: pointer;

                :deep(.lucide) {
                  display: block;
                  flex: none;
                  transform: translateY(-1px);
                }

                .btn-label {
                  line-height: 1;
                }

                &:hover:not(:disabled) {
                  border-color: var(--sr-accent-border);
                  color: var(--sr-accent);
                }

                &:disabled {
                  opacity: 0.5;
                  cursor: not-allowed;
                }
              }
            }
          }

          .document-body {
            min-height: 0;
            flex: 1;
            padding: 18px 22px;
            overflow-y: auto;

            .document-state {
              display: flex;
              height: 100%;
              flex-direction: column;
              align-items: center;
              justify-content: center;
              gap: 10px;
              color: var(--color-text-muted);
              font-size: 13px;

              .is-spinning {
                animation: sr-spin 0.9s linear infinite;
              }

              &.is-error {
                color: var(--sr-rose);
              }
            }

            .document-markdown {
              font-size: 13px;
              line-height: 1.7;
            }

            .document-source {
              margin: 0;
              padding: 14px 16px;
              border: 1px solid var(--color-line);
              border-radius: 10px;
              background: var(--color-panel-soft);
              color: var(--color-text);
              font-family:
                ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
              font-size: 12px;
              line-height: 1.6;
              white-space: pre-wrap;
              word-break: break-word;
            }
          }
        }
      }
    }
  }
}

@keyframes sr-spin {
  from {
    transform: rotate(0deg);
  }
  to {
    transform: rotate(360deg);
  }
}
</style>
