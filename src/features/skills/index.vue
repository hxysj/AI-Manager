<template>
  <section class="skills-view">
    <section v-if="viewMode === 'local'" class="skills-view-local-page">
      <header class="skills-view-head">
        <div class="skills-view-title">
          <h1 class="skills-view-title-text">Skills 管理</h1>
          <span
            class="skills-view-title-summary"
            :title="`共 ${skills.length} 个 Skill，已安装 ${totalInstalledCount} 个`"
          >
            {{ totalInstalledCount }}/{{ skills.length }} 已装
          </span>
        </div>
        <div class="skills-view-actions">
          <button
            class="skills-view-button"
            type="button"
            title="Skill 仓库"
            @click="viewMode = 'repository-skills'"
          >
            <Library :size="15" />
            仓库
            <span v-if="skillRepositories.length" class="skills-view-badge">{{
              skillRepositories.length
            }}</span>
          </button>
          <button
            class="skills-view-button"
            type="button"
            title="回收站"
            @click="openTrashView"
          >
            <Trash2 :size="15" />
            回收站
            <span v-if="skillTrashItems.length" class="skills-view-badge">{{
              skillTrashItems.length
            }}</span>
          </button>
          <div class="skills-view-import-wrap" @click.stop>
            <button
              class="skills-view-button"
              type="button"
              :aria-expanded="showImportMenu"
              @click="showImportMenu = !showImportMenu"
            >
              <Download :size="15" />
              导入
              <ChevronDown :size="13" />
            </button>
            <div
              v-if="showImportMenu"
              class="skills-view-import-menu"
              role="menu"
              aria-label="导入 Skill 方式"
            >
              <button
                class="skills-view-import-option"
                type="button"
                role="menuitem"
                @click="triggerImportFromCli"
              >
                <Download :size="15" />
                <span class="skills-view-import-copy">
                  <span class="skills-view-import-label">从 CLI 目录导入</span>
                  <span class="skills-view-import-hint"
                    >扫描本地已有 Skill 并集中管理</span
                  >
                </span>
              </button>
              <button
                class="skills-view-import-option"
                type="button"
                role="menuitem"
                @click="triggerImportFromDirectory"
              >
                <FolderInput :size="15" />
                <span class="skills-view-import-copy">
                  <span class="skills-view-import-label">导入 Skill 目录</span>
                  <span class="skills-view-import-hint"
                    >选择包含 SKILL.md 的目录或多个 Skill 的父目录</span
                  >
                </span>
              </button>
              <button
                class="skills-view-import-option"
                type="button"
                role="menuitem"
                @click="triggerImportFromZip"
              >
                <Archive :size="15" />
                <span class="skills-view-import-copy">
                  <span class="skills-view-import-label">导入 ZIP 压缩包</span>
                  <span class="skills-view-import-hint"
                    >支持一次选择多个 ZIP</span
                  >
                </span>
              </button>
            </div>
          </div>
          <button
            class="skills-view-button"
            type="button"
            title="使用统计"
            @click="$emit('open-usage')"
          >
            <BarChart3 :size="15" />
            统计
          </button>
          <button
            class="skills-view-icon-button"
            type="button"
            title="打开 Skills 目录"
            aria-label="打开 Skills 目录"
            @click="$emit('open-path', paths.skillsDir)"
          >
            <FolderOpen :size="15" />
          </button>
          <button
            class="skills-view-icon-button"
            type="button"
            title="刷新扫描"
            aria-label="刷新扫描"
            @click="$emit('refresh')"
          >
            <RefreshCw :size="15" />
          </button>
          <button
            class="skills-view-button primary"
            type="button"
            title="新建 Skill"
            @click="$emit('create-skill')"
          >
            <Plus :size="15" />
            新建
          </button>
        </div>
      </header>

      <section class="skills-view-filter-card">
        <div class="skills-view-filter-top">
          <label class="skills-view-search-box">
            <Search
              :size="15"
              class="skills-view-search-icon"
              aria-hidden="true"
            />
            <input
              v-model.trim="searchQuery"
              class="skills-view-search-input"
              type="text"
              placeholder="搜索 Skill 名称、描述、标签或来源…"
              aria-label="搜索 Skill"
            />
            <button
              v-if="searchQuery"
              class="skills-view-search-clear"
              type="button"
              aria-label="清除搜索"
              @click="searchQuery = ''"
            >
              <X :size="13" />
            </button>
          </label>
          <div class="skills-view-group-filter">
            <select v-model="groupFilter" class="skills-view-field-control">
              <option value="all">全部分组</option>
              <option value="ungrouped">未分组</option>
              <option
                v-for="group in skillGroupsView"
                :key="group.id"
                :value="group.id"
              >
                {{ group.name }}
              </option>
            </select>
            <button
              class="skills-view-field-button"
              type="button"
              @click="openGroupManageDialog"
            >
              管理
            </button>
          </div>
          <button
            v-if="hasActiveFilters"
            class="skills-view-reset-btn"
            type="button"
            @click="resetFilters"
          >
            重置筛选
          </button>
        </div>
        <div class="skills-view-status-tabs" role="group" aria-label="状态筛选">
          <button
            v-for="tab in statusTabs"
            :key="tab.id"
            class="skills-view-status-tab"
            :class="{
              'skills-view-status-tab--danger':
                tab.id === 'broken-link' && tab.count > 0
            }"
            type="button"
            :aria-pressed="statusFilter === tab.id"
            @click="statusFilter = tab.id"
          >
            <span>{{ tab.label }}</span>
            <span class="skills-view-status-count">{{ tab.count }}</span>
          </button>
          <ThemeSlot
            name="page.accent"
            :context="{ viewId: 'skills', align: 'end' }"
          />
        </div>
      </section>

      <section
        v-if="hasSelectedSkills"
        class="skills-view-batch-card skills-view-batch-card--active"
      >
        <div class="skills-view-batch-info">
          <span class="skills-view-batch-count" data-emphasis>
            已选 {{ selectedSkillIds.length }} 项
          </span>
          <button
            class="skills-view-batch-clear"
            type="button"
            @click="clearSkillSelection"
          >
            取消选择
          </button>
        </div>
        <div class="skills-view-batch-actions">
          <button
            v-if="canBatchInstall"
            class="skills-view-button"
            type="button"
            @click="openInstallDialog(batchInstallSkillIds)"
          >
            <Power :size="15" />
            一键安装
          </button>
          <button
            v-if="canBatchUninstall"
            class="skills-view-button"
            type="button"
            @click="emitBatchAction('uninstall-all', batchUninstallSkillIds)"
          >
            <PowerOff :size="15" />
            一键卸载
          </button>
          <button
            v-if="canBatchDisable"
            class="skills-view-button"
            type="button"
            @click="emitBatchAction('disable', batchDisableSkillIds)"
          >
            <Ban :size="15" />
            一键禁用
          </button>
          <button
            v-if="canBatchEnable"
            class="skills-view-button"
            type="button"
            @click="emitBatchAction('enable', batchEnableSkillIds)"
          >
            <RotateCcw :size="15" />
            一键恢复
          </button>
          <button
            v-if="skillGroupsView.length"
            class="skills-view-button"
            type="button"
            @click="openMoveGroupDialog"
          >
            移动到分组
          </button>
          <button
            v-if="canBatchRemoveFromGroup"
            class="skills-view-button"
            type="button"
            @click="removeSelectedFromGroup"
          >
            移出分组
          </button>
          <div
            v-if="confirmingBatchDelete"
            class="skills-view-delete-confirm"
            role="group"
            aria-label="确认删除选中 Skill"
          >
            <span>移入回收站？</span>
            <button
              class="skills-view-button"
              type="button"
              @click="confirmingBatchDelete = false"
            >
              取消
            </button>
            <button
              class="skills-view-button danger-solid"
              type="button"
              @click="deleteSelectedSkills"
            >
              确认删除
            </button>
          </div>
          <button
            v-else
            class="skills-view-button danger"
            type="button"
            @click="confirmingBatchDelete = true"
          >
            <Trash2 :size="15" />
            删除
          </button>
        </div>
      </section>

      <div v-if="filteredSkills.length" class="skills-view-list-shell">
        <div class="skills-view-list-toolbar">
          <label class="skills-view-check-all">
            <input
              v-model="allFilteredSelected"
              class="skills-view-check-input"
              type="checkbox"
            />
            <span>全选当前列表</span>
          </label>
          <span class="skills-view-result-count">
            显示 {{ filteredSkills.length }} / {{ skills.length }} 个 Skill
          </span>
        </div>
        <div class="skills-view-list">
          <SkillCard
            v-for="skill in filteredSkills"
            :key="skill.id"
            :cli-targets="cliTargets"
            :group-name="skillGroupLabel(skill.id)"
            :selected="selectedSkillIds.includes(skill.id)"
            :skill="skill"
            @toggle-select="toggleSkillSelection(skill.id)"
            @select="$emit('select-skill', skill)"
            @open-source="$emit('open-path', skill.sourcePath)"
            @install="$emit('install-skill', $event)"
            @set-enabled="$emit('set-skill-enabled', $event)"
            @uninstall="$emit('uninstall-skill', $event)"
          />
        </div>
      </div>

      <div v-else class="skills-view-empty">
        <ThemeSlot name="empty.skills" />
        <span data-emphasis class="skills-view-empty-title"
          >没有匹配的 Skill</span
        >
        <span class="skills-view-empty-desc">
          可以先在本地 skills 目录创建 Skill，或者调整搜索条件。
        </span>
        <button
          v-if="hasActiveFilters"
          class="skills-view-button"
          type="button"
          @click="resetFilters"
        >
          重置筛选条件
        </button>
      </div>
    </section>

    <section v-else-if="viewMode === 'trash'" class="skills-view-trash-page">
      <header class="skills-view-head">
        <button
          class="skills-view-back"
          type="button"
          @click="viewMode = 'local'"
        >
          <ArrowLeft :size="16" />
          返回
        </button>
        <div class="skills-view-title skills-view-title-wide">
          <h1 class="skills-view-title-text">Skill 回收站</h1>
        </div>
        <div class="skills-view-actions">
          <button
            class="skills-view-button"
            type="button"
            @click="openTrashView"
          >
            <RefreshCw :size="16" />
            刷新
          </button>
        </div>
      </header>

      <section class="skills-view-batch-card">
        <label class="skills-view-check-all">
          <input
            v-model="allTrashSelected"
            class="skills-view-check-input"
            type="checkbox"
          />
          <span
            >已选 {{ selectedTrashIds.length }} /
            {{ skillTrashItems.length }}</span
          >
        </label>
        <div class="skills-view-batch-actions">
          <button
            class="skills-view-button"
            type="button"
            :disabled="!selectedTrashIds.length"
            @click="restoreSelectedTrash"
          >
            <RotateCcw :size="16" />
            一键恢复
          </button>
          <button
            class="skills-view-button danger"
            type="button"
            :disabled="!selectedTrashIds.length"
            @click="purgeSelectedTrash"
          >
            <Trash2 :size="16" />
            永久删除
          </button>
        </div>
      </section>

      <div v-if="skillTrashItems.length" class="skills-view-list">
        <article
          v-for="item in skillTrashItems"
          :key="item.id"
          class="skills-view-trash-item"
        >
          <label class="skills-view-trash-check">
            <input
              v-model="selectedTrashIds"
              class="skills-view-check-input"
              type="checkbox"
              :value="item.id"
            />
          </label>
          <div class="skills-view-trash-main">
            <span data-emphasis class="skills-view-trash-name">{{
              item.name
            }}</span>
            <span class="skills-view-trash-path" :title="item.sourcePath">
              {{ item.sourcePath }}
            </span>
          </div>
          <div class="skills-view-trash-meta">
            <span>删除：{{ formatDateTime(item.deletedAt) }}</span>
            <span>过期：{{ formatDateTime(item.expiresAt) }}</span>
          </div>
        </article>
      </div>

      <div v-else class="skills-view-empty">
        <span data-emphasis class="skills-view-empty-title">回收站为空</span>
        <span class="skills-view-empty-desc">
          删除的 Skill 会保留 10 天，过期后自动清理。
        </span>
      </div>
    </section>

    <SkillRepositoryList
      v-else-if="viewMode === 'repository-skills'"
      :repositories="skillRepositories"
      :skills="skills"
      @back="viewMode = 'local'"
      @install-skill="installRepositorySkill"
      @open-manager="viewMode = 'repositories'"
      @refresh="$emit('refresh')"
    />

    <SkillRepositoryManager
      v-else
      :repositories="skillRepositories"
      @add-repository="$emit('add-skill-repository', $event)"
      @back="viewMode = 'repository-skills'"
      @refresh-all="refreshAllRepositories"
      @refresh-repository="refreshRepository"
      @remove-repository="removeRepository"
    />

    <BaseModal
      v-if="showMoveGroupDialog"
      class="skills-view-move-modal"
      title="移动到分组"
      @close="closeMoveGroupDialog"
    >
      <form class="skills-view-move-form" @submit.prevent="moveSelectedToGroup">
        <div class="skills-view-move-selection">
          <span class="skills-view-move-selection-icon">
            <FolderInput :size="18" />
          </span>
          <div class="skills-view-move-selection-main">
            <span data-emphasis class="skills-view-move-selection-title">
              已选择 {{ selectedSkillIds.length }} 个 Skill
            </span>
            <span
              class="skills-view-move-selection-names"
              :title="selectedSkillNames.join('、')"
            >
              {{ moveSkillPreview }}
            </span>
          </div>
        </div>
        <section
          class="skills-view-move-targets"
          aria-labelledby="skills-view-move-target-title"
        >
          <h3
            id="skills-view-move-target-title"
            class="skills-view-move-target-title"
          >
            选择目标分组
          </h3>
          <div class="skills-view-move-target-list">
            <label
              v-for="group in skillGroupsView"
              :key="group.id"
              class="skills-view-move-target"
              :class="{ active: moveGroupId === group.id }"
            >
              <input
                v-model="moveGroupId"
                type="radio"
                name="skill-move-target"
                :value="group.id"
              />
              <span class="skills-view-move-radio">
                <Check v-if="moveGroupId === group.id" :size="13" />
              </span>
              <span class="skills-view-move-target-main">
                <span
                  data-emphasis
                  class="skills-view-move-target-name"
                  :title="group.name"
                >
                  <Folder :size="15" />
                  {{ group.name }}
                </span>
                <span class="skills-view-move-target-meta">
                  {{ group.skills.length }} 个 Skill
                  <template v-if="group.missingCount">
                    · {{ group.missingCount }} 项未找到
                  </template>
                </span>
              </span>
              <span
                v-if="moveGroupAddedCount(group)"
                class="skills-view-move-target-change"
                :title="`将新增 ${moveGroupAddedCount(group)} 个 Skill`"
              >
                +{{ moveGroupAddedCount(group) }}
              </span>
            </label>
          </div>
        </section>
        <footer class="skills-view-dialog-actions">
          <span class="skills-view-move-current-target">
            目标：{{ moveTargetGroup?.name || "未选择分组" }}
          </span>
          <button
            class="skills-view-dialog-button"
            type="button"
            @click="closeMoveGroupDialog"
          >
            取消
          </button>
          <button
            class="skills-view-dialog-button primary"
            type="submit"
            :disabled="!moveGroupId"
          >
            <FolderInput :size="15" />
            移动
          </button>
        </footer>
      </form>
    </BaseModal>

    <BaseModal
      v-if="showGroupManageDialog"
      class="skills-view-group-modal"
      title="分组管理"
      :description="`共 ${skillGroupsView.length} 个分组 · 可直接创建分组并批量调整分组成员`"
      @close="closeGroupManageDialog"
    >
      <section class="skills-view-group-manage">
        <aside class="skills-view-group-sidebar">
          <form
            class="skills-view-group-create"
            @submit.prevent="createManagedGroup"
          >
            <div class="skills-view-group-create-row">
              <label class="skills-view-group-create-field">
                <span class="skills-view-sr-only">新建分组名称</span>
                <input
                  v-model.trim="groupName"
                  class="skills-view-dialog-control"
                  type="text"
                  placeholder="输入新分组名称，回车创建…"
                />
              </label>
              <button
                class="skills-view-dialog-button primary skills-view-group-create-button"
                type="submit"
                :disabled="!groupName.trim() || isDuplicateGroupName"
                :title="isDuplicateGroupName ? '分组名称已存在' : '创建分组'"
              >
                <Plus :size="15" />
                创建
              </button>
            </div>
            <p
              v-if="isDuplicateGroupName"
              class="skills-view-group-create-error"
            >
              分组“{{ groupName.trim() }}”已存在
            </p>
          </form>

          <div class="skills-view-group-list">
            <article
              v-for="group in skillGroupsView"
              :key="group.id"
              class="skills-view-group-manage-item"
              :class="{
                active: activeManageGroupId === group.id,
                editing: editingGroupId === group.id,
                deleting: deletingGroupId === group.id
              }"
              @click="selectManageGroup(group.id)"
            >
              <form
                v-if="editingGroupId === group.id"
                class="skills-view-group-edit"
                @submit.prevent="renameGroup(group)"
                @click.stop
              >
                <input
                  :ref="setGroupRenameInput"
                  v-model="groupRenameDraft"
                  class="skills-view-dialog-control"
                  type="text"
                  aria-label="分组名称"
                  @keydown.esc.prevent="cancelRenameGroup"
                />
                <div class="skills-view-group-manage-actions">
                  <button
                    class="skills-view-group-icon-button"
                    type="button"
                    title="取消重命名"
                    aria-label="取消重命名"
                    @click="cancelRenameGroup"
                  >
                    <X :size="15" />
                  </button>
                  <button
                    class="skills-view-group-icon-button primary"
                    type="submit"
                    title="保存名称"
                    aria-label="保存名称"
                    :disabled="!canRenameGroup(group)"
                  >
                    <Check :size="15" />
                  </button>
                </div>
              </form>
              <div
                v-else-if="deletingGroupId === group.id"
                class="skills-view-group-delete-confirm"
                role="group"
                :aria-label="`确认删除分组 ${group.name}`"
                @click.stop
              >
                <span class="skills-view-group-delete-text" :title="group.name">
                  删除“{{ group.name }}”？
                </span>
                <div class="skills-view-group-delete-buttons">
                  <button
                    class="skills-view-group-confirm-button"
                    type="button"
                    @click="cancelRemoveGroup"
                  >
                    取消
                  </button>
                  <button
                    class="skills-view-group-confirm-button danger"
                    type="button"
                    @click="confirmRemoveGroup(group)"
                  >
                    确认
                  </button>
                </div>
              </div>
              <template v-else>
                <div class="skills-view-group-manage-main">
                  <div class="skills-view-group-name-row">
                    <Folder :size="15" />
                    <span data-emphasis :title="group.name">{{
                      group.name
                    }}</span>
                  </div>
                  <div class="skills-view-group-manage-meta">
                    <span>{{ group.skills.length }} 个 Skill</span>
                    <span
                      v-if="group.missingCount"
                      class="skills-view-group-missing"
                    >
                      {{ group.missingCount }} 项失效
                    </span>
                  </div>
                </div>
                <div class="skills-view-group-manage-actions" @click.stop>
                  <button
                    class="skills-view-group-icon-button"
                    type="button"
                    title="重命名"
                    aria-label="重命名"
                    @click="startRenameGroup(group)"
                  >
                    <Pencil :size="14" />
                  </button>
                  <button
                    class="skills-view-group-icon-button danger"
                    type="button"
                    title="删除分组"
                    aria-label="删除分组"
                    @click="requestRemoveGroup(group)"
                  >
                    <Trash2 :size="14" />
                  </button>
                </div>
              </template>
            </article>

            <div
              v-if="!skillGroupsView.length"
              class="skills-view-dialog-empty skills-view-group-empty"
            >
              <Folder :size="22" />
              <span>暂无分组</span>
              <small>在上方输入名称即可创建第一个分组</small>
            </div>
          </div>
        </aside>

        <section class="skills-view-group-detail">
          <template v-if="activeManageGroup">
            <header class="skills-view-group-detail-head">
              <div class="skills-view-group-detail-title">
                <h3 :title="activeManageGroup.name">
                  {{ activeManageGroup.name }}
                </h3>
                <span class="skills-view-group-detail-count">
                  已选 {{ manageGroupDraftIds.length }} / {{ skills.length }} 个
                </span>
              </div>
              <div class="skills-view-group-detail-tools">
                <button
                  class="skills-view-group-tool-btn"
                  type="button"
                  :title="`复制分组 ID：${activeManageGroup.id}`"
                  @click="copyGroupId(activeManageGroup)"
                >
                  <Copy :size="13" />
                  复制 ID
                </button>
                <button
                  class="skills-view-group-tool-btn"
                  type="button"
                  title="关闭弹窗并在主列表筛选该分组"
                  @click="filterByManagedGroup(activeManageGroup.id)"
                >
                  <ListFilter :size="13" />
                  列表筛选
                </button>
              </div>
            </header>

            <div class="skills-view-group-member-bar">
              <label
                class="skills-view-search-box skills-view-group-member-search"
              >
                <Search :size="14" aria-hidden="true" />
                <input
                  v-model.trim="manageMemberSearch"
                  class="skills-view-search-input"
                  type="text"
                  placeholder="搜索 Skill 名称或描述…"
                  aria-label="搜索待分配 Skill"
                />
                <button
                  v-if="manageMemberSearch"
                  class="skills-view-search-clear"
                  type="button"
                  aria-label="清除搜索"
                  @click="manageMemberSearch = ''"
                >
                  <X :size="13" />
                </button>
              </label>
              <div
                class="skills-view-group-member-tabs"
                role="group"
                aria-label="成员范围筛选"
              >
                <button
                  v-for="tab in manageMemberTabs"
                  :key="tab.id"
                  class="skills-view-group-member-tab"
                  type="button"
                  :aria-pressed="manageMemberScope === tab.id"
                  @click="manageMemberScope = tab.id"
                >
                  {{ tab.label }}
                  <span>{{ tab.count }}</span>
                </button>
              </div>
            </div>

            <div class="skills-view-group-member-list">
              <label
                v-for="skill in filteredManageMembers"
                :key="skill.id"
                class="skills-view-group-member-row"
                :class="{
                  selected: manageGroupDraftIdSet.has(skill.id)
                }"
              >
                <input
                  class="skills-view-check-input"
                  type="checkbox"
                  :checked="manageGroupDraftIdSet.has(skill.id)"
                  @change="toggleManageMember(skill.id)"
                />
                <div class="skills-view-group-member-main">
                  <div class="skills-view-group-member-top">
                    <span class="skills-view-group-member-name" data-emphasis>
                      {{ skill.name }}
                    </span>
                    <span
                      v-if="otherGroupNameForSkill(skill.id)"
                      class="skills-view-group-member-other"
                      :title="`当前归属于「${otherGroupNameForSkill(skill.id)}」，勾选并保存后将移入本组`"
                    >
                      当前在：{{ otherGroupNameForSkill(skill.id) }}
                    </span>
                  </div>
                  <span class="skills-view-group-member-desc">
                    {{ skill.description || "未提供描述" }}
                  </span>
                </div>
              </label>

              <div
                v-if="!filteredManageMembers.length"
                class="skills-view-dialog-empty skills-view-group-empty"
              >
                <span>{{
                  manageMemberSearch
                    ? "没有匹配的 Skill"
                    : manageMemberScope === "in-group"
                      ? "该分组暂无 Skill，可切到「全部」或「未分组」勾选添加"
                      : "暂无可分配的 Skill"
                }}</span>
              </div>
            </div>

            <footer class="skills-view-group-detail-footer">
              <div class="skills-view-group-change-summary">
                <template v-if="hasManageGroupChanges">
                  <span
                    v-if="manageGroupDiff.added.length"
                    class="change-added"
                  >
                    +{{ manageGroupDiff.added.length }} 新增
                  </span>
                  <span
                    v-if="manageGroupDiff.removed.length"
                    class="change-removed"
                  >
                    -{{ manageGroupDiff.removed.length }} 移出
                  </span>
                  <span
                    v-if="manageGroupDiff.transferredCount"
                    class="change-transfer"
                  >
                    （含 {{ manageGroupDiff.transferredCount }} 项跨组迁入）
                  </span>
                  <span
                    v-if="
                      !manageGroupDiff.added.length &&
                      !manageGroupDiff.removed.length &&
                      activeManageGroup.missingCount
                    "
                    class="change-transfer"
                  >
                    可清理 {{ activeManageGroup.missingCount }} 项失效记录
                  </span>
                </template>
                <span v-else class="change-idle">
                  勾选右侧列表即可批量管理分组成员
                </span>
              </div>
              <div class="skills-view-dialog-actions">
                <button
                  v-if="hasManageGroupChanges"
                  class="skills-view-dialog-button"
                  type="button"
                  @click="resetManageGroupDraft"
                >
                  还原
                </button>
                <button
                  class="skills-view-dialog-button primary"
                  type="button"
                  :disabled="!hasManageGroupChanges"
                  @click="saveManageGroupMembers"
                >
                  <Check :size="15" />
                  保存成员
                </button>
              </div>
            </footer>
          </template>
          <div
            v-else
            class="skills-view-dialog-empty skills-view-group-detail-empty"
          >
            <Folder :size="28" />
            <span data-emphasis>选择或创建一个分组</span>
            <small>选中左侧分组后，可在此直接搜索并勾选分配 Skill 成员</small>
          </div>
        </section>
      </section>
    </BaseModal>

    <BaseModal
      v-if="installDialog"
      class="skills-view-install-modal"
      width="520px"
      title="选择安装目标 CLI"
      @close="closeInstallDialog"
    >
      <form
        class="skills-view-install-form"
        @submit.prevent="submitInstallTargets"
      >
        <div class="skills-view-install-toolbar">
          <label class="skills-view-check-all">
            <input
              v-model="allInstallTargetsSelected"
              class="skills-view-check-input"
              type="checkbox"
            />
            <span>全部 CLI</span>
          </label>
          <span class="skills-view-install-count">
            已选 {{ selectedInstallTargetIds.length }} /
            {{ installedCliTargets.length }}
          </span>
        </div>

        <div v-if="installedCliTargets.length" class="skills-view-install-grid">
          <label
            v-for="cli in installedCliTargets"
            :key="cli.id"
            class="skills-view-install-card"
            :class="{
              'skills-view-install-card--selected':
                selectedInstallTargetIds.includes(cli.id)
            }"
          >
            <input
              v-model="selectedInstallTargetIds"
              class="skills-view-install-checkbox"
              type="checkbox"
              :value="cli.id"
            />
            <span class="skills-view-install-icon-wrap" aria-hidden="true">
              <AiIcon
                v-if="cli.icon"
                class="skills-view-install-icon"
                :name="cli.icon"
                :alt="`${cli.name} 图标`"
              />
              <span v-else class="skills-view-install-fallback">
                {{ cli.name.slice(0, 1) }}
              </span>
            </span>
            <span class="skills-view-install-meta">
              <span class="skills-view-install-name">{{ cli.name }}</span>
              <span
                v-if="cli.isSharedSkillsDir && cli.sharedWithNames?.length"
                class="skills-view-install-shared"
                :title="cli.canonicalSkillsPath || cli.skillsPath"
              >
                共享：{{ cli.sharedWithNames.join("、") }}
              </span>
            </span>
            <span class="skills-view-install-check" aria-hidden="true">
              <Check
                v-if="selectedInstallTargetIds.includes(cli.id)"
                :size="12"
              />
            </span>
          </label>
        </div>
        <div v-else class="skills-view-dialog-empty">
          当前没有可安装的 CLI。
        </div>
        <footer class="skills-view-dialog-actions">
          <button
            class="skills-view-dialog-button"
            type="button"
            @click="closeInstallDialog"
          >
            取消
          </button>
          <button
            class="skills-view-dialog-button primary"
            type="submit"
            :disabled="!selectedInstallTargetIds.length"
          >
            {{
              selectedInstallTargetIds.length
                ? `确认安装（${selectedInstallTargetIds.length}）`
                : "确认安装"
            }}
          </button>
        </footer>
      </form>
    </BaseModal>
  </section>
</template>

<script setup>
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue"
import ThemeSlot from "@/components/ThemeSlot.vue"
import {
  ArrowLeft,
  Archive,
  Ban,
  BarChart3,
  Check,
  ChevronDown,
  Copy,
  Download,
  Folder,
  FolderInput,
  FolderOpen,
  Library,
  ListFilter,
  Pencil,
  Plus,
  Power,
  PowerOff,
  RefreshCw,
  RotateCcw,
  Search,
  Trash2,
  X
} from "lucide-vue-next"
import AiIcon from "@/components/AiIcon.vue"
import BaseModal from "@/components/BaseModal.vue"
import SkillCard from "./components/SkillCard.vue"
import SkillRepositoryList from "./components/SkillRepositoryList.vue"
import SkillRepositoryManager from "./components/SkillRepositoryManager.vue"
import { formatDateTime } from "@/utils/formatters"
import { createMessage } from "@/utils/message"

const props = defineProps({
  cliTargets: {
    type: Array,
    required: true
  },
  paths: {
    type: Object,
    required: true
  },
  skillGroups: {
    type: Array,
    default: () => []
  },
  skillRepositories: {
    type: Array,
    default: () => []
  },
  skillTrashItems: {
    type: Array,
    default: () => []
  },
  skills: {
    type: Array,
    required: true
  }
})

const emit = defineEmits([
  "add-skill-repository",
  "batch-skill-action",
  "create-skill",
  "delete-skills",
  "import-directory-skill",
  "import-skills",
  "import-zip-skill",
  "install-repository-skill",
  "install-skill",
  "open-path",
  "open-usage",
  "refresh",
  "refresh-skill-repository",
  "remove-skill-group-items",
  "remove-skill-group",
  "remove-skill-repository",
  "restore-skill-trash",
  "save-skill-group",
  "select-skill",
  "set-skill-enabled",
  "show-skill-trash",
  "purge-skill-trash",
  "uninstall-skill"
])

const viewMode = ref("local")
const searchQuery = ref("")
const statusFilter = ref("installed")
const groupFilter = ref("all")
const selectedSkillIds = ref([])
const showImportMenu = ref(false)
const confirmingBatchDelete = ref(false)
const selectedTrashIds = ref([])
const showMoveGroupDialog = ref(false)
const showGroupManageDialog = ref(false)
const groupName = ref("")
const pendingCreatedGroupName = ref("")
const activeManageGroupId = ref("")
const manageGroupDraftIds = ref([])
const manageMemberSearch = ref("")
const manageMemberScope = ref("all")
const moveGroupId = ref("")
const editingGroupId = ref("")
const deletingGroupId = ref("")
const groupRenameDraft = ref("")
const groupRenameInput = ref(null)
const installDialog = ref(null)
const selectedInstallTargetIds = ref([])

const skillById = computed(() => {
  return new Map(props.skills.map((skill) => [skill.id, skill]))
})

const installedCliTargets = computed(() => {
  return props.cliTargets.filter(
    (cli) => cli.installed && Boolean(cli.skillsPath)
  )
})

const selectedSkillNames = computed(() => {
  return selectedSkillIds.value
    .map((skillId) => skillById.value.get(skillId)?.name)
    .filter(Boolean)
})

// 名称摘要限制为三项，避免大量选择撑开弹窗。
const moveSkillPreview = computed(() => {
  const visibleNames = selectedSkillNames.value.slice(0, 3)
  const remainingCount = selectedSkillNames.value.length - visibleNames.length

  if (!visibleNames.length) {
    return "未选择 Skill"
  }

  return `${visibleNames.join("、")}${remainingCount > 0 ? ` 等 ${selectedSkillNames.value.length} 个` : ""}`
})

const selectedSkills = computed(() => {
  return selectedSkillIds.value
    .map((skillId) => skillById.value.get(skillId))
    .filter(Boolean)
})

const hasSelectedSkills = computed(() => {
  return Boolean(selectedSkills.value.length)
})

const batchInstallSkillIds = computed(() => {
  return selectedSkills.value
    .filter((skill) => !skill.disabled && hasInstallableTarget(skill))
    .map((skill) => skill.id)
})

const batchUninstallSkillIds = computed(() => {
  return selectedSkills.value
    .filter((skill) => hasInstalledTarget(skill))
    .map((skill) => skill.id)
})

const batchDisableSkillIds = computed(() => {
  return selectedSkills.value
    .filter((skill) => !skill.disabled)
    .map((skill) => skill.id)
})

const batchEnableSkillIds = computed(() => {
  return selectedSkills.value
    .filter((skill) => skill.disabled)
    .map((skill) => skill.id)
})

const canBatchInstall = computed(() => {
  return Boolean(batchInstallSkillIds.value.length)
})

const canBatchUninstall = computed(() => {
  return Boolean(batchUninstallSkillIds.value.length)
})

const canBatchDisable = computed(() => {
  return Boolean(batchDisableSkillIds.value.length)
})

const canBatchEnable = computed(() => {
  return Boolean(batchEnableSkillIds.value.length)
})

const canBatchRemoveFromGroup = computed(() => {
  return selectedSkills.value.some((skill) =>
    skillGroupBySkillId.value.has(skill.id)
  )
})

const skillGroupBySkillId = computed(() => {
  const groupMap = new Map()

  for (const group of props.skillGroups) {
    for (const skillId of group.skillIds || []) {
      groupMap.set(skillId, group)
    }
  }

  return groupMap
})

const totalInstalledCount = computed(() => {
  return props.skills.filter((skill) => skill.status === "installed").length
})

const hasActiveFilters = computed(() => {
  return Boolean(
    searchQuery.value ||
    statusFilter.value !== "installed" ||
    groupFilter.value !== "all"
  )
})

const baseFilteredSkills = computed(() => {
  const keyword = searchQuery.value.toLowerCase()

  return props.skills.filter((skill) => {
    const group = skillGroupBySkillId.value.get(skill.id)
    const matchGroup =
      groupFilter.value === "all" ||
      (groupFilter.value === "ungrouped" && !group) ||
      group?.id === groupFilter.value
    const searchSource = [
      skill.name,
      skill.description,
      skill.repoName,
      ...(skill.tags || [])
    ]
      .join(" ")
      .toLowerCase()
    const matchKeyword = !keyword || searchSource.includes(keyword)

    return matchGroup && matchKeyword
  })
})

const statusTabs = computed(() => {
  const counts = {
    all: baseFilteredSkills.value.length,
    installed: 0,
    "not-installed": 0,
    "broken-link": 0,
    disabled: 0
  }
  for (const skill of baseFilteredSkills.value) {
    if (skill.status in counts) {
      counts[skill.status] += 1
    }
  }
  return [
    { id: "all", label: "全部", count: counts.all },
    { id: "installed", label: "已安装", count: counts.installed },
    { id: "not-installed", label: "未安装", count: counts["not-installed"] },
    { id: "broken-link", label: "链接损坏", count: counts["broken-link"] },
    { id: "disabled", label: "不可用", count: counts.disabled }
  ]
})

const filteredSkills = computed(() => {
  if (statusFilter.value === "all") return baseFilteredSkills.value
  return baseFilteredSkills.value.filter(
    (skill) => skill.status === statusFilter.value
  )
})

const skillGroupsView = computed(() => {
  return props.skillGroups.map((group) => {
    const skills = (group.skillIds || [])
      .map((skillId) => skillById.value.get(skillId))
      .filter(Boolean)

    return {
      ...group,
      skills,
      missingCount: Math.max(0, (group.skillIds || []).length - skills.length),
      skillNames: skills.map((skill) => skill.name)
    }
  })
})

// 底部始终同步当前选中的目标分组。
const moveTargetGroup = computed(() => {
  return skillGroupsView.value.find((group) => group.id === moveGroupId.value)
})

const isDuplicateGroupName = computed(() => {
  const nextName = groupName.value.trim()
  if (!nextName) return false
  return props.skillGroups.some((group) => group.name === nextName)
})

const activeManageGroup = computed(() => {
  return (
    skillGroupsView.value.find(
      (group) => group.id === activeManageGroupId.value
    ) || null
  )
})

const manageGroupDraftIdSet = computed(() => {
  return new Set(manageGroupDraftIds.value)
})

const manageGroupOriginalIds = computed(() => {
  if (!activeManageGroup.value) return []
  return activeManageGroup.value.skills.map((skill) => skill.id)
})

const manageGroupDiff = computed(() => {
  const originalSet = new Set(manageGroupOriginalIds.value)
  const draftSet = manageGroupDraftIdSet.value
  const added = manageGroupDraftIds.value.filter((id) => !originalSet.has(id))
  const removed = manageGroupOriginalIds.value.filter((id) => !draftSet.has(id))
  const transferredCount = added.filter((id) => {
    const owner = skillGroupBySkillId.value.get(id)
    return Boolean(owner && owner.id !== activeManageGroupId.value)
  }).length
  return { added, removed, transferredCount }
})

const hasManageGroupChanges = computed(() => {
  if (!activeManageGroup.value) return false
  return Boolean(
    manageGroupDiff.value.added.length ||
    manageGroupDiff.value.removed.length ||
    activeManageGroup.value.missingCount
  )
})

const manageMemberTabs = computed(() => {
  const inGroupCount = manageGroupDraftIds.value.length
  const ungroupedCount = props.skills.filter((skill) => {
    const owner = skillGroupBySkillId.value.get(skill.id)
    return !owner && !manageGroupDraftIdSet.value.has(skill.id)
  }).length
  return [
    { id: "all", label: "全部", count: props.skills.length },
    { id: "in-group", label: "组内", count: inGroupCount },
    { id: "ungrouped", label: "未分组", count: ungroupedCount }
  ]
})

const filteredManageMembers = computed(() => {
  const keyword = manageMemberSearch.value.trim().toLowerCase()
  const draftSet = manageGroupDraftIdSet.value
  return props.skills
    .filter((skill) => {
      if (manageMemberScope.value === "in-group" && !draftSet.has(skill.id)) {
        return false
      }
      if (manageMemberScope.value === "ungrouped") {
        const owner = skillGroupBySkillId.value.get(skill.id)
        if (owner || draftSet.has(skill.id)) return false
      }
      if (!keyword) return true
      const haystack = [
        skill.name,
        skill.description,
        skill.repoName,
        ...(skill.tags || [])
      ]
        .join(" ")
        .toLowerCase()
      return haystack.includes(keyword)
    })
    .sort((left, right) => {
      const leftSelected = draftSet.has(left.id) ? 0 : 1
      const rightSelected = draftSet.has(right.id) ? 0 : 1
      if (leftSelected !== rightSelected) return leftSelected - rightSelected
      return left.name.localeCompare(right.name, "zh-CN")
    })
})

const allFilteredSelected = computed({
  get() {
    return Boolean(
      filteredSkills.value.length &&
      filteredSkills.value.every((skill) =>
        selectedSkillIds.value.includes(skill.id)
      )
    )
  },
  set(checked) {
    selectedSkillIds.value = checked
      ? filteredSkills.value.map((skill) => skill.id)
      : []
  }
})

const allTrashSelected = computed({
  get() {
    return Boolean(
      props.skillTrashItems.length &&
      props.skillTrashItems.every((item) =>
        selectedTrashIds.value.includes(item.id)
      )
    )
  },
  set(checked) {
    selectedTrashIds.value = checked
      ? props.skillTrashItems.map((item) => item.id)
      : []
  }
})

const allInstallTargetsSelected = computed({
  get() {
    return Boolean(
      installedCliTargets.value.length &&
      installedCliTargets.value.every((cli) =>
        selectedInstallTargetIds.value.includes(cli.id)
      )
    )
  },
  set(checked) {
    selectedInstallTargetIds.value = checked
      ? installedCliTargets.value.map((cli) => cli.id)
      : []
  }
})

watch(filteredSkills, (skills) => {
  const visibleIds = new Set(skills.map((skill) => skill.id))

  selectedSkillIds.value = selectedSkillIds.value.filter((skillId) =>
    visibleIds.has(skillId)
  )
})

watch(selectedSkillIds, () => {
  confirmingBatchDelete.value = false
})

function handleDocumentClick() {
  showImportMenu.value = false
}
function handleDocumentKeydown(event) {
  if (event.key === "Escape") showImportMenu.value = false
}
onMounted(() => {
  document.addEventListener("click", handleDocumentClick)
  document.addEventListener("keydown", handleDocumentKeydown)
})
onBeforeUnmount(() => {
  document.removeEventListener("click", handleDocumentClick)
  document.removeEventListener("keydown", handleDocumentKeydown)
})

watch(
  () => props.skillTrashItems,
  (items) => {
    const trashIds = new Set(items.map((item) => item.id))

    selectedTrashIds.value = selectedTrashIds.value.filter((id) =>
      trashIds.has(id)
    )
  }
)

watch(
  () => props.skills,
  (skills) => {
    const skillIds = new Set(skills.map((skill) => skill.id))

    selectedSkillIds.value = selectedSkillIds.value.filter((id) =>
      skillIds.has(id)
    )
  }
)

watch(
  () => props.skillGroups,
  (groups) => {
    if (
      !["all", "ungrouped"].includes(groupFilter.value) &&
      !groups.some((group) => group.id === groupFilter.value)
    ) {
      groupFilter.value = "all"
    }

    if (
      editingGroupId.value &&
      !groups.some((group) => group.id === editingGroupId.value)
    ) {
      cancelRenameGroup()
    }

    if (
      deletingGroupId.value &&
      !groups.some((group) => group.id === deletingGroupId.value)
    ) {
      cancelRemoveGroup()
    }

    if (showGroupManageDialog.value) {
      if (pendingCreatedGroupName.value) {
        const created = groups.find(
          (group) => group.name === pendingCreatedGroupName.value
        )
        if (created) {
          pendingCreatedGroupName.value = ""
          selectManageGroup(created.id)
          return
        }
      }
      if (
        !activeManageGroupId.value ||
        !groups.some((group) => group.id === activeManageGroupId.value)
      ) {
        selectManageGroup(groups[0]?.id || "")
      } else {
        resetManageGroupDraft()
      }
    }
  }
)

function resetFilters() {
  searchQuery.value = ""
  statusFilter.value = "installed"
  groupFilter.value = "all"
}

function clearSkillSelection() {
  selectedSkillIds.value = []
  confirmingBatchDelete.value = false
}

function triggerImportFromCli() {
  showImportMenu.value = false
  emit("import-skills")
}

function triggerImportFromDirectory() {
  showImportMenu.value = false
  emit("import-directory-skill")
}

function triggerImportFromZip() {
  showImportMenu.value = false
  emit("import-zip-skill")
}

function toggleSkillSelection(skillId) {
  if (selectedSkillIds.value.includes(skillId)) {
    selectedSkillIds.value = selectedSkillIds.value.filter(
      (id) => id !== skillId
    )
    return
  }

  selectedSkillIds.value = [...selectedSkillIds.value, skillId]
}

function resolveSkillNames(skillIds) {
  return skillIds
    .map((skillId) => skillById.value.get(skillId)?.name)
    .filter(Boolean)
}

function targetInstallState(skill, cli) {
  return skill.installStates?.[cli.id]?.state || "not-installed"
}

function hasInstallableTarget(skill) {
  return installedCliTargets.value.some((cli) =>
    ["not-installed", "broken-link"].includes(targetInstallState(skill, cli))
  )
}

function hasInstalledTarget(skill) {
  return installedCliTargets.value.some(
    (cli) => targetInstallState(skill, cli) === "installed"
  )
}

function emitBatchAction(
  action,
  skillIds = selectedSkillIds.value,
  resetSelection = true
) {
  const skillNames = resolveSkillNames(skillIds)

  if (!skillNames.length) {
    return
  }

  emit("batch-skill-action", {
    action,
    skillNames
  })

  if (resetSelection) {
    selectedSkillIds.value = []
  }
}

function openInstallDialog(
  skillIds = selectedSkillIds.value,
  resetSelection = true
) {
  const usableSkillIds = skillIds.filter((skillId) =>
    skillById.value.has(skillId)
  )

  if (!usableSkillIds.length) {
    return
  }

  installDialog.value = {
    skillIds: usableSkillIds,
    resetSelection
  }
  selectedInstallTargetIds.value = installedCliTargets.value.map(
    (cli) => cli.id
  )
}

function submitInstallTargets() {
  const skillNames = resolveSkillNames(installDialog.value?.skillIds || [])

  if (!skillNames.length || !selectedInstallTargetIds.value.length) {
    return
  }

  emit("batch-skill-action", {
    action: "install-all",
    skillNames,
    targetIds: [...selectedInstallTargetIds.value]
  })

  if (installDialog.value?.resetSelection) {
    selectedSkillIds.value = []
  }

  closeInstallDialog()
}

function closeInstallDialog() {
  installDialog.value = null
  selectedInstallTargetIds.value = []
}

function createManagedGroup() {
  const nextName = groupName.value.trim()
  if (!nextName || isDuplicateGroupName.value) {
    return
  }

  pendingCreatedGroupName.value = nextName
  emit("save-skill-group", {
    name: nextName,
    skillIds: []
  })
  groupName.value = ""
}

function openMoveGroupDialog() {
  if (!selectedSkillIds.value.length || !skillGroupsView.value.length) {
    return
  }

  moveGroupId.value = skillGroupsView.value[0].id
  showMoveGroupDialog.value = true
}

// 移动弹窗关闭后清理目标，避免下次打开短暂显示旧选择。
function closeMoveGroupDialog() {
  showMoveGroupDialog.value = false
  moveGroupId.value = ""
}

// 目标行展示本次移动后实际新增的 Skill 数量。
function moveGroupAddedCount(group) {
  const groupSkillIds = new Set(group.skillIds || [])

  return selectedSkillIds.value.filter((skillId) => !groupSkillIds.has(skillId))
    .length
}

function moveSelectedToGroup() {
  const group = props.skillGroups.find((item) => item.id === moveGroupId.value)

  if (!group || !selectedSkillIds.value.length) {
    return
  }

  emit("save-skill-group", {
    groupId: group.id,
    name: group.name,
    skillIds: [
      ...new Set([...(group.skillIds || []), ...selectedSkillIds.value])
    ]
  })
  closeMoveGroupDialog()
  selectedSkillIds.value = []
}

function openGroupManageDialog() {
  groupName.value = ""
  pendingCreatedGroupName.value = ""
  editingGroupId.value = ""
  deletingGroupId.value = ""
  groupRenameDraft.value = ""
  manageMemberSearch.value = ""
  manageMemberScope.value = "all"
  const initialGroupId =
    !["all", "ungrouped"].includes(groupFilter.value) &&
    props.skillGroups.some((group) => group.id === groupFilter.value)
      ? groupFilter.value
      : props.skillGroups[0]?.id || ""
  showGroupManageDialog.value = true
  selectManageGroup(initialGroupId)
}

function closeGroupManageDialog() {
  showGroupManageDialog.value = false
  groupName.value = ""
  pendingCreatedGroupName.value = ""
  activeManageGroupId.value = ""
  manageGroupDraftIds.value = []
  manageMemberSearch.value = ""
  manageMemberScope.value = "all"
  editingGroupId.value = ""
  deletingGroupId.value = ""
  groupRenameDraft.value = ""
}

function selectManageGroup(groupId) {
  activeManageGroupId.value = groupId || ""
  manageMemberSearch.value = ""
  manageMemberScope.value = "all"
  resetManageGroupDraft()
}

function resetManageGroupDraft() {
  const group = skillGroupsView.value.find(
    (item) => item.id === activeManageGroupId.value
  )
  manageGroupDraftIds.value = group ? group.skills.map((skill) => skill.id) : []
}

function toggleManageMember(skillId) {
  if (manageGroupDraftIdSet.value.has(skillId)) {
    manageGroupDraftIds.value = manageGroupDraftIds.value.filter(
      (id) => id !== skillId
    )
  } else {
    manageGroupDraftIds.value = [...manageGroupDraftIds.value, skillId]
  }
}

function otherGroupNameForSkill(skillId) {
  const owner = skillGroupBySkillId.value.get(skillId)
  if (!owner || owner.id === activeManageGroupId.value) return ""
  return owner.name
}

function saveManageGroupMembers() {
  if (!activeManageGroup.value || !hasManageGroupChanges.value) return
  emit("save-skill-group", {
    groupId: activeManageGroup.value.id,
    name: activeManageGroup.value.name,
    skillIds: [...manageGroupDraftIds.value]
  })
}

function filterByManagedGroup(groupId) {
  groupFilter.value = groupId
  closeGroupManageDialog()
}

// 每次仅允许一行处于编辑或删除确认状态。
function startRenameGroup(group) {
  deletingGroupId.value = ""
  editingGroupId.value = group.id
  groupRenameDraft.value = group.name

  nextTick(() => {
    groupRenameInput.value?.focus()
    groupRenameInput.value?.select()
  })
}

function setGroupRenameInput(element) {
  groupRenameInput.value = element
}

function cancelRenameGroup() {
  editingGroupId.value = ""
  groupRenameDraft.value = ""
}

function canRenameGroup(group) {
  const nextName = groupRenameDraft.value.trim()

  return Boolean(
    nextName &&
    nextName !== group.name &&
    !props.skillGroups.some(
      (item) => item.id !== group.id && item.name === nextName
    )
  )
}

function renameGroup(group) {
  const nextName = groupRenameDraft.value.trim()

  if (!canRenameGroup(group)) {
    return
  }

  emit("save-skill-group", {
    groupId: group.id,
    name: nextName,
    skillIds: [...(group.skillIds || [])]
  })
  cancelRenameGroup()
}

function requestRemoveGroup(group) {
  editingGroupId.value = ""
  groupRenameDraft.value = ""
  deletingGroupId.value = group.id
}

function cancelRemoveGroup() {
  deletingGroupId.value = ""
}

function confirmRemoveGroup(group) {
  emit("remove-skill-group", { groupId: group.id })
  cancelRemoveGroup()
}

// 复制 ID 后给出结果反馈，避免用户重复点击。
async function copyGroupId(group) {
  try {
    await navigator.clipboard.writeText(group.id)
    createMessage.success("分组 ID 已复制。")
  } catch {
    createMessage.error("复制分组 ID 失败。")
  }
}

function removeSelectedFromGroup() {
  if (!selectedSkillIds.value.length) {
    return
  }

  emit("remove-skill-group-items", {
    groupId:
      groupFilter.value === "all" || groupFilter.value === "ungrouped"
        ? ""
        : groupFilter.value,
    skillIds: [...selectedSkillIds.value]
  })
  selectedSkillIds.value = []
}

function deleteSelectedSkills() {
  emit("delete-skills", {
    skillNames: [...selectedSkillNames.value]
  })
  selectedSkillIds.value = []
  confirmingBatchDelete.value = false
}

function skillGroupLabel(skillId) {
  return skillGroupBySkillId.value.get(skillId)?.name || ""
}

function openTrashView() {
  viewMode.value = "trash"
  selectedTrashIds.value = []
  emit("show-skill-trash")
}

function restoreSelectedTrash() {
  emit("restore-skill-trash", {
    ids: [...selectedTrashIds.value]
  })
  selectedTrashIds.value = []
}

function purgeSelectedTrash() {
  emit("purge-skill-trash", {
    ids: [...selectedTrashIds.value]
  })
  selectedTrashIds.value = []
}

function refreshRepository(repository) {
  emit("refresh-skill-repository", {
    repositoryId: repository.id
  })
}

function refreshAllRepositories() {
  emit("refresh-skill-repository", {
    repositoryId: ""
  })
}

function removeRepository(repository) {
  emit("remove-skill-repository", {
    repositoryId: repository.id
  })
}

function installRepositorySkill(skill) {
  emit("install-repository-skill", {
    repositoryId: skill.repositoryId,
    skillId: skill.id
  })
}
</script>

<style scoped lang="less">
.skills-view {
  display: flex;
  height: 100%;
  min-height: 0;
  flex-direction: column;
  overflow: hidden;

  .skills-view-local-page {
    display: flex;
    min-height: 0;
    flex: 1;
    flex-direction: column;
    gap: 12px;
    overflow: hidden;
  }

  .skills-view-trash-page {
    display: flex;
    min-height: 0;
    flex: 1;
    flex-direction: column;
    gap: 12px;
    overflow: hidden;
  }

  .skills-view-head {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding-bottom: 10px;
    border-bottom: 1px solid var(--color-line);
  }

  .skills-view-title {
    display: flex;
    flex: none;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }

  .skills-view-title-summary {
    padding: 2px 8px;
    border: 1px solid var(--color-line);
    border-radius: 999px;
    background: var(--color-panel-soft);
    color: var(--color-text);
    font-size: var(--font-size-xs);
    font-weight: 500;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  .skills-view-title-wide {
    width: auto;
    flex: 1;
  }

  .skills-view-mark {
    margin: 0;
    color: var(--color-text-soft);
    font-size: var(--font-size-xs);
    letter-spacing: 0.14em;
    text-transform: uppercase;
  }

  .skills-view-title-text {
    margin: 0;
    color: var(--color-text);
    font-size: var(--font-size-xl);
    line-height: 1.2;
    white-space: nowrap;
  }

  .skills-view-actions {
    display: flex;
    min-width: 0;
    flex: none;
    align-items: center;
    justify-content: flex-end;
    gap: 6px;
    flex-wrap: nowrap;
  }

  .skills-view-badge {
    position: relative;
    top: -2px;
    padding: 0 5px;
    border-radius: 999px;
    background: color-mix(
      in srgb,
      var(--color-primary) 16%,
      var(--color-panel)
    );
    color: var(--color-primary);
    font-size: 11px;
    font-weight: 600;
    line-height: 17px;
  }

  .skills-view-button {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 5px;
    height: 32px;
    // 高度固定，通过上内边距把内容整体下移 2px 使中文墨迹居中；图标与徽标再用 top 反向补偿。
    padding: 4px 10px 0;
    border: 1px solid var(--color-line);
    border-radius: 7px;
    background: var(--color-panel);
    color: var(--color-text);
    cursor: pointer;
    font-size: var(--font-size-sm);
    font-weight: 500;
    white-space: nowrap;

    :deep(svg) {
      position: relative;
      top: -2px;
    }

    transition:
      border-color 0.15s ease,
      background-color 0.15s ease,
      color 0.15s ease;
  }

  .skills-view-icon-button {
    display: inline-grid;
    width: 32px;
    height: 32px;
    flex: none;
    place-items: center;
    border: 1px solid var(--color-line);
    border-radius: 7px;
    background: var(--color-panel);
    color: var(--color-text);
    cursor: pointer;
    transition:
      border-color 0.15s ease,
      background-color 0.15s ease,
      color 0.15s ease;

    &:hover {
      border-color: var(--color-primary);
      background: var(--color-primary-soft);
      color: var(--color-primary);
    }
  }

  .skills-view-import-wrap {
    position: relative;
  }

  .skills-view-import-menu {
    position: absolute;
    top: calc(100% + 6px);
    right: 0;
    z-index: 30;
    display: flex;
    min-width: 240px;
    flex-direction: column;
    gap: 4px;
    padding: 6px;
    border: 1px solid var(--color-line);
    border-radius: 10px;
    background: var(--color-panel);
    box-shadow: 0 14px 36px rgba(15, 23, 42, 0.14);
  }

  .skills-view-import-option {
    display: flex;
    align-items: flex-start;
    gap: 10px;
    padding: 8px 10px;
    border: 0;
    border-radius: 7px;
    background: transparent;
    color: var(--color-primary);
    font: inherit;
    text-align: left;
    cursor: pointer;

    &:hover {
      background: var(--color-panel-soft);
    }

    .skills-view-import-copy {
      display: flex;
      flex-direction: column;
      gap: 2px;
    }

    .skills-view-import-label {
      color: var(--color-text);
      font-size: var(--font-size-sm);
      font-weight: 500;
    }

    .skills-view-import-hint {
      color: var(--color-text-muted);
      font-size: var(--font-size-xs);
    }
  }

  .skills-view-button:hover {
    border-color: var(--color-primary);
    background: var(--color-primary-soft);
    color: var(--color-primary);
  }

  .skills-view-button.primary {
    border-color: var(--color-primary-solid);
    background: var(--color-primary-solid);
    color: #ffffff;
  }

  .skills-view-button.primary:hover {
    border-color: var(--color-primary-solid);
    background: var(--color-primary-solid);
    color: #ffffff;
    opacity: 0.92;
  }

  .skills-view-button.danger {
    border-color: var(--color-danger);
    color: var(--color-danger);
  }

  .skills-view-button.danger:hover {
    border-color: var(--color-danger);
    background: var(--color-danger-soft);
  }

  .skills-view-button.danger-solid {
    border-color: var(--color-danger);
    background: var(--color-danger);
    color: #ffffff;

    &:hover {
      opacity: 0.92;
    }
  }

  .skills-view-button:disabled {
    cursor: not-allowed;
    opacity: 0.55;
  }

  .skills-view-back {
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    gap: 7px;
    height: 34px;
    padding: 0 12px;
    border: 1px solid var(--color-line);
    border-radius: 7px;
    background: var(--color-panel);
    color: var(--color-primary);
    cursor: pointer;
    font-size: var(--font-size-sm);
  }

  .skills-view-filter-card {
    display: flex;
    flex: none;
    flex-direction: column;
    gap: 10px;
    padding: 12px 14px;
    border: 1px solid var(--color-line);
    border-radius: 10px;
    background: var(--color-panel);
  }

  .skills-view-filter-top {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .skills-view-search-box {
    display: flex;
    flex: 1;
    min-width: 0;
    height: 36px;
    align-items: center;
    gap: 8px;
    padding: 0 10px;
    border: 1px solid var(--color-line);
    border-radius: 8px;
    background: var(--color-panel);
    color: var(--color-text-muted);

    &:focus-within {
      border-color: var(--color-primary);
      background: var(--color-panel);
      box-shadow: 0 0 0 3px rgba(37, 99, 235, 0.12);
    }
  }

  .skills-view-search-input {
    flex: 1;
    min-width: 0;
    border: 0;
    background: transparent;
    color: var(--color-text);
    font: inherit;
    font-size: var(--font-size-sm);
    outline: none;
  }

  .skills-view-search-clear {
    display: inline-grid;
    flex: none;
    width: 20px;
    height: 20px;
    padding: 0;
    place-items: center;
    border: 0;
    border-radius: 50%;
    background: transparent;
    color: var(--color-text-muted);
    cursor: pointer;

    &:hover {
      background: var(--color-line);
      color: var(--color-text);
    }
  }

  .skills-view-group-filter {
    display: flex;
    flex: none;
    min-width: 220px;
    max-width: 310px;
    align-items: center;
    gap: 8px;
  }

  .skills-view-group-filter .skills-view-field-control {
    flex: 1;
    min-width: 150px;
    max-width: 240px;
  }

  .skills-view-reset-btn {
    height: 36px;
    padding: 0 10px;
    border: 1px solid var(--color-line);
    border-radius: 8px;
    background: transparent;
    color: var(--color-text-muted);
    font: inherit;
    font-size: var(--font-size-sm);
    cursor: pointer;
    white-space: nowrap;

    &:hover {
      border-color: var(--color-line-strong);
      background: var(--color-panel-soft);
      color: var(--color-text);
    }
  }

  .skills-view-status-tabs {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
  }

  .skills-view-status-tab {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 28px;
    padding: 0 11px;
    border: 1px solid var(--color-line);
    border-radius: 999px;
    background: var(--color-panel);
    color: var(--color-text);
    font: inherit;
    font-size: var(--font-size-xs);
    font-weight: 500;
    cursor: pointer;
    transition:
      border-color 0.15s ease,
      background-color 0.15s ease,
      color 0.15s ease;

    &:hover {
      border-color: var(--color-primary);
      color: var(--color-primary);
    }

    &[aria-pressed="true"] {
      border-color: var(--color-primary-solid);
      background: var(--color-primary-solid);
      color: #ffffff;
    }

    &--danger {
      border-color: color-mix(in srgb, var(--color-danger) 55%, transparent);
      background: color-mix(
        in srgb,
        var(--color-danger) 12%,
        var(--color-panel)
      );
      color: var(--color-danger);

      &[aria-pressed="true"] {
        border-color: var(--color-danger);
        background: var(--color-danger);
        color: #ffffff;
      }
    }
  }

  .skills-view-status-count {
    font-variant-numeric: tabular-nums;
    opacity: 0.85;
  }

  .skills-view-field-label {
    color: var(--color-text-muted);
    font-size: var(--font-size-sm);
  }

  .skills-view-field-control {
    height: 36px;
    min-width: 0;
    padding: 0 10px;
    border: 1px solid var(--color-line);
    border-radius: 7px;
    background: var(--color-panel);
    color: var(--color-text);
    font: inherit;
    font-size: var(--font-size-sm);
    outline: none;
  }

  .skills-view-field-control:focus {
    border-color: var(--color-primary);
    box-shadow: 0 0 0 3px rgba(37, 99, 235, 0.12);
  }

  .skills-view-field-row {
    display: flex;
    min-width: 0;
    align-items: center;
    gap: 8px;
  }

  .skills-view-field-row .skills-view-field-control {
    flex: 1;
  }

  .skills-view-field-button {
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    height: 36px;
    padding: 0 11px;
    border: 1px solid var(--color-line);
    border-radius: 7px;
    background: var(--color-panel);
    color: var(--color-text);
    cursor: pointer;
    font-size: var(--font-size-sm);
    font-weight: 500;

    &:hover {
      border-color: var(--color-primary);
      color: var(--color-primary);
    }
  }

  .skills-view-batch-card {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 10px 12px;
    border: 1px solid var(--color-line);
    border-radius: 8px;
    background: var(--color-panel);
    box-shadow: 0 10px 28px rgba(34, 56, 83, 0.05);

    &--active {
      border-color: var(--color-info-line);
      background: color-mix(
        in srgb,
        var(--color-primary-soft) 72%,
        var(--color-panel)
      );
    }
  }

  .skills-view-batch-info {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .skills-view-batch-count {
    color: var(--color-primary);
    font-size: var(--font-size-sm);
  }

  .skills-view-batch-clear {
    padding: 3px 8px;
    border: 0;
    border-radius: 6px;
    background: transparent;
    color: var(--color-text-muted);
    font: inherit;
    font-size: var(--font-size-xs);
    cursor: pointer;

    &:hover {
      background: var(--color-panel);
      color: var(--color-text);
    }
  }

  .skills-view-delete-confirm {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    color: var(--color-danger);
    font-size: var(--font-size-sm);
  }

  .skills-view-check-all {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    color: var(--color-text-muted);
    font-size: var(--font-size-sm);
  }

  .skills-view-check-input {
    width: 16px;
    height: 16px;
    accent-color: var(--color-primary);
  }

  .skills-view-batch-actions {
    display: flex;
    min-width: 0;
    align-items: center;
    justify-content: flex-end;
    gap: 8px;
    flex-wrap: wrap;
  }

  .skills-view-list-shell {
    display: flex;
    min-height: 0;
    flex: 1;
    flex-direction: column;
    overflow: hidden;
    border: 1px solid var(--color-line);
    border-radius: 10px;
    background: var(--color-panel);
  }

  .skills-view-list-toolbar {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 9px 16px;
    border-bottom: 1px solid var(--color-line);
    background: var(--color-panel);
  }

  .skills-view-result-count {
    color: var(--color-text);
    font-size: var(--font-size-xs);
    font-weight: 500;
  }

  .skills-view-list {
    display: flex;
    min-height: 0;
    flex: 1;
    flex-direction: column;
    overflow: auto;
    background: var(--color-panel);
  }

  .skills-view-trash-page .skills-view-list {
    border: 1px solid var(--color-line);
    border-radius: 10px;
    box-shadow: 0 10px 28px rgba(34, 56, 83, 0.05);
  }

  .skills-view-trash-item {
    display: flex;
    gap: 12px;
    align-items: center;
    padding: 10px 14px;
    border-bottom: 1px solid var(--color-line);
    background: var(--color-panel);
  }

  .skills-view-trash-check {
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }

  .skills-view-trash-main {
    display: flex;
    min-width: 0;
    flex-direction: column;
    gap: 4px;
  }

  .skills-view-trash-name {
    overflow: hidden;
    color: var(--color-text);
    font-size: var(--font-size-base);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .skills-view-trash-path {
    overflow: hidden;
    color: var(--color-text-muted);
    font-size: var(--font-size-sm);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .skills-view-trash-meta {
    display: flex;
    min-width: 220px;
    flex-direction: column;
    gap: 4px;
    color: var(--color-text-soft);
    font-size: var(--font-size-sm);
    text-align: right;
  }

  .skills-view-empty {
    display: flex;
    min-height: 0;
    flex: 1;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 8px;
    border: 1px dashed var(--color-line);
    border-radius: 8px;
    background: var(--color-panel);
    color: var(--color-text-muted);
    text-align: center;
  }

  .skills-view-empty-title {
    color: var(--color-text);
    font-size: var(--font-size-lg);
  }

  .skills-view-empty-desc {
    font-size: var(--font-size-sm);
    line-height: 1.45;
  }

  .skills-view-install-form {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .skills-view-dialog-field {
    display: flex;
    flex-direction: column;
    gap: 7px;
    color: var(--color-text-muted);
    font-size: var(--font-size-sm);
  }

  .skills-view-dialog-control {
    height: 36px;
    min-width: 0;
    padding: 0 10px;
    border: 1px solid var(--color-line);
    border-radius: 7px;
    background: var(--color-panel-soft);
    color: var(--color-text);
    font: inherit;
    outline: none;
  }

  .skills-view-dialog-control:focus {
    border-color: var(--color-info-line);
    box-shadow: 0 0 0 3px rgba(37, 99, 235, 0.12);
  }

  .skills-view-install-toolbar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding: 0 2px;
  }

  .skills-view-install-count {
    font-size: var(--font-size-xs);
    color: var(--color-text-muted);
    font-variant-numeric: tabular-nums;
  }

  .skills-view-install-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 8px;
    max-height: 320px;
    overflow-y: auto;
    padding: 1px;
  }

  .skills-view-install-card {
    position: relative;
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
    padding: 10px 12px;
    border: 1px solid var(--color-line);
    border-radius: 10px;
    background: var(--color-panel);
    color: var(--color-text);
    cursor: pointer;
    transition:
      border-color 0.16s ease,
      background-color 0.16s ease,
      box-shadow 0.16s ease;

    &:hover {
      border-color: var(--color-line-strong);
      background: var(--color-panel-soft);
    }

    &--selected {
      border-color: color-mix(in srgb, var(--color-primary) 55%, transparent);
      background: color-mix(
        in srgb,
        var(--color-primary-soft) 72%,
        var(--color-panel)
      );

      &:hover {
        border-color: var(--color-primary);
        background: var(--color-primary-soft);
      }
    }
  }

  .skills-view-install-checkbox {
    position: absolute;
    width: 1px;
    height: 1px;
    opacity: 0;
    pointer-events: none;
  }

  .skills-view-install-icon-wrap {
    display: grid;
    flex: none;
    width: 28px;
    height: 28px;
    place-items: center;
    border: 1px solid var(--color-line);
    border-radius: 7px;
    background: var(--color-panel);
  }

  .skills-view-install-icon {
    width: 16px;
    height: 16px;
    object-fit: contain;
  }

  .skills-view-install-fallback {
    font-size: var(--font-size-xs);
    font-weight: 700;
    color: var(--color-text-muted);
  }

  .skills-view-install-meta {
    display: flex;
    flex: 1;
    min-width: 0;
    flex-direction: column;
    gap: 2px;
  }

  .skills-view-install-name {
    overflow: hidden;
    font-size: var(--font-size-sm);
    font-weight: 500;
    line-height: 1.25;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .skills-view-install-shared {
    overflow: hidden;
    color: var(--color-primary);
    font-size: 11px;
    line-height: 1.2;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .skills-view-install-check {
    display: grid;
    flex: none;
    width: 18px;
    height: 18px;
    place-items: center;
    border: 1px solid var(--color-line-strong);
    border-radius: 5px;
    background: var(--color-panel);
    color: #fff;
    transition:
      border-color 0.16s ease,
      background-color 0.16s ease;
  }

  .skills-view-install-card--selected .skills-view-install-check {
    border-color: var(--color-primary);
    background: var(--color-primary);
  }

  .skills-view-install-modal {
    :deep(.base-modal__header) {
      align-items: center;
      padding: 18px 20px 14px;
      border-bottom: 1px solid var(--color-line);
    }

    :deep(.base-modal__header h2) {
      font-size: var(--font-size-lg);
    }

    :deep(.base-modal__header p) {
      margin-top: 3px;
      font-size: var(--font-size-sm);
    }
  }

  .skills-view-group-modal,
  .skills-view-move-modal {
    :deep(.base-modal__header) {
      align-items: center;
      padding: 18px 20px 14px;
      border-bottom: 1px solid var(--color-line);
    }

    :deep(.base-modal__header h2) {
      font-size: var(--font-size-lg);
    }

    :deep(.base-modal__header p) {
      margin-top: 3px;
      font-size: var(--font-size-sm);
    }

    :deep(.base-modal__close) {
      width: 32px;
      height: 32px;
      border: 0;
      background: transparent;
      font-size: var(--font-size-xl);
    }

    :deep(.base-modal__content) {
      padding: 0;
    }
  }

  .skills-view-group-modal {
    :deep(.base-modal__panel) {
      width: 860px;
      height: min(600px, calc(100vh - 64px));
    }

    :deep(.base-modal__content) {
      display: flex;
      min-height: 0;
      flex: 1;
      overflow: hidden;
    }
  }

  .skills-view-move-modal {
    :deep(.base-modal__panel) {
      width: 620px;
    }
  }

  .skills-view-move-form {
    display: flex;
    min-height: 0;
    flex-direction: column;
  }

  .skills-view-move-selection {
    display: flex;
    flex: none;
    align-items: center;
    gap: 10px;
    padding: 13px 18px;
    border-bottom: 1px solid var(--color-line);
    background: var(--color-panel-soft);
  }

  .skills-view-move-selection-icon {
    display: grid;
    width: 34px;
    height: 34px;
    flex: none;
    place-items: center;
    border: 1px solid var(--color-line);
    border-radius: 7px;
    background: var(--color-panel);
    color: var(--color-primary);
  }

  .skills-view-move-selection-main {
    display: flex;
    min-width: 0;
    flex: 1;
    flex-direction: column;
    gap: 2px;
  }

  .skills-view-move-selection-title {
    color: var(--color-text);
    font-size: var(--font-size-sm);
  }

  .skills-view-move-selection-names {
    overflow: hidden;
    color: var(--color-text-muted);
    font-size: var(--font-size-sm);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .skills-view-move-targets {
    min-height: 0;
    padding: 15px 18px 17px;
  }

  .skills-view-move-target-title {
    margin: 0 0 8px;
    color: var(--color-text-muted);
    font-size: var(--font-size-sm);
    letter-spacing: 0;
  }

  .skills-view-move-target-list {
    max-height: min(340px, calc(100vh - 306px));
    overflow: auto;
    border: 1px solid var(--color-line);
    border-radius: 7px;
    background: var(--color-panel);
  }

  .skills-view-move-target {
    position: relative;
    display: grid;
    min-height: 58px;
    grid-template-columns: 18px minmax(0, 1fr) auto;
    align-items: center;
    gap: 10px;
    padding: 9px 12px;
    border-bottom: 1px solid var(--color-line);
    background: var(--color-panel);
    cursor: pointer;
    transition:
      background 0.15s ease,
      box-shadow 0.15s ease;
  }

  .skills-view-move-target:last-child {
    border-bottom: 0;
  }

  .skills-view-move-target:hover {
    background: var(--color-panel-soft);
  }

  .skills-view-move-target.active {
    background: var(--color-primary-soft);
    box-shadow: inset 3px 0 0 var(--color-primary);
  }

  .skills-view-move-target > input {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    opacity: 0;
    pointer-events: none;
  }

  .skills-view-move-radio {
    display: grid;
    width: 18px;
    height: 18px;
    place-items: center;
    border: 1px solid var(--color-line);
    border-radius: 50%;
    background: var(--color-panel);
    color: #ffffff;
  }

  .skills-view-move-target.active .skills-view-move-radio {
    border-color: var(--color-primary);
    background: var(--color-primary-solid);
  }

  .skills-view-move-target:focus-within {
    outline: 2px solid rgba(47, 70, 104, 0.24);
    outline-offset: -2px;
  }

  .skills-view-move-target-main {
    display: flex;
    min-width: 0;
    flex-direction: column;
    gap: 2px;
  }

  .skills-view-move-target-name {
    display: flex;
    min-width: 0;
    align-items: center;
    gap: 7px;
    overflow: hidden;
    color: var(--color-text);
    font-size: var(--font-size-sm);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .skills-view-move-target-name svg {
    flex: none;
    color: var(--color-primary);
  }

  .skills-view-move-target-meta {
    overflow: hidden;
    color: var(--color-text-muted);
    font-size: var(--font-size-xs);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .skills-view-move-target-change {
    min-width: 30px;
    padding: 2px 6px;
    border-radius: 6px;
    background: var(--color-success-soft);
    color: var(--color-success);
    font-size: var(--font-size-xs);
    text-align: center;
  }

  .skills-view-move-form .skills-view-dialog-actions {
    flex: none;
    padding: 12px 18px;
    border-top: 1px solid var(--color-line);
    background: var(--color-panel);
  }

  .skills-view-move-current-target {
    min-width: 0;
    flex: 1;
    overflow: hidden;
    color: var(--color-text-muted);
    font-size: var(--font-size-sm);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .skills-view-move-form .skills-view-dialog-button.primary {
    gap: 6px;
    min-width: 76px;
  }

  .skills-view-group-manage {
    display: grid;
    grid-template-columns: 286px minmax(0, 1fr);
    min-height: 0;
    flex: 1;
    width: 100%;
    overflow: hidden;
  }

  .skills-view-group-sidebar {
    display: flex;
    min-height: 0;
    flex-direction: column;
    border-right: 1px solid var(--color-line);
    background: var(--color-panel-soft);
    overflow: hidden;
  }

  .skills-view-group-create {
    display: flex;
    flex: none;
    flex-direction: column;
    gap: 6px;
    padding: 12px;
    border-bottom: 1px solid var(--color-line);
    background: var(--color-panel-soft);
  }

  .skills-view-group-create-row {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .skills-view-group-create-error {
    margin: 0;
    color: var(--color-danger);
    font-size: var(--font-size-xs);
  }

  .skills-view-group-create-field {
    display: block;
    flex: 1;
    min-width: 0;
  }

  .skills-view-group-create-field .skills-view-dialog-control {
    width: 100%;
    height: 34px;
    border-color: var(--color-line);
    background: var(--color-panel);
    font-size: var(--font-size-sm);
  }

  .skills-view-group-create-button {
    flex: none;
    gap: 4px;
    height: 34px;
    padding: 0 11px;
  }

  .skills-view-group-list {
    display: flex;
    min-height: 0;
    flex: 1;
    flex-direction: column;
    gap: 6px;
    padding: 10px;
    overflow-y: auto;
  }

  .skills-view-group-manage-item {
    display: grid;
    min-height: 54px;
    grid-template-columns: minmax(0, 1fr) auto;
    align-items: center;
    gap: 8px;
    padding: 8px 10px;
    border: 1px solid transparent;
    border-radius: 8px;
    background: var(--color-panel);
    cursor: pointer;
    transition:
      background-color 0.15s ease,
      border-color 0.15s ease,
      box-shadow 0.15s ease;
  }

  .skills-view-group-manage-item:hover {
    border-color: var(--color-line-strong);
  }

  .skills-view-group-manage-item.active {
    border-color: var(--color-primary);
    background: color-mix(
      in srgb,
      var(--color-primary) 10%,
      var(--color-panel)
    );
    box-shadow: inset 3px 0 0 var(--color-primary-solid);
  }

  .skills-view-group-manage-item.editing,
  .skills-view-group-manage-item.deleting {
    border-color: var(--color-line-strong);
    background: var(--color-panel);
    cursor: default;
  }

  .skills-view-group-manage-main {
    display: flex;
    min-width: 0;
    flex-direction: column;
    gap: 3px;
  }

  .skills-view-group-name-row {
    display: flex;
    min-width: 0;
    align-items: center;
    gap: 7px;
    color: var(--color-text);
  }

  .skills-view-group-name-row svg {
    flex: none;
    color: var(--color-primary);
  }

  .skills-view-group-name-row [data-emphasis] {
    overflow: hidden;
    font-size: var(--font-size-sm);
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .skills-view-group-manage-meta {
    display: flex;
    min-width: 0;
    align-items: center;
    gap: 8px;
    padding-left: 22px;
    color: var(--color-text-muted);
    font-size: var(--font-size-xs);
    font-variant-numeric: tabular-nums;
  }

  .skills-view-group-missing {
    color: var(--color-warning);
    font-weight: 500;
  }

  .skills-view-group-manage-actions {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: flex-end;
    gap: 4px;
  }

  .skills-view-group-icon-button {
    display: grid;
    width: 28px;
    height: 28px;
    flex: none;
    place-items: center;
    padding: 0;
    border: 1px solid var(--color-line);
    border-radius: 6px;
    background: var(--color-panel);
    color: var(--color-text-muted);
    cursor: pointer;
    transition:
      border-color 0.15s ease,
      background-color 0.15s ease,
      color 0.15s ease;
  }

  .skills-view-group-icon-button:hover {
    border-color: var(--color-primary);
    background: var(--color-primary-soft);
    color: var(--color-primary);
  }

  .skills-view-group-icon-button.primary {
    border-color: var(--color-primary-solid);
    background: var(--color-primary-solid);
    color: #ffffff;
  }

  .skills-view-group-icon-button.danger:hover {
    border-color: var(--color-danger);
    background: color-mix(in srgb, var(--color-danger) 12%, var(--color-panel));
    color: var(--color-danger);
  }

  .skills-view-group-icon-button:disabled {
    cursor: not-allowed;
    opacity: 0.45;
  }

  .skills-view-group-edit {
    display: grid;
    grid-column: 1 / -1;
    grid-template-columns: minmax(0, 1fr) auto;
    align-items: center;
    gap: 6px;
  }

  .skills-view-group-edit .skills-view-dialog-control {
    width: 100%;
    height: 32px;
    border-color: var(--color-primary);
    background: var(--color-panel);
    font-size: var(--font-size-sm);
  }

  .skills-view-group-delete-confirm {
    display: flex;
    grid-column: 1 / -1;
    flex-direction: column;
    gap: 8px;
  }

  .skills-view-group-delete-text {
    overflow: hidden;
    color: var(--color-danger);
    font-size: var(--font-size-xs);
    font-weight: 500;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .skills-view-group-delete-buttons {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 6px;
  }

  .skills-view-group-confirm-button {
    height: 26px;
    padding: 0 9px;
    border: 1px solid var(--color-line);
    border-radius: 6px;
    background: var(--color-panel);
    color: var(--color-text);
    cursor: pointer;
    font-size: var(--font-size-xs);
    font-weight: 500;
  }

  .skills-view-group-confirm-button.danger {
    border-color: var(--color-danger);
    background: var(--color-danger);
    color: #ffffff;
  }

  .skills-view-group-detail {
    display: flex;
    min-width: 0;
    min-height: 0;
    flex-direction: column;
    background: var(--color-panel);
    overflow: hidden;
  }

  .skills-view-group-detail-head {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 13px 16px;
    border-bottom: 1px solid var(--color-line);
    background: var(--color-panel);
  }

  .skills-view-group-detail-title {
    display: flex;
    min-width: 0;
    align-items: center;
    gap: 8px;

    h3 {
      overflow: hidden;
      margin: 0;
      color: var(--color-text);
      font-size: var(--font-size-base);
      font-weight: 600;
      text-overflow: ellipsis;
      white-space: nowrap;
    }
  }

  .skills-view-group-detail-count {
    flex: none;
    padding: 2px 8px;
    border: 1px solid var(--color-line);
    border-radius: 999px;
    background: var(--color-panel-soft);
    color: var(--color-text);
    font-size: var(--font-size-xs);
    font-variant-numeric: tabular-nums;
  }

  .skills-view-group-detail-tools {
    display: flex;
    flex: none;
    align-items: center;
    gap: 6px;
  }

  .skills-view-group-tool-btn {
    display: inline-flex;
    height: 28px;
    align-items: center;
    gap: 5px;
    padding: 0 9px;
    border: 1px solid var(--color-line);
    border-radius: 6px;
    background: var(--color-panel);
    color: var(--color-text);
    font: inherit;
    font-size: var(--font-size-xs);
    font-weight: 500;
    cursor: pointer;
    white-space: nowrap;

    &:hover {
      border-color: var(--color-primary);
      background: var(--color-primary-soft);
      color: var(--color-primary);
    }
  }

  .skills-view-group-member-bar {
    display: flex;
    flex: none;
    align-items: center;
    gap: 8px;
    padding: 10px 16px;
    border-bottom: 1px solid var(--color-line);
    background: var(--color-panel-soft);
  }

  .skills-view-group-member-search {
    height: 32px;
  }

  .skills-view-group-member-tabs {
    display: inline-flex;
    flex: none;
    align-items: center;
    padding: 2px;
    border: 1px solid var(--color-line);
    border-radius: 7px;
    background: var(--color-panel);
  }

  .skills-view-group-member-tab {
    display: inline-flex;
    height: 26px;
    align-items: center;
    gap: 4px;
    padding: 0 9px;
    border: 0;
    border-radius: 5px;
    background: transparent;
    color: var(--color-text-muted);
    font: inherit;
    font-size: var(--font-size-xs);
    font-weight: 500;
    cursor: pointer;
    white-space: nowrap;

    span {
      font-variant-numeric: tabular-nums;
      opacity: 0.85;
    }

    &:hover {
      color: var(--color-primary);
    }

    &[aria-pressed="true"] {
      background: var(--color-primary-solid);
      color: #ffffff;
    }
  }

  .skills-view-group-member-list {
    display: flex;
    min-height: 0;
    flex: 1;
    flex-direction: column;
    overflow-y: auto;
    padding: 8px 12px;
    gap: 4px;
  }

  .skills-view-group-member-row {
    display: flex;
    align-items: flex-start;
    gap: 10px;
    padding: 9px 10px;
    border: 1px solid transparent;
    border-radius: 8px;
    background: var(--color-panel);
    cursor: pointer;
    transition:
      background-color 0.14s ease,
      border-color 0.14s ease;

    .skills-view-check-input {
      margin-top: 2px;
      flex: none;
    }

    &:hover {
      border-color: var(--color-line);
      background: var(--color-panel-soft);
    }

    &.selected {
      border-color: color-mix(in srgb, var(--color-primary) 40%, transparent);
      background: color-mix(
        in srgb,
        var(--color-primary) 8%,
        var(--color-panel)
      );
    }
  }

  .skills-view-group-member-main {
    display: flex;
    min-width: 0;
    flex: 1;
    flex-direction: column;
    gap: 3px;
  }

  .skills-view-group-member-top {
    display: flex;
    min-width: 0;
    align-items: center;
    gap: 8px;
  }

  .skills-view-group-member-name {
    overflow: hidden;
    color: var(--color-text);
    font-size: var(--font-size-sm);
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .skills-view-group-member-other {
    flex: none;
    padding: 1px 6px;
    border: 1px solid var(--color-warning-line);
    border-radius: 999px;
    background: var(--color-warning-soft);
    color: var(--color-warning);
    font-size: 11px;
    line-height: 1.4;
  }

  .skills-view-group-member-desc {
    overflow: hidden;
    color: var(--color-text-muted);
    font-size: var(--font-size-xs);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .skills-view-group-detail-footer {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 11px 16px;
    border-top: 1px solid var(--color-line);
    background: var(--color-panel-soft);
  }

  .skills-view-group-change-summary {
    display: flex;
    min-width: 0;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    font-size: var(--font-size-xs);

    .change-added {
      color: var(--color-success);
      font-weight: 600;
    }

    .change-removed {
      color: var(--color-danger);
      font-weight: 600;
    }

    .change-transfer {
      color: var(--color-warning);
    }

    .change-idle {
      color: var(--color-text-muted);
    }
  }

  .skills-view-group-detail-empty {
    flex: 1;
    flex-direction: column;
    gap: 8px;
    padding: 24px;
    color: var(--color-text-muted);

    small {
      color: var(--color-text-soft);
      font-size: var(--font-size-xs);
    }
  }

  .skills-view-dialog-empty {
    display: flex;
    align-items: center;
    justify-content: center;
    min-height: 42px;
    color: var(--color-text-muted);
    font-size: var(--font-size-sm);
    text-align: center;
  }

  .skills-view-group-empty {
    min-height: 120px;
    flex-direction: column;
    gap: 8px;
  }

  .skills-view-dialog-actions {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 8px;
  }

  .skills-view-dialog-button {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 5px;
    height: 34px;
    padding: 0 14px;
    border: 1px solid var(--color-line);
    border-radius: 7px;
    background: var(--color-panel);
    color: var(--color-text);
    cursor: pointer;
    font-size: var(--font-size-sm);
    font-weight: 500;
  }

  .skills-view-dialog-button:hover:not(:disabled) {
    border-color: var(--color-primary);
    color: var(--color-primary);
  }

  .skills-view-dialog-button.primary {
    border-color: var(--color-primary-solid);
    background: var(--color-primary-solid);
    color: #ffffff;
  }

  .skills-view-dialog-button.primary:hover:not(:disabled) {
    opacity: 0.92;
    color: #ffffff;
  }

  .skills-view-dialog-button.danger {
    border-color: var(--color-danger);
    color: var(--color-danger);
  }

  .skills-view-dialog-button:disabled {
    cursor: not-allowed;
    opacity: 0.55;
  }

  .skills-view-sr-only {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip: rect(0, 0, 0, 0);
    white-space: nowrap;
    clip-path: inset(50%);
  }

  @media (max-width: 720px) {
    .skills-view-group-modal,
    .skills-view-move-modal {
      :deep(.base-modal__panel) {
        width: 100%;
      }
    }

    .skills-view-group-manage {
      grid-template-columns: minmax(0, 1fr);
      grid-template-rows: 220px minmax(0, 1fr);
    }

    .skills-view-group-sidebar {
      border-right: 0;
      border-bottom: 1px solid var(--color-line);
    }

    .skills-view-group-member-bar {
      flex-wrap: wrap;
    }

    .skills-view-move-selection,
    .skills-view-move-targets,
    .skills-view-move-form .skills-view-dialog-actions {
      padding-inline: 14px;
    }
  }
}
</style>
