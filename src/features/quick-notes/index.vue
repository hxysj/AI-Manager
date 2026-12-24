<template>
  <section class="quick-notes">
    <aside class="notes-sidebar">
      <section
        v-for="section in navSections"
        :key="section.title"
        class="notes-nav-section"
      >
        <div class="notes-sidebar-heading">
          <span>{{ section.title }}</span
          ><ListFilter :size="15" />
        </div>
        <nav class="notes-nav" :aria-label="section.title">
          <button
            v-for="item in views.filter((item) =>
              section.ids.includes(item.id)
            )"
            :key="item.id"
            type="button"
            class="notes-nav-item"
            :class="{ 'notes-nav-active': view === item.id && !groupId }"
            @click="selectView(item.id)"
          >
            <component
              :is="item.icon"
              :size="16"
              class="notes-nav-icon"
            /><span>{{ item.label }}</span
            ><span
              v-if="item.id === 'reminders' && unread"
              class="notes-count"
              >{{ unread }}</span
            >
          </button>
        </nav>
      </section>
      <div
        v-if="groups.some((folder) => folder.id !== 'inbox')"
        class="notes-sidebar-heading"
      >
        <span>项目分组</span
        ><button
          class="notes-icon"
          type="button"
          title="管理分类与分组"
          @click="organizer = true"
        >
          <Settings2 :size="14" />
        </button>
      </div>
      <nav
        v-if="groups.some((folder) => folder.id !== 'inbox')"
        class="notes-nav"
        aria-label="项目分组"
      >
        <button
          v-for="folder in groups"
          :key="folder.id"
          class="notes-nav-item"
          :class="{ 'notes-nav-active': groupId === folder.id }"
          type="button"
          @click="selectGroup(folder.id)"
        >
          <Folder :size="15" class="notes-nav-icon" /><span>{{
            folder.name
          }}</span>
        </button>
      </nav>
    </aside>
    <main class="notes-main">
      <header class="notes-header">
        <div class="notes-heading">
          <h2 class="notes-title">{{ heading }}</h2>
          <span
            v-if="
              view !== 'reminders' && (view !== 'vault' || vaultStatus.unlocked)
            "
            class="notes-caption-pill"
          >
            {{ filtered.length }} 条记录
          </span>
        </div>
        <div
          v-if="view !== 'vault' || vaultStatus.unlocked"
          class="notes-header-actions"
        >
          <button
            class="notes-button"
            type="button"
            title="打开独立临时画板小窗（快捷键 Alt+Shift+N）"
            @click="openScratchpad"
          >
            <StickyNote :size="14" />
            <span>临时画板</span>
          </button>
          <button class="notes-button" type="button" @click="organizer = true">
            <Layers :size="14" />
            <span>分类与分组</span>
          </button>
          <button
            class="notes-button notes-accent"
            type="button"
            @click="openSmartCapture"
          >
            <Sparkles :size="14" />
            <span>智能记录</span>
          </button>
          <button
            class="notes-button notes-primary"
            type="button"
            @click="newNote"
          >
            <Plus :size="15" />
            <span>新建便签</span>
          </button>
        </div>
      </header>
      <p v-if="error" class="notes-error" role="alert">
        {{ error
        }}<button class="notes-text" type="button" @click="error = ''">
          收起
        </button>
      </p>
      <section v-if="view === 'reminders'" class="notes-reminders">
        <div class="notes-reminder-intro">
          <Bell :size="18" /><span
            >系统通知与应用内记录同步保存。应用完全退出时暂停通知，下次启动补发。</span
          >
        </div>
        <article
          v-for="event in state.events"
          :key="event.id"
          class="notes-event"
          :class="{ 'notes-event-unread': !event.readAt }"
        >
          <Bell :size="17" />
          <div class="notes-event-body">
            <span>{{ event.title }}</span
            ><span class="notes-caption"
              >{{ formatDateTime(event.scheduledAt) }} ·
              {{ eventLabels[event.status] || event.status }}</span
            ><span v-if="event.error" class="notes-error">{{
              event.error
            }}</span>
          </div>
          <button
            class="notes-button"
            type="button"
            @click="edit({ id: event.noteId })"
          >
            查看</button
          ><button
            v-if="!event.readAt"
            class="notes-text"
            type="button"
            @click="reminderAction(event, 'read')"
          >
            已读</button
          ><select
            v-if="event.status !== 'cancelled'"
            class="notes-select"
            aria-label="稍后提醒"
            @change="snooze(event, $event)"
          >
            <option value="">稍后提醒</option>
            <option
              v-for="minutes in [5, 10, 30, 60]"
              :key="minutes"
              :value="minutes"
            >
              {{ minutes }} 分钟后
            </option></select
          ><button
            v-if="eventTask(event)"
            class="notes-text"
            type="button"
            @click="completeEvent(event)"
          >
            完成任务
          </button>
        </article>
        <div v-if="!state.events.length" class="notes-empty">
          <Bell :size="30" /><span>还没有提醒记录</span
          ><span class="notes-caption"
            >为便签或待办设置时间，到点后会在这里留下记录。</span
          >
        </div>
      </section>
      <template v-else>
        <QuickNoteVaultGate
          v-if="view === 'vault' && vaultStatus.unlocked"
          mode="bar"
          :status="vaultStatus"
          @updated="handleVaultUpdated"
        />
        <div v-if="filtersVisible" class="notes-filters">
          <div class="notes-toolbar">
            <label class="notes-search">
              <Search :size="15" />
              <input
                ref="searchInput"
                v-model="search"
                aria-label="搜索便签"
                placeholder="搜索标题、正文、标签或原始记录…"
                @input="scheduleLoad"
              />
              <button
                v-if="search"
                class="notes-search-clear"
                type="button"
                aria-label="清除搜索"
                @click="clearSearch"
              >
                <X :size="14" />
              </button>
            </label>
            <div class="notes-toolbar-actions">
              <button
                class="notes-button notes-filter-button"
                :class="{
                  'notes-filter-active': filterPanelOpen || activeFilterCount
                }"
                type="button"
                :aria-expanded="filterPanelOpen"
                aria-controls="notes-filter-panel"
                @click="filterPanelOpen = !filterPanelOpen"
              >
                <ListFilter :size="15" />筛选
                <span v-if="activeFilterCount" class="notes-filter-count">
                  {{ activeFilterCount }}
                </span>
              </button>
              <div class="notes-view-options">
                <select
                  v-model="groupBy"
                  class="notes-select"
                  aria-label="分组显示"
                >
                  <option value="none">不分组</option>
                  <option value="groupId">按项目分组</option>
                  <option value="categoryId">按分类</option>
                  <option value="date">按日期</option>
                  <option value="status">按任务状态</option>
                </select>
                <select
                  v-model="display"
                  class="notes-select"
                  aria-label="显示方式"
                >
                  <option value="cards">便签卡片</option>
                  <option value="list">紧凑列表</option>
                  <option value="timeline">工作时间线</option>
                </select>
              </div>
              <button
                class="notes-icon"
                type="button"
                title="刷新便签"
                aria-label="刷新便签"
                @click="load"
              >
                <RefreshCw :size="15" />
              </button>
            </div>
          </div>
          <div
            v-show="filterPanelOpen"
            id="notes-filter-panel"
            class="notes-filter-panel"
          >
            <label class="notes-filter-field">
              分类
              <select
                v-model="categoryId"
                class="notes-select"
                aria-label="分类筛选"
                @change="load"
              >
                <option value="">所有分类</option>
                <option
                  v-for="folder in categories"
                  :key="folder.id"
                  :value="folder.id"
                >
                  {{ folder.name }}
                </option>
              </select>
            </label>
            <label class="notes-filter-field">
              记录类型
              <select
                v-model="typeFilter"
                class="notes-select"
                aria-label="记录类型"
              >
                <option value="">全部类型</option>
                <option
                  v-for="type in noteTypes"
                  :key="type.id"
                  :value="type.id"
                >
                  {{ type.label }}
                </option>
              </select>
            </label>
            <label v-if="view === 'worklog'" class="notes-filter-field">
              工作状态
              <select
                v-model="workStatus"
                class="notes-select"
                aria-label="工作状态筛选"
                @change="changeWorkStatus"
              >
                <option value="">所有工作状态</option>
                <option
                  v-for="state in workStates"
                  :key="state.id"
                  :value="state.id"
                >
                  {{ state.label }}
                </option>
                <option value="untracked">未跟踪</option>
              </select>
            </label>
            <div class="notes-filter-field">
              <span>事项日期</span>
              <div class="notes-filter-range">
                <input v-model="fromDate" type="date" aria-label="起始日期" />
                <span>至</span>
                <input v-model="toDate" type="date" aria-label="结束日期" />
              </div>
            </div>
            <button
              v-if="activeFilterCount"
              class="notes-text"
              type="button"
              @click="resetFilters"
            >
              清除筛选
            </button>
          </div>
        </div>
        <div v-if="selected.size" class="notes-bulk">
          <span>已选 {{ selected.size }} 条</span
          ><button class="notes-text" type="button" @click="selectAll">
            选择当前视图</button
          ><select
            class="notes-select"
            aria-label="批量移动分组"
            @change="moveSelected($event)"
          >
            <option value="">移动到…</option>
            <option
              v-for="folder in groups"
              :key="folder.id"
              :value="folder.id"
            >
              {{ folder.name }}
            </option></select
          ><button
            class="notes-text"
            type="button"
            @click="exportNotes('markdown')"
          >
            <Download :size="14" />导出 Markdown</button
          ><button
            class="notes-text"
            type="button"
            @click="exportNotes('json')"
          >
            JSON</button
          ><button
            class="notes-text"
            type="button"
            :disabled="
              !!startingSummary ||
              [...selected].some((id) => summariesByNote.has(id))
            "
            @click="summary()"
          >
            生成工作小结</button
          ><button class="notes-text" type="button" @click="classifySelected">
            AI 补分类</button
          ><button
            class="notes-text"
            type="button"
            @click="
              batchLifecycle(
                view === 'trash' || view === 'archived' ? 'restore' : 'archive'
              )
            "
          >
            {{
              view === "trash" || view === "archived" ? "恢复记录" : "归档"
            }}</button
          ><button
            class="notes-text notes-danger"
            type="button"
            @click="batchLifecycle(view === 'trash' ? 'purge' : 'trash')"
          >
            {{ view === "trash" ? "彻底删除" : "删除" }}</button
          ><button
            class="notes-text"
            type="button"
            @click="selected = new Set()"
          >
            取消选择
          </button>
        </div>
        <section v-if="visibleCaptures.length" class="notes-pending">
          <div class="notes-section-title">
            <Sparkles :size="14" />待整理 · 原文已保留
          </div>
          <article
            v-for="capture in visibleCaptures"
            :key="capture.id"
            class="notes-pending-item"
          >
            <div>
              <span>{{
                capture.source?.type === "summary"
                  ? `工作小结 · ${capture.source.noteIds.length} 条便签`
                  : capture.sourceText.slice(0, 70)
              }}</span
              ><span class="notes-caption">{{
                capture.status === "running"
                  ? capture.source?.type === "summary"
                    ? "正在生成工作小结…"
                    : "AI 正在整理…"
                  : capture.status === "preview"
                    ? "AI 已整理，查看草稿后决定保存或废弃"
                    : capture.error
              }}</span>
            </div>
            <button
              v-if="capture.status === 'running'"
              class="notes-text"
              type="button"
              @click="cancelCapture(capture)"
            >
              取消</button
            ><button
              v-else-if="capture.status === 'preview'"
              class="notes-text"
              type="button"
              @click="reviewDraft(capture)"
            >
              查看草稿</button
            ><template v-else
              ><button class="notes-text" type="button" @click="retry(capture)">
                重试</button
              ><button
                v-if="capture.source?.type !== 'summary'"
                class="notes-text"
                type="button"
                @click="recover(capture)"
              >
                保存原文</button
              ><button
                class="notes-text"
                type="button"
                @click="dismiss(capture)"
              >
                忽略
              </button></template
            >
          </article>
        </section>
        <div
          class="notes-workspace"
          :class="`notes-display-${display}`"
          :aria-busy="loading"
        >
          <section
            v-for="section in sections"
            :key="section.id"
            class="notes-group"
          >
            <h3 v-if="section.title" class="notes-group-title">
              {{ section.title }}<span>{{ section.items.length }}</span>
            </h3>
            <div class="notes-cards">
              <QuickNoteCard
                v-for="note in section.items"
                :key="note.id"
                :note="note"
                :folders="state.folders"
                :next-reminder="nextReminder(note.id)"
                :selected="selected.has(note.id)"
                :summary-capture="summariesByNote.get(note.id)"
                @cancel-summary="cancelCapture"
                @open="edit"
                @reminder="openReminder"
                @select="toggleSelect"
                @pin="pin"
                @task="toggleTask"
                @context="openNoteContextMenu"
              />
            </div>
          </section>
          <div v-if="!filtered.length && !loading" class="notes-empty">
            <NotebookPen :size="34" /><span>{{
              search || activeFilterCount
                ? "没有找到匹配的记录"
                : "从一条便签开始"
            }}</span
            ><span class="notes-caption"
              >记住要做的事，也留下已经完成的事。</span
            ><button class="notes-button" type="button" @click="newNote">
              写一条便签
            </button>
          </div>
          <button
            v-if="state.hasMore"
            class="notes-button notes-load"
            type="button"
            @click="loadMore"
          >
            加载更多
          </button>
        </div>
      </template>
    </main>
    <QuickNoteSmartCapture
      ref="smartCapture"
      :open="smartCaptureOpen"
      :folders="state.folders"
      :providers="providers"
      :codex-accounts="codexAccounts"
      :runtime-models="runtimeModels"
      @close="smartCaptureOpen = false"
      @saved="handleSmartSaved"
    />
    <QuickNoteEditor
      v-if="editing"
      ref="noteEditor"
      :key="editing.id || 'new'"
      :note="editing"
      :folders="state.folders"
      :vault-enabled="vaultStatus.enabled"
      :vault-unlocked="vaultStatus.unlocked"
      :providers="providers"
      :codex-accounts="codexAccounts"
      :runtime-models="runtimeModels"
      @close="editing = null"
      @saved="saved"
    />
    <QuickNoteVaultGate
      v-if="vaultModalOpen"
      mode="modal"
      :status="vaultStatus"
      @updated="handleVaultUpdated"
      @close="vaultModalOpen = false"
    />
    <BaseModal
      v-if="reminderDraft"
      class="notes-quick-reminder"
      title="添加提醒"
      role="dialog"
      aria-modal="true"
      aria-label="添加提醒"
      @close="closeReminder"
      @keydown.esc.stop="closeReminder"
    >
      <form class="notes-quick-reminder-form" @submit.prevent="saveReminder">
        <div class="notes-reminder-note-pill">
          <Bell :size="14" />
          <span>{{ reminderDraft.title || "未命名便签" }}</span>
        </div>
        <div class="notes-reminder-presets">
          <button
            v-for="preset in reminderPresets"
            :key="preset.label"
            type="button"
            class="notes-reminder-preset"
            :disabled="reminderSaving"
            @click="applyReminderPreset(preset.resolve)"
          >
            {{ preset.label }}
          </button>
        </div>
        <label class="notes-reminder-time">
          <span class="notes-reminder-label">提醒时间</span>
          <input
            ref="reminderTimeInput"
            v-model="reminderDraft.localAt"
            type="datetime-local"
            step="1"
            required
            :disabled="reminderSaving"
          />
        </label>
        <p v-if="reminderError" class="notes-reminder-error" role="alert">
          {{ reminderError }}
        </p>
        <div class="notes-quick-reminder-actions">
          <button
            class="notes-button"
            type="button"
            :disabled="reminderSaving"
            @click="closeReminder"
          >
            取消
          </button>
          <button
            class="notes-button notes-primary"
            type="submit"
            :disabled="reminderSaving"
          >
            <Bell :size="14" />
            <span>{{ reminderSaving ? "保存中…" : "保存提醒" }}</span>
          </button>
        </div>
      </form>
    </BaseModal>
    <BaseModal
      v-if="organizer"
      class="notes-organizer-modal"
      title="分类与项目分组"
      description="分类描述事情的性质，项目分组归属具体项目；配置识别别名可帮助 AI 自动匹配已有目录。"
      @close="organizer = false"
    >
      <div class="notes-organizer">
        <div class="notes-organizer-columns">
          <section class="notes-organizer-list-pane">
            <div class="notes-organizer-pane-head">
              <div
                class="notes-organizer-tabs"
                role="tablist"
                aria-label="目录类型筛选"
              >
                <button
                  v-for="tab in organizerTabs"
                  :key="tab.id"
                  type="button"
                  role="tab"
                  class="notes-organizer-tab"
                  :class="{ 'is-active': organizerTab === tab.id }"
                  :aria-selected="organizerTab === tab.id"
                  @click="organizerTab = tab.id"
                >
                  <span>{{ tab.label }}</span>
                  <span class="notes-organizer-tab-count">{{ tab.count }}</span>
                </button>
              </div>
              <button
                class="notes-organizer-new-btn"
                type="button"
                @click="resetFolderDraft"
              >
                <Plus :size="13" />
                <span>新建</span>
              </button>
            </div>

            <div class="notes-organizer-list">
              <button
                v-for="folder in filteredOrganizerFolders"
                :key="folder.id"
                class="notes-folder-row"
                :class="{
                  'is-active': folderDraft.id === folder.id,
                  'is-archived': folder.archived
                }"
                type="button"
                @click="selectFolderDraft(folder)"
              >
                <span class="notes-folder-icon">
                  <Folder v-if="folder.kind === 'group'" :size="15" />
                  <Layers v-else :size="15" />
                </span>
                <div class="notes-folder-info">
                  <div class="notes-folder-title-row">
                    <span class="notes-folder-name">{{ folder.name }}</span>
                    <span
                      class="notes-folder-kind"
                      :class="`is-${folder.kind}`"
                    >
                      {{ folder.kind === "group" ? "项目分组" : "分类" }}
                    </span>
                    <span v-if="folder.archived" class="notes-folder-archived">
                      已归档
                    </span>
                  </div>
                  <span
                    v-if="folder.aliases?.length"
                    class="notes-folder-aliases"
                  >
                    别名：{{ folder.aliases.join("、") }}
                  </span>
                </div>
              </button>
              <div
                v-if="!filteredOrganizerFolders.length"
                class="notes-organizer-empty"
              >
                当前分组下暂无自定义目录，可在右侧创建。
              </div>
            </div>
          </section>

          <form class="notes-folder-form" @submit.prevent="saveFolder">
            <div class="notes-folder-form-head">
              <span class="notes-folder-form-title">
                {{ folderDraft.id ? "编辑目录" : "新建目录" }}
              </span>
              <button
                v-if="folderDraft.id"
                class="notes-text"
                type="button"
                @click="resetFolderDraft"
              >
                切换为新建
              </button>
            </div>

            <div class="notes-folder-field">
              <span class="notes-folder-label">目录类型</span>
              <div class="notes-folder-segments" role="group">
                <button
                  type="button"
                  class="notes-folder-segment"
                  :class="{ 'is-active': folderDraft.kind === 'group' }"
                  :disabled="!!folderDraft.id"
                  @click="folderDraft.kind = 'group'"
                >
                  <Folder :size="13" />
                  <span>项目分组</span>
                </button>
                <button
                  type="button"
                  class="notes-folder-segment"
                  :class="{ 'is-active': folderDraft.kind === 'category' }"
                  :disabled="!!folderDraft.id"
                  @click="folderDraft.kind = 'category'"
                >
                  <Layers :size="13" />
                  <span>分类</span>
                </button>
              </div>
            </div>

            <label class="notes-folder-field">
              <span class="notes-folder-label">目录名称</span>
              <input
                v-model="folderDraft.name"
                class="notes-folder-input"
                placeholder="例如：AI Manager 或 问题排查"
                maxlength="60"
                required
              />
            </label>

            <label class="notes-folder-field">
              <span class="notes-folder-label">AI 识别别名（逗号分隔）</span>
              <input
                v-model="folderDraft.aliasesText"
                class="notes-folder-input"
                placeholder="例如：桌宠，管理器，monkey-thief"
              />
            </label>
            <div v-if="draftAliases.length" class="notes-alias-pills">
              <span
                v-for="alias in draftAliases"
                :key="alias"
                class="notes-alias-pill"
              >
                {{ alias }}
              </span>
            </div>

            <label v-if="folderDraft.id" class="notes-folder-field">
              <span class="notes-folder-label">合并目录（可选）</span>
              <select
                v-model="folderDraft.mergeInto"
                class="notes-folder-input"
              >
                <option value="">保留当前目录</option>
                <option
                  v-for="folder in state.folders.filter(
                    (item) =>
                      item.kind === folderDraft.kind &&
                      item.id !== folderDraft.id
                  )"
                  :key="folder.id"
                  :value="folder.id"
                >
                  合并到 {{ folder.name }}
                </option>
              </select>
            </label>

            <label class="notes-folder-check">
              <input
                v-model="folderDraft.archived"
                class="notes-folder-checkbox"
                type="checkbox"
              />
              <span>归档此目录（归档后不再参与新记录推荐）</span>
            </label>

            <p v-if="folderError" class="notes-organizer-error" role="alert">
              {{ folderError }}
            </p>

            <div class="notes-folder-form-actions">
              <button
                class="notes-button"
                type="button"
                @click="organizer = false"
              >
                关闭
              </button>
              <button class="notes-button notes-primary" type="submit">
                {{ folderDraft.id ? "保存修改" : "创建目录" }}
              </button>
            </div>
          </form>
        </div>
      </div>
    </BaseModal>
    <BaseModal
      v-if="purgeConfirm"
      class="notes-purge-modal"
      title="彻底删除便签"
      role="alertdialog"
      aria-modal="true"
      aria-label="彻底删除便签"
      @close="purgeConfirm = false"
      @keydown.esc.stop="purgeConfirm = false"
      ><p class="notes-purge-message">
        将永久删除所选
        {{ selected.size }} 条便签、原文、历史及提醒记录，此操作无法恢复。
      </p>
      <div class="notes-purge-actions">
        <button
          class="notes-button"
          type="button"
          @click="purgeConfirm = false"
        >
          取消</button
        ><button
          class="notes-button notes-purge-confirm"
          type="button"
          @click="batchLifecycle('purge', true)"
        >
          确认彻底删除
        </button>
      </div></BaseModal
    >
    <Teleport to="body">
      <div
        v-if="contextMenu.open && contextMenu.note"
        ref="contextMenuEl"
        class="notes-context-menu"
        :style="{ left: `${contextMenu.x}px`, top: `${contextMenu.y}px` }"
        role="menu"
        @click.stop
        @contextmenu.prevent
      >
        <button
          class="notes-context-item"
          type="button"
          role="menuitem"
          @click="runContextAction('open')"
        >
          <Pencil :size="14" />
          <span>打开 / 编辑</span>
        </button>
        <button
          class="notes-context-item"
          type="button"
          role="menuitem"
          @click="runContextAction('pin')"
        >
          <Pin :size="14" />
          <span>{{ contextMenu.note.pinned ? "取消置顶" : "置顶便签" }}</span>
        </button>
        <button
          v-if="contextMenu.note.lifecycle === 'active'"
          class="notes-context-item"
          type="button"
          role="menuitem"
          @click="runContextAction('reminder')"
        >
          <Bell :size="14" />
          <span>设置提醒</span>
        </button>
        <button
          class="notes-context-item"
          type="button"
          role="menuitem"
          @click="runContextAction('copy')"
        >
          <Copy :size="14" />
          <span>复制内容</span>
        </button>
        <button
          class="notes-context-item"
          type="button"
          role="menuitem"
          @click="runContextAction('toggle-encrypt')"
        >
          <LockOpen v-if="contextMenu.note.encrypted" :size="14" />
          <Lock v-else :size="14" />
          <span>{{
            contextMenu.note.encrypted ? "解密为普通便签" : "加密此便签"
          }}</span>
        </button>
        <div class="notes-context-divider" role="separator"></div>
        <button
          v-if="contextMenu.note.lifecycle === 'active'"
          class="notes-context-item"
          type="button"
          role="menuitem"
          @click="runContextAction('archive')"
        >
          <Archive :size="14" />
          <span>归档</span>
        </button>
        <button
          v-if="contextMenu.note.lifecycle !== 'active'"
          class="notes-context-item"
          type="button"
          role="menuitem"
          @click="runContextAction('restore')"
        >
          <RotateCcw :size="14" />
          <span>还原</span>
        </button>
        <button
          v-if="contextMenu.note.lifecycle !== 'trash'"
          class="notes-context-item is-danger"
          type="button"
          role="menuitem"
          @click="runContextAction('trash')"
        >
          <Trash2 :size="14" />
          <span>移入回收站</span>
        </button>
        <button
          v-else
          class="notes-context-item is-danger"
          type="button"
          role="menuitem"
          @click="runContextAction('purge')"
        >
          <Trash2 :size="14" />
          <span>彻底删除</span>
        </button>
      </div>
    </Teleport>
  </section>
</template>

<script setup>
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue"
import {
  Archive,
  Bell,
  CheckCheck,
  Clock3,
  Copy,
  Download,
  Folder,
  Mail,
  ListFilter,
  Layers,
  ListTodo,
  Lock,
  LockOpen,
  NotebookPen,
  Pencil,
  Pin,
  Plus,
  RefreshCw,
  RotateCcw,
  Search,
  Settings2,
  Sparkles,
  StickyNote,
  Trash2,
  X
} from "lucide-vue-next"
import BaseModal from "@/components/BaseModal.vue"
import QuickNoteSmartCapture from "./components/QuickNoteSmartCapture.vue"
import QuickNoteCard from "./components/QuickNoteCard.vue"
import QuickNoteEditor from "./components/QuickNoteEditor.vue"
import QuickNoteVaultGate from "@/features/quick-notes/components/QuickNoteVaultGate.vue"
import { createMessage } from "@/utils/message"
import { quickNotesApi } from "@/api/modules/quick-notes"
import { localInput, noteTypes, workStates } from "./constant"
import { formatDateTime } from "@/utils/formatters"
const props = defineProps({
  noteRequest: { type: Object, default: null },
  providers: { type: Array, default: () => [] },
  codexAccounts: { type: Array, default: () => [] },
  runtimeModels: { type: Array, default: () => [] }
})
const state = ref({
  notes: [],
  folders: [],
  reminders: [],
  events: [],
  captures: []
})
const view = ref("all")
const vaultStatus = ref({
  configured: false,
  enabled: false,
  unlocked: false,
  hint: "",
  itemCount: 0
})
async function loadVaultStatus() {
  try {
    const res = await quickNotesApi.invoke("vault-status", {})
    vaultStatus.value = {
      configured: Boolean(res?.configured),
      enabled: Boolean(res?.enabled),
      unlocked: Boolean(res?.unlocked),
      hint: res?.hint || "",
      itemCount: Number(res?.itemCount || 0)
    }
  } catch {
    // 忽略初始化失败，进入加密便签视图时会重新拉取
  }
}
const vaultModalOpen = ref(false)
function formatLocalDateTimeInput(date) {
  const pad = (n) => String(n).padStart(2, "0")
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}T${pad(date.getHours())}:${pad(date.getMinutes())}:00`
}
const reminderPresets = [
  {
    label: "15 分钟后",
    resolve: () => new Date(Date.now() + 15 * 60 * 1000)
  },
  {
    label: "1 小时后",
    resolve: () => new Date(Date.now() + 60 * 60 * 1000)
  },
  {
    label: "今晚 20:00",
    resolve: () => {
      const d = new Date()
      d.setHours(20, 0, 0, 0)
      if (d.getTime() <= Date.now()) d.setDate(d.getDate() + 1)
      return d
    }
  },
  {
    label: "明天 09:00",
    resolve: () => {
      const d = new Date()
      d.setDate(d.getDate() + 1)
      d.setHours(9, 0, 0, 0)
      return d
    }
  }
]
function applyReminderPreset(resolve) {
  if (!reminderDraft.value) return
  reminderError.value = ""
  reminderDraft.value.localAt = formatLocalDateTimeInput(resolve())
}
function handleVaultUpdated(next) {
  vaultStatus.value = {
    configured: Boolean(next?.configured ?? vaultStatus.value.configured),
    enabled: Boolean(next?.enabled ?? vaultStatus.value.enabled),
    unlocked: Boolean(next?.unlocked),
    hint: next?.hint ?? vaultStatus.value.hint,
    itemCount: Number(next?.itemCount ?? vaultStatus.value.itemCount)
  }
  if (vaultStatus.value.enabled && vaultStatus.value.unlocked) {
    if (vaultModalOpen.value) {
      vaultModalOpen.value = false
      editing.value = null
      view.value = "vault"
      groupId.value = ""
      selected.value = new Set()
      load()
    } else if (view.value === "vault") {
      load()
    }
  } else if (view.value === "vault") {
    view.value = "all"
    groupId.value = ""
    selected.value = new Set()
    load()
  }
}
onMounted(loadVaultStatus)
const groupId = ref("")
const categoryId = ref("")
const workStatus = ref("")
const groupBy = ref(localStorage.getItem("quick-notes:group-by") || "none")
const display = ref(localStorage.getItem("quick-notes:display") || "cards")
const typeFilter = ref("")
const fromDate = ref("")
const toDate = ref("")
const search = ref("")
const searchInput = ref(null)
const filtersVisible = ref(true)
const filterPanelOpen = ref(false)
const smartCaptureOpen = ref(false)
const smartCapture = ref(null)
const selected = ref(new Set())
const startingSummary = ref(null)
const loading = ref(false)
const error = ref("")
const folderError = ref("")
const editing = ref(null)
const noteEditor = ref(null)
const reminderDraft = ref(null)
const reminderTimeInput = ref(null)
const reminderSaving = ref(false)
const reminderError = ref("")
let reminderTrigger
const organizer = ref(false)
const organizerTab = ref("all")
const purgeConfirm = ref(false)
const folderDraft = ref({
  kind: "group",
  name: "",
  aliasesText: "",
  archived: false,
  mergeInto: ""
})
const editableFolders = computed(() =>
  state.value.folders.filter(
    (item) => !["inbox", "uncategorized"].includes(item.id)
  )
)
const organizerTabs = computed(() => [
  { id: "all", label: "全部", count: editableFolders.value.length },
  {
    id: "group",
    label: "项目分组",
    count: editableFolders.value.filter((item) => item.kind === "group").length
  },
  {
    id: "category",
    label: "分类",
    count: editableFolders.value.filter((item) => item.kind === "category")
      .length
  }
])
const filteredOrganizerFolders = computed(() =>
  organizerTab.value === "all"
    ? editableFolders.value
    : editableFolders.value.filter((item) => item.kind === organizerTab.value)
)
const draftAliases = computed(() => [
  ...new Set(
    folderDraft.value.aliasesText
      .split(/[,，]+/)
      .map((value) => value.trim())
      .filter(Boolean)
  )
])
function selectFolderDraft(folder) {
  folderError.value = ""
  folderDraft.value = {
    ...folder,
    aliasesText: (folder.aliases || []).join("，"),
    mergeInto: ""
  }
}
function resetFolderDraft() {
  folderError.value = ""
  folderDraft.value = {
    kind: organizerTab.value === "category" ? "category" : "group",
    name: "",
    aliasesText: "",
    archived: false,
    mergeInto: ""
  }
}
const views = [
  { id: "all", label: "全部记录", icon: StickyNote },
  { id: "inbox", label: "收件箱", icon: Mail },
  { id: "todo", label: "待办事项", icon: ListTodo },
  { id: "today", label: "今日提醒", icon: Bell },
  { id: "overdue", label: "已逾期", icon: Clock3 },
  { id: "worklog", label: "工作留痕", icon: NotebookPen },
  { id: "completed", label: "已完成", icon: CheckCheck },
  { id: "reminders", label: "提醒中心", icon: Bell },
  { id: "archived", label: "已归档", icon: Archive },
  { id: "trash", label: "回收站", icon: Trash2 },
  { id: "vault", label: "加密便签", icon: Lock }
]
const navSections = [
  { title: "工作区", ids: ["all", "inbox", "todo"] },
  { title: "提醒", ids: ["today", "overdue"] },
  { title: "私密", ids: ["vault"] },
  {
    title: "归档",
    ids: ["worklog", "completed", "reminders", "archived", "trash"]
  }
]
const eventLabels = {
  pending: "等待通知",
  delivering: "正在投递",
  sent: "已通知",
  failed: "系统通知失败",
  snoozed: "稍后提醒",
  cancelled: "已停止"
}
const groups = computed(() =>
  state.value.folders.filter(
    (folder) => folder.kind === "group" && !folder.archived
  )
)
const categories = computed(() =>
  state.value.folders.filter(
    (folder) => folder.kind === "category" && !folder.archived
  )
)
// 日期范围计作一项，工作状态只在工作留痕视图生效。
const activeFilterCount = computed(
  () =>
    [
      categoryId.value,
      typeFilter.value,
      fromDate.value || toDate.value,
      view.value === "worklog" && workStatus.value
    ].filter(Boolean).length
)
const heading = computed(
  () =>
    state.value.folders.find((folder) => folder.id === groupId.value)?.name ||
    views.find((item) => item.id === view.value)?.label
)
const unread = computed(
  () =>
    state.value.events.filter(
      (event) => !event.readAt && ["sent", "failed"].includes(event.status)
    ).length
)
const filtered = computed(() =>
  state.value.notes.filter((note) => {
    const date =
      note.occurredOn || new Date(note.createdAt).toLocaleDateString("sv-SE")
    if (
      (fromDate.value && date < fromDate.value) ||
      (toDate.value && date > toDate.value)
    )
      return false
    if (typeFilter.value && note.type !== typeFilter.value) return false
    const incomplete =
      note.tasks?.filter(
        (task) => !["completed", "cancelled"].includes(task.status)
      ) || []
    if (view.value === "inbox") return note.groupId === "inbox"
    if (view.value === "todo") return incomplete.length > 0
    if (view.value === "completed")
      return note.tasks?.length && !incomplete.length
    if (view.value === "worklog") return note.type === "worklog"
    if (view.value === "today")
      return state.value.reminders.some(
        (plan) =>
          plan.noteId === note.id &&
          plan.enabled &&
          new Date(plan.nextFireAt).toDateString() === new Date().toDateString()
      )
    if (view.value === "overdue")
      return incomplete.some((task) =>
        task.dueAt
          ? task.dueAt < Date.now()
          : task.dueDate &&
            task.dueDate < new Date().toLocaleDateString("sv-SE")
      )
    return true
  })
)
// 使用任务记录中的来源便签 ID 关联卡片，切换视图或重新打开仍能找到正在生成的任务。
const summariesByNote = computed(() => {
  const summaries = new Map()
  if (startingSummary.value) {
    for (const id of startingSummary.value.source.noteIds) {
      summaries.set(id, startingSummary.value)
    }
  }
  for (const capture of state.value.captures) {
    if (capture.status !== "running" || capture.source?.type !== "summary")
      continue
    for (const id of capture.source.noteIds) {
      summaries.set(id, capture)
    }
  }
  return summaries
})
const visibleCaptures = computed(() => {
  const inAll = view.value === "all" && !groupId.value
  const visibleIds = new Set(filtered.value.map((note) => note.id))
  return state.value.captures.filter((capture) => {
    if (capture.status === "dismissed") return false
    if (capture.source?.type !== "summary") return inAll
    const hasVisibleSource = capture.source.noteIds.some((id) =>
      visibleIds.has(id)
    )
    return capture.status === "running"
      ? inAll && !hasVisibleSource
      : inAll || hasVisibleSource
  })
})
const sections = computed(() => {
  const grouping = display.value === "timeline" ? "date" : groupBy.value
  const buckets = new Map()
  for (const note of filtered.value) {
    let key =
      grouping === "none"
        ? "all"
        : grouping === "date"
          ? note.occurredOn ||
            new Date(note.createdAt).toLocaleDateString("sv-SE")
          : grouping === "status"
            ? note.tasks?.length
              ? note.tasks.every((task) =>
                  ["completed", "cancelled"].includes(task.status)
                )
                ? "已完成"
                : "待完成 / 进行中"
              : "无待办"
            : note[grouping]
    if (!buckets.has(key))
      buckets.set(key, {
        id: key,
        title:
          grouping === "none"
            ? ""
            : ["groupId", "categoryId"].includes(grouping)
              ? state.value.folders.find((folder) => folder.id === key)?.name ||
                "未分类"
              : key,
        items: []
      })
    buckets.get(key).items.push(note)
  }
  return grouping === "date"
    ? [...buckets.values()].sort((a, b) => b.id.localeCompare(a.id))
    : [...buckets.values()]
})
let sequence = 0
let disposed = false
let unsubscribe
let unsubscribeOpen
let searchTimer
let recoverCapture = null
// 模块事件只读取便签数据；序号保护筛选切换和多窗口更新不会被旧请求覆盖。
async function load(more = false, keepLoaded = false) {
  const current = ++sequence
  loading.value = true
  try {
    const loadedCount = keepLoaded ? state.value.notes.length : 0
    const filters = {
      lifecycle: ["trash", "archived"].includes(view.value)
        ? view.value
        : "active",
      encryptedOnly: view.value === "vault",
      search: search.value,
      groupId: groupId.value,
      categoryId: categoryId.value,
      type: view.value === "worklog" ? "worklog" : "",
      workStatus: view.value === "worklog" ? workStatus.value : "",
      offset: more === true ? state.value.notes.length : 0,
      limit: Math.max(300, Math.min(loadedCount, 1000))
    }
    let result = await quickNotesApi.invoke("list", filters)
    // 任务变更时保留已加载的页面，避免来源卡片在生成过程中消失。
    while (
      !disposed &&
      current === sequence &&
      result.hasMore &&
      result.notes.length < loadedCount
    ) {
      const next = await quickNotesApi.invoke("list", {
        ...filters,
        offset: result.notes.length,
        limit: Math.min(filters.limit, loadedCount - result.notes.length)
      })
      result = { ...next, notes: [...result.notes, ...next.notes] }
    }
    if (!disposed && current === sequence)
      state.value = {
        ...state.value,
        ...result,
        reminders: result.reminders ?? state.value.reminders ?? [],
        events: result.events ?? state.value.events ?? [],
        captures: result.captures ?? state.value.captures ?? [],
        calendarRules: result.calendarRules ?? state.value.calendarRules ?? [],
        notes:
          more === true ? [...state.value.notes, ...result.notes] : result.notes
      }
  } catch (failure) {
    if (!disposed) error.value = failure.message || String(failure)
  } finally {
    if (current === sequence) loading.value = false
  }
}
function changeWorkStatus() {
  selected.value = new Set()
  load()
}
function resetFilters() {
  categoryId.value = ""
  typeFilter.value = ""
  fromDate.value = ""
  toDate.value = ""
  if (view.value === "worklog") workStatus.value = ""
  selected.value = new Set()
  load()
}
function scheduleLoad() {
  clearTimeout(searchTimer)
  searchTimer = setTimeout(load, 200)
}
function clearSearch() {
  search.value = ""
  load()
}
function loadMore() {
  load(true)
}
// 顶部工具栏只控制当前便签工作区，其他工具保留各自的交互。
async function focusSearch() {
  selectView("all")
  filtersVisible.value = true
  await nextTick()
  searchInput.value.focus()
}
function toggleFilters() {
  if (editing.value) {
    selectView("all")
    filtersVisible.value = true
  } else filtersVisible.value = !filtersVisible.value
}
function openOrganizer() {
  organizer.value = true
}
defineExpose({ refresh: load, focusSearch, toggleFilters, openOrganizer })
async function selectView(id) {
  if (id === "vault") {
    await loadVaultStatus()
    if (!vaultStatus.value.enabled || !vaultStatus.value.unlocked) {
      vaultModalOpen.value = true
      return
    }
  }
  editing.value = null
  view.value = id
  groupId.value = ""
  selected.value = new Set()
  load()
}
function selectGroup(id) {
  editing.value = null
  view.value = "all"
  groupId.value = id
  selected.value = new Set()
  load()
}
function newNote(occurredOn) {
  recoverCapture = null
  editing.value = {
    groupId: groupId.value || "inbox",
    type: view.value === "worklog" ? "worklog" : "note",
    encrypted: view.value === "vault",
    // 日历入口使用所选日期，普通新建按钮传入的点击事件不作为日期保存。
    occurredOn: typeof occurredOn === "string" ? occurredOn : ""
  }
}
// 智能记录由本模块的预览组件处理，窗口关闭不取消后台分析。
async function openScratchpad() {
  try {
    await quickNotesApi.invoke("scratchpad-open", {})
  } catch (failure) {
    createMessage.error(formatError(failure))
  }
}
function openSmartCapture() {
  smartCaptureOpen.value = true
}
async function reviewDraft(capture) {
  const noteId = capture.source?.editorNoteId
  if (noteId) {
    await edit({ id: noteId })
    if (editing.value?.id !== noteId) return
    await nextTick()
    await noteEditor.value?.openCapture(capture.id)
    return
  }
  smartCaptureOpen.value = true
  await nextTick()
  await smartCapture.value?.resumeCapture(capture.id)
}
async function handleSmartSaved(savedNote, options) {
  await load()
  if (options?.openDetail && savedNote?.id) {
    await edit({ id: savedNote.id })
  }
}
async function edit(note, reminder = false) {
  recoverCapture = null
  try {
    editing.value = await quickNotesApi.invoke("detail", { id: note.id })
    if (reminder) {
      await nextTick()
      await noteEditor.value.openReminders()
    }
  } catch (failure) {
    error.value = String(failure)
  }
}
async function saved() {
  editing.value = null
  if (recoverCapture) {
    await dismiss(recoverCapture)
    recoverCapture = null
  }
  await load()
}
function toggleSelect(id) {
  const items = new Set(selected.value)
  items.has(id) ? items.delete(id) : items.add(id)
  selected.value = items
}
function selectAll() {
  selected.value = new Set(filtered.value.map((note) => note.id))
}
function nextReminder(id) {
  const times = state.value.reminders
    .filter((plan) => plan.noteId === id && plan.enabled)
    .map((plan) => plan.nextFireAt)
  return times.length ? Math.min(...times) : null
}
// 卡片直接设置一次性提醒，已有提醒仍可进入完整管理。
async function openReminder(note) {
  if (nextReminder(note.id)) {
    await edit(note, true)
    return
  }
  reminderTrigger = document.activeElement
  reminderError.value = ""
  reminderDraft.value = {
    id: note.id,
    revision: note.revision,
    title: note.title,
    localAt: localInput(Date.now() + 600000, true)
  }
  await nextTick()
  reminderTimeInput.value?.focus()
}
function closeReminder() {
  if (reminderSaving.value) return
  reminderDraft.value = null
  reminderTrigger?.focus({ preventScroll: true })
  reminderTrigger = null
}
async function saveReminder() {
  if (reminderSaving.value) return
  reminderError.value = ""
  const { id, revision, localAt } = reminderDraft.value
  const at = new Date(localAt).getTime()
  if (!(at > Date.now())) {
    reminderError.value = "提醒时间必须晚于当前时间，请重新选择"
    return
  }
  reminderSaving.value = true
  try {
    await quickNotesApi.invoke("save", {
      id,
      revision,
      appendReminder: {
        at,
        timeZone: Intl.DateTimeFormat().resolvedOptions().timeZone
      }
    })
  } catch (failure) {
    reminderError.value = failure.message || String(failure)
    return
  } finally {
    reminderSaving.value = false
  }
  closeReminder()
  await load()
}
const contextMenuEl = ref(null)
const contextMenu = ref({ open: false, x: 0, y: 0, note: null })
function closeContextMenu() {
  if (contextMenu.value.open) {
    contextMenu.value = { open: false, x: 0, y: 0, note: null }
  }
}
async function openNoteContextMenu(event, note) {
  const menuWidth = 176
  const menuHeight = 268
  const x = Math.min(
    Math.max(8, event.clientX),
    Math.max(8, window.innerWidth - menuWidth - 8)
  )
  const y = Math.min(
    Math.max(8, event.clientY),
    Math.max(8, window.innerHeight - menuHeight - 8)
  )
  contextMenu.value = { open: true, x, y, note }
  await nextTick()
  const el = contextMenuEl.value
  if (el) {
    const rect = el.getBoundingClientRect()
    contextMenu.value.x = Math.min(
      Math.max(8, event.clientX),
      Math.max(8, window.innerWidth - rect.width - 8)
    )
    contextMenu.value.y = Math.min(
      Math.max(8, event.clientY),
      Math.max(8, window.innerHeight - rect.height - 8)
    )
  }
}
function handleContextKeydown(event) {
  if (event.key === "Escape") closeContextMenu()
}
async function runContextAction(action) {
  const note = contextMenu.value.note
  closeContextMenu()
  if (!note) return
  if (action === "open") {
    await edit(note)
    return
  }
  if (action === "pin") {
    await pin(note)
    return
  }
  if (action === "reminder") {
    await openReminder(note)
    return
  }
  if (action === "copy") {
    const text = [note.title, note.content].filter(Boolean).join("\n\n")
    try {
      await navigator.clipboard.writeText(text)
    } catch {
      error.value = "复制失败，请手动打开便签复制"
    }
    return
  }
  if (action === "toggle-encrypt") {
    if (!note.encrypted && !vaultStatus.value.enabled) {
      vaultModalOpen.value = true
      createMessage.warning("请先开启加密便签并设置密码，再加密便签")
      return
    }
    if (note.encrypted && !vaultStatus.value.unlocked) {
      vaultModalOpen.value = true
      createMessage.warning("加密便签已锁定，请先输入密码解锁")
      return
    }
    try {
      const detail = await quickNotesApi.invoke("detail", { id: note.id })
      await quickNotesApi.invoke("save", {
        ...detail,
        encrypted: !detail.encrypted
      })
      createMessage.success(
        detail.encrypted ? "已解密为普通便签" : "已加入加密便签"
      )
      await loadVaultStatus()
      await load()
    } catch (failure) {
      createMessage.error(
        String(failure?.message || failure || "操作失败").replace(
          /^系统调用失败[：:]\s*/,
          ""
        )
      )
    }
    return
  }
  if (action === "purge") {
    if (!window.confirm("确定要彻底删除这条便签吗？删除后无法恢复。")) return
  }
  try {
    await quickNotesApi.invoke(action, {
      id: note.id,
      revision: note.revision
    })
    await loadVaultStatus()
    await load()
  } catch (failure) {
    error.value = failure.message || String(failure)
  }
}
onMounted(() => {
  window.addEventListener("click", closeContextMenu)
  window.addEventListener("scroll", closeContextMenu, true)
  window.addEventListener("blur", closeContextMenu)
  window.addEventListener("keydown", handleContextKeydown)
})
onBeforeUnmount(() => {
  window.removeEventListener("click", closeContextMenu)
  window.removeEventListener("scroll", closeContextMenu, true)
  window.removeEventListener("blur", closeContextMenu)
  window.removeEventListener("keydown", handleContextKeydown)
})
async function pin(note) {
  try {
    await quickNotesApi.invoke("save", { ...note, pinned: !note.pinned })
    await load()
  } catch (failure) {
    error.value = String(failure)
  }
}
async function toggleTask(note, task) {
  try {
    await quickNotesApi.invoke("task-update", {
      id: note.id,
      revision: note.revision,
      taskId: task.id,
      status: task.status === "completed" ? "pending" : "completed"
    })
    await load()
  } catch (failure) {
    error.value = String(failure)
  }
}
async function batchLifecycle(action, confirmed = false) {
  if (action === "purge" && !confirmed) {
    purgeConfirm.value = true
    return
  }
  try {
    for (const note of state.value.notes.filter((item) =>
      selected.value.has(item.id)
    ))
      await quickNotesApi.invoke(action, {
        id: note.id,
        revision: note.revision
      })
    selected.value = new Set()
    purgeConfirm.value = false
    await load()
  } catch (failure) {
    error.value = String(failure)
    await load()
  }
}
async function moveSelected(event) {
  const id = event.target.value
  if (!id) return
  try {
    for (const note of state.value.notes.filter((item) =>
      selected.value.has(item.id)
    ))
      await quickNotesApi.invoke("save", { ...note, groupId: id })
    selected.value = new Set()
    await load()
  } catch (failure) {
    error.value = String(failure)
  }
  event.target.value = ""
}
async function exportNotes(format) {
  try {
    const result = await quickNotesApi.invoke("export", {
      ids: [...selected.value],
      format
    })
    const url = URL.createObjectURL(
      new Blob([result.text], {
        type: format === "json" ? "application/json" : "text/markdown"
      })
    )
    const link = document.createElement("a")
    link.href = url
    link.download = `速记-${new Date().toLocaleDateString("sv-SE")}.${format === "json" ? "json" : "md"}`
    link.click()
    setTimeout(() => URL.revokeObjectURL(url), 1000)
  } catch (failure) {
    error.value = String(failure)
  }
}
async function summary(ids = [...selected.value]) {
  if (
    !ids.length ||
    startingSummary.value ||
    ids.some((id) => summariesByNote.value.has(id))
  )
    return false
  // 提交后先点亮来源卡片，等待持久化任务接管显示。
  startingSummary.value = { source: { noteIds: ids } }
  try {
    await quickNotesApi.invoke("summary", {
      ids,
      requestId: crypto.randomUUID()
    })
    await load(false, true)
    return true
  } catch (failure) {
    error.value = String(failure)
    return false
  } finally {
    startingSummary.value = null
  }
}
// AI 只补默认目录和空标签，已人工整理的字段保持原值。
async function classifySelected() {
  try {
    for (const id of selected.value)
      await quickNotesApi.invoke("classify", {
        noteId: id,
        requestId: crypto.randomUUID()
      })
    await load()
  } catch (failure) {
    error.value = String(failure)
  }
}
async function retry(capture) {
  if (capture.source?.type === "tool-preview") {
    await reviewDraft(capture)
    return
  }
  if (capture.source?.type === "summary") {
    if (await summary(capture.source.noteIds)) await dismiss(capture)
    return
  }
  try {
    await quickNotesApi.invoke("capture", {
      text: capture.sourceText,
      requestId: crypto.randomUUID(),
      source: {
        type: "retry",
        captureId: capture.id,
        timeZone: Intl.DateTimeFormat().resolvedOptions().timeZone
      }
    })
    await dismiss(capture)
  } catch (failure) {
    error.value = String(failure)
  }
}
function recover(capture) {
  if (capture.source?.editorNoteId) {
    return reviewDraft(capture)
  }
  recoverCapture = capture
  editing.value = { content: capture.sourceText }
}
async function dismiss(capture) {
  try {
    await quickNotesApi.invoke("capture-discard", { id: capture.id })
    await load(false, capture.source?.type === "summary")
  } catch (failure) {
    error.value = String(failure)
  }
}
async function cancelCapture(capture) {
  try {
    await quickNotesApi.invoke("capture-cancel", { requestId: capture.id })
    await load(false, capture.source?.type === "summary")
  } catch (failure) {
    error.value = String(failure)
  }
}
async function saveFolder() {
  try {
    await quickNotesApi.invoke("organize", {
      ...folderDraft.value,
      aliases: folderDraft.value.aliasesText
        .split(/[,，]/)
        .map((value) => value.trim())
        .filter(Boolean)
    })
    folderDraft.value = {
      kind: "group",
      name: "",
      aliasesText: "",
      archived: false
    }
    folderError.value = ""
    await load()
  } catch (failure) {
    folderError.value = String(failure)
  }
}
async function reminderAction(event, action, until) {
  try {
    await quickNotesApi.invoke("reminder-action", {
      id: event.id,
      action,
      until
    })
    await load()
  } catch (failure) {
    error.value = String(failure)
  }
}
function snooze(event, change) {
  const minutes = Number(change.target.value)
  change.target.value = ""
  if (minutes) reminderAction(event, "snooze", Date.now() + minutes * 60000)
}
function eventTask(event) {
  const plan = state.value.reminders.find(
    (plan) => plan.id === event.reminderId
  )
  return plan?.taskId || null
}
async function completeEvent(event) {
  try {
    const note = await quickNotesApi.invoke("detail", { id: event.noteId })
    await quickNotesApi.invoke("task-update", {
      id: note.id,
      revision: note.revision,
      taskId: eventTask(event),
      status: "completed"
    })
    await reminderAction(event, "read")
  } catch (failure) {
    error.value = String(failure)
  }
}
// 主日历交给现有的编辑入口处理，工具独立打开时仍直接进入全部记录。
watch(
  () => props.noteRequest,
  (request) => {
    if (request?.id) edit(request)
    else if (request?.date) newNote(request.date)
    else if (request?.smart) openSmartCapture()
  },
  { immediate: true }
)
watch([groupBy, display], () => {
  localStorage.setItem("quick-notes:group-by", groupBy.value)
  localStorage.setItem("quick-notes:display", display.value)
})
onMounted(async () => {
  try {
    const stop = await quickNotesApi.onChanged(() => load(false, true))
    if (disposed) return stop()
    unsubscribe = stop
    unsubscribeOpen = await quickNotesApi.onOpen((note) => {
      if (note.id) edit(note)
      else editing.value = { content: note.content || "" }
    })
    if (disposed) {
      unsubscribeOpen()
      return
    }
    await load()
    if (props.noteRequest) return
    const options = await quickNotesApi.invoke("options")
    if (options.openNoteId) await edit({ id: options.openNoteId })
    else if (typeof options.draft === "string")
      editing.value = { content: options.draft }
  } catch (failure) {
    if (!disposed) error.value = String(failure)
  }
})
onBeforeUnmount(() => {
  disposed = true
  clearTimeout(searchTimer)
  unsubscribe?.()
  unsubscribeOpen?.()
})
</script>

<style scoped lang="less">
.quick-notes {
  display: flex;
  flex: 1;
  gap: 16px;
  min-height: 0;
  height: 100%;
  overflow: hidden;
  color: var(--color-text);
  font-size: var(--font-size-sm);
  background: var(--color-page);
  padding: 4px 2px 12px;

  .notes-button,
  .notes-icon,
  .notes-text {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    flex: none;
    height: 36px;
    padding: 0 12px;
    border: 1px solid var(--color-line);
    border-radius: 8px;
    background: var(--color-panel);
    color: var(--color-text);
    font: inherit;
    font-size: var(--font-size-sm);
    line-height: 1;
    cursor: pointer;
    white-space: nowrap;
    transition:
      border-color 150ms ease,
      background-color 150ms ease,
      color 150ms ease;

    :deep(.lucide) {
      display: block;
      flex: none;
    }

    &:hover:not(:disabled) {
      border-color: var(--color-primary);
      background: var(--color-primary-soft);
      color: var(--color-primary);
    }

    &:disabled {
      opacity: 0.5;
      cursor: not-allowed;
    }
  }

  .notes-accent {
    border-color: var(--color-info-line);
    background: var(--color-primary-soft);
    color: var(--color-primary);

    &:hover:not(:disabled) {
      border-color: var(--color-primary);
      background: var(--color-primary-soft);
      color: var(--color-primary);
    }
  }

  .notes-primary {
    border-color: var(--color-primary-solid);
    background: var(--color-primary-solid);
    color: #ffffff;

    &:hover:not(:disabled) {
      border-color: var(--color-primary);
      background: var(--color-primary);
      color: #ffffff;
    }
  }

  .notes-icon {
    width: 34px;
    height: 34px;
    padding: 0;
    color: var(--color-text-muted);
  }

  .notes-text {
    height: auto;
    padding: 4px 6px;
    border: 0;
    background: transparent;
    color: var(--color-primary);
    font-size: var(--font-size-xs);

    :deep(.lucide) {
      display: block;
      flex: none;
      transform: translateY(-1px);
    }

    &:hover:not(:disabled) {
      background: var(--color-primary-soft);
    }
  }

  .notes-danger {
    color: var(--color-danger);

    &:hover:not(:disabled) {
      background: var(--color-danger-soft);
      color: var(--color-danger);
    }
  }

  .notes-quick-reminder {
    :deep(.base-modal__panel) {
      width: min(420px, calc(100vw - 48px));
    }

    :deep(.base-modal__header) {
      align-items: center;
      padding-bottom: 14px;
    }

    .notes-quick-reminder-form {
      display: flex;
      flex-direction: column;
      gap: 14px;

      .notes-reminder-note-pill {
        display: flex;
        align-items: center;
        gap: 8px;
        padding: 9px 12px;
        border: 1px solid var(--color-line);
        border-radius: 8px;
        background: var(--color-panel-soft);
        color: var(--color-text);
        font-size: var(--font-size-sm);
        min-width: 0;

        :deep(.lucide) {
          flex: none;
          color: var(--color-primary);
          transform: translateY(-0.5px);
        }

        span {
          overflow: hidden;
          text-overflow: ellipsis;
          white-space: nowrap;
        }
      }

      .notes-reminder-presets {
        display: grid;
        grid-template-columns: repeat(4, minmax(0, 1fr));
        gap: 6px;

        .notes-reminder-preset {
          height: 30px;
          padding: 0 6px;
          border: 1px solid var(--color-line);
          border-radius: 7px;
          background: var(--color-panel);
          color: var(--color-text-secondary);
          font: inherit;
          font-size: var(--font-size-xs);
          cursor: pointer;
          transition:
            border-color 0.15s ease,
            background-color 0.15s ease,
            color 0.15s ease;

          &:hover:not(:disabled) {
            border-color: var(--color-info-line);
            background: var(--color-primary-soft);
            color: var(--color-primary);
          }
        }
      }

      .notes-reminder-time {
        display: flex;
        flex-direction: column;
        gap: 6px;

        .notes-reminder-label {
          color: var(--color-text-secondary);
          font-size: var(--font-size-xs);
        }

        :deep(input) {
          height: 38px;
          padding: 0 12px;
          border: 1px solid var(--color-line);
          border-radius: 8px;
          background: var(--color-panel);
          color: var(--color-text);
          font: inherit;
          font-size: var(--font-size-sm);
          font-variant-numeric: tabular-nums;
          transition:
            border-color 0.15s ease,
            box-shadow 0.15s ease;

          &:focus {
            outline: none;
            border-color: var(--color-primary);
            box-shadow: 0 0 0 3px var(--color-primary-soft);
          }
        }
      }

      .notes-reminder-error {
        margin: 0;
        color: var(--color-danger);
        font-size: var(--font-size-xs);
      }

      .notes-quick-reminder-actions {
        display: flex;
        align-items: center;
        justify-content: flex-end;
        gap: 8px;
        margin-top: 2px;
        padding-top: 12px;
        border-top: 1px solid var(--color-line);

        .notes-button {
          height: 34px;
          padding: 0 14px;
        }
      }
    }
  }

  .notes-purge-modal {
    :deep(.base-modal__panel) {
      width: min(460px, calc(100vw - 48px));
      border-radius: 12px;
    }

    :deep(.base-modal__header) {
      padding: 20px 24px 12px;
    }

    :deep(.base-modal__header h2) {
      font: inherit;
      font-size: var(--font-size-base);
    }

    .notes-purge-message {
      margin: 0 0 24px;
      color: var(--color-text-muted);
      font-size: var(--font-size-sm);
      line-height: 1.75;
    }

    .notes-purge-actions {
      display: flex;
      justify-content: flex-end;
      gap: 10px;

      .notes-purge-confirm {
        border-color: var(--color-danger);
        background: var(--color-danger);
        color: var(--color-panel);

        &:hover:not(:disabled) {
          border-color: var(--color-danger);
          color: var(--color-panel);
        }
      }
    }
  }

  .notes-caption {
    color: var(--color-text-muted);
    font-size: var(--font-size-xs);
    line-height: 1.6;
  }

  .notes-select {
    min-width: 100px;
    max-width: 200px;
    height: 36px;
    padding: 0 28px 0 11px;
    border: 1px solid var(--color-line);
    border-radius: 8px;
    background-color: var(--color-panel);
    background-image: url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='14' height='14' viewBox='0 0 24 24' fill='none' stroke='%2364748b' stroke-width='2' stroke-linecap='round' stroke-linejoin='round'%3E%3Cpath d='m6 9 6 6 6-6'/%3E%3C/svg%3E");
    background-repeat: no-repeat;
    background-position: right 9px center;
    background-size: 14px 14px;
    appearance: none;
    -webkit-appearance: none;
    color: var(--color-text);
    font: inherit;
    font-size: var(--font-size-sm);
    cursor: pointer;
    transition:
      border-color 150ms ease,
      background-color 150ms ease;

    &:hover:not(:disabled) {
      border-color: var(--color-primary);
    }
  }

  .notes-sidebar {
    display: flex;
    flex-direction: column;
    flex: 0 0 212px;
    min-height: 0;
    gap: 12px;
    padding: 12px;
    border: 1px solid var(--color-line);
    border-radius: 12px;
    background: var(--color-panel);
    overflow-y: auto;

    &::-webkit-scrollbar {
      width: 6px;
      height: 6px;
    }

    &::-webkit-scrollbar-track {
      background: transparent;
    }

    &::-webkit-scrollbar-thumb {
      border-radius: 999px;
      background: transparent;
    }

    &:hover::-webkit-scrollbar-thumb {
      background: color-mix(in srgb, var(--color-line-strong) 85%, transparent);
    }

    &::-webkit-scrollbar-thumb:hover {
      background: var(--color-text-soft);
    }

    .notes-nav-section {
      padding-bottom: 12px;
      border-bottom: 1px solid var(--color-line);

      &:last-of-type {
        padding-bottom: 0;
        border-bottom: 0;
      }
    }

    .notes-sidebar-heading {
      display: flex;
      align-items: center;
      justify-content: space-between;
      gap: 8px;
      padding: 4px 10px 8px;
      color: var(--color-text-muted);
      font-size: var(--font-size-xs);
      line-height: 1;

      :deep(.lucide) {
        display: block;
        flex: none;
      }

      .notes-icon {
        width: 26px;
        height: 26px;
      }
    }

    .notes-nav {
      display: flex;
      flex-direction: column;
      gap: 4px;

      .notes-nav-item {
        display: flex;
        align-items: center;
        gap: 10px;
        min-height: 36px;
        padding: 0 10px;
        border: 1px solid transparent;
        border-radius: 8px;
        background: transparent;
        color: var(--color-text);
        text-align: left;
        font: inherit;
        font-size: var(--font-size-sm);
        line-height: 1;
        cursor: pointer;
        transition:
          background-color 150ms ease,
          border-color 150ms ease,
          color 150ms ease;

        .notes-nav-icon {
          display: block;
          flex: none;
          color: var(--color-text-muted);
        }

        &:hover {
          background: var(--color-panel-soft);
          color: var(--color-primary);

          .notes-nav-icon {
            color: var(--color-primary);
          }
        }

        &.notes-nav-active {
          border-color: var(--color-info-line);
          background: var(--color-primary-soft);
          color: var(--color-primary);

          .notes-nav-icon {
            color: var(--color-primary);
          }
        }

        .notes-count {
          margin-left: auto;
          padding: 2px 7px;
          border-radius: 999px;
          background: var(--color-primary-soft);
          color: var(--color-primary);
          font-size: var(--font-size-xs);
          line-height: 1;
        }
      }
    }
  }

  .notes-main {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-width: 0;
    min-height: 0;
    gap: 14px;
    padding: 16px 20px;
    border: 1px solid var(--color-line);
    border-radius: 12px;
    background: var(--color-panel);
    overflow-y: auto;

    &::-webkit-scrollbar {
      width: 6px;
      height: 6px;
    }

    &::-webkit-scrollbar-track {
      background: transparent;
    }

    &::-webkit-scrollbar-thumb {
      border-radius: 999px;
      background: transparent;
    }

    &:hover::-webkit-scrollbar-thumb {
      background: color-mix(in srgb, var(--color-line-strong) 85%, transparent);
    }

    &::-webkit-scrollbar-thumb:hover {
      background: var(--color-text-soft);
    }

    .notes-header {
      display: flex;
      align-items: center;
      justify-content: space-between;
      flex: none;
      gap: 12px;

      .notes-heading {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 10px;

        .notes-title {
          margin: 0;
          color: var(--color-text);
          font-size: var(--font-size-xl);
          line-height: 1.25;
        }

        .notes-caption-pill {
          display: inline-flex;
          align-items: center;
          height: 24px;
          padding: 0 9px;
          border: 1px solid var(--color-line);
          border-radius: 999px;
          background: var(--color-panel-soft);
          color: var(--color-text-muted);
          font-size: var(--font-size-xs);
          white-space: nowrap;
        }
      }

      .notes-header-actions {
        display: flex;
        align-items: center;
        gap: 8px;
      }
    }

    .notes-error {
      display: flex;
      align-items: center;
      justify-content: space-between;
      gap: 12px;
      margin: 0;
      padding: 9px 12px;
      border: 1px solid var(--color-danger-line);
      border-radius: 8px;
      background: var(--color-danger-soft);
      color: var(--color-danger);
      font-size: var(--font-size-sm);
    }

    .notes-filters {
      display: flex;
      flex-direction: column;
      flex: none;
      gap: 10px;
      padding: 12px;
      border: 1px solid var(--color-line);
      border-radius: 10px;
      background: var(--color-panel-soft);

      .notes-toolbar {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 8px;

        .notes-search {
          display: flex;
          align-items: center;
          flex: 1 1 220px;
          min-width: 0;
          height: 36px;
          gap: 8px;
          padding: 0 10px;
          border: 1px solid var(--color-line);
          border-radius: 8px;
          color: var(--color-text-muted);
          background: var(--color-panel);

          &:focus-within {
            border-color: var(--color-primary);
          }

          :deep(input) {
            flex: 1;
            min-width: 0;
            padding: 0;
            border: 0;
            outline: 0;
            font: inherit;
            font-size: var(--font-size-sm);
            background: transparent;
            color: var(--color-text);
          }

          .notes-search-clear {
            display: inline-grid;
            width: 22px;
            height: 22px;
            flex: none;
            place-items: center;
            padding: 0;
            border: 0;
            border-radius: 6px;
            background: transparent;
            color: var(--color-text-soft);
            cursor: pointer;

            &:hover {
              background: var(--color-panel-soft);
              color: var(--color-text);
            }
          }
        }

        .notes-toolbar-actions {
          display: flex;
          flex-wrap: wrap;
          align-items: center;
          gap: 8px;

          .notes-filter-button {
            padding-inline: 10px;

            :deep(.lucide) {
              display: block;
              flex: none;
              transform: translateY(-1px);
            }

            &.notes-filter-active {
              border-color: var(--color-info-line);
              background: var(--color-primary-soft);
              color: var(--color-primary);
            }

            .notes-filter-count {
              display: inline-grid;
              place-items: center;
              min-width: 18px;
              height: 18px;
              padding: 0 5px;
              border-radius: 999px;
              background: var(--color-panel);
              font-size: var(--font-size-xs);
            }
          }

          .notes-icon {
            width: 36px;
            height: 36px;
          }

          .notes-view-options {
            display: flex;
            height: 36px;
            border: 1px solid var(--color-line);
            border-radius: 8px;
            background: var(--color-panel);

            .notes-select {
              height: 100%;
              min-width: 0;
              padding: 0 26px 0 11px;
              border: 0;
              border-radius: 7px;
              background-color: transparent;
              line-height: normal;

              &:hover:not(:disabled) {
                border-color: transparent;
                background-color: var(--color-panel-soft);
              }

              & + .notes-select {
                border-left: 1px solid var(--color-line);
                border-top-left-radius: 0;
                border-bottom-left-radius: 0;
              }
            }
          }
        }
      }

      .notes-filter-panel {
        display: flex;
        flex-wrap: wrap;
        align-items: flex-end;
        gap: 10px 12px;
        padding-top: 10px;
        border-top: 1px solid var(--color-line);

        .notes-filter-field {
          display: flex;
          flex-direction: column;
          gap: 5px;
          min-width: 0;
          color: var(--color-text-muted);
          font-size: var(--font-size-xs);

          .notes-select {
            height: 34px;
            padding: 0 9px;
            border-radius: 8px;
            font-size: var(--font-size-sm);
          }

          .notes-filter-range {
            display: flex;
            flex-wrap: wrap;
            align-items: center;
            gap: 7px;

            :deep(input) {
              width: 132px;
              height: 34px;
              min-width: 0;
              padding: 0 8px;
              border: 1px solid var(--color-line);
              border-radius: 8px;
              background: var(--color-panel);
              color: var(--color-text);
              font: inherit;
              font-size: var(--font-size-sm);
            }
          }
        }

        .notes-text {
          min-height: 34px;
          margin-left: auto;
        }
      }
    }

    .notes-bulk {
      position: fixed;
      left: 50%;
      bottom: 20px;
      z-index: 25;
      transform: translateX(-50%);
      width: max-content;
      max-width: calc(100vw - 32px);
      display: flex;
      flex-wrap: nowrap;
      align-items: center;
      gap: 10px;
      padding: 8px 14px;
      border: 1px solid var(--color-info-line);
      border-radius: 12px;
      background: var(--color-panel);
      box-shadow: 0 10px 28px rgba(15, 23, 42, 0.14);
      font-size: var(--font-size-sm);
      white-space: nowrap;
      overflow-x: auto;
    }

    .notes-pending {
      flex: none;
      padding: 12px 14px;
      border: 1px solid var(--color-warning-line);
      border-radius: 10px;
      background: var(--color-warning-soft);

      .notes-section-title {
        display: flex;
        gap: 8px;
        align-items: center;
        color: var(--color-warning);
        font-size: var(--font-size-sm);
      }

      .notes-pending-item {
        display: flex;
        align-items: center;
        gap: 12px;
        padding-top: 10px;

        :deep(div) {
          flex: 1;
          min-width: 0;
          display: flex;
          flex-direction: column;
          gap: 3px;
          font-size: var(--font-size-sm);
          overflow-wrap: anywhere;
        }
      }
    }

    .notes-workspace {
      display: flex;
      flex-direction: column;
      gap: 18px;

      .notes-group {
        .notes-group-title {
          display: flex;
          align-items: center;
          gap: 8px;
          margin: 0 0 12px;
          color: var(--color-text);
          font-size: var(--font-size-base);

          :deep(span) {
            padding: 1px 7px;
            border-radius: 999px;
            background: var(--color-panel-soft);
            color: var(--color-text-muted);
            font-size: var(--font-size-xs);
          }
        }

        .notes-cards {
          display: grid;
          grid-template-columns: repeat(auto-fill, minmax(320px, 1fr));
          align-items: stretch;
          gap: 14px;

          :deep(.quick-note-card) {
            height: 210px;
            overflow: hidden;
          }
        }
      }

      &.notes-display-list {
        .notes-group {
          .notes-cards {
            display: flex;
            flex-direction: column;

            :deep(.quick-note-card) {
              width: 100%;
              height: auto;
              overflow: visible;
            }

            :deep(.note-card-body) {
              -webkit-line-clamp: 2;
            }
          }
        }
      }

      &.notes-display-timeline {
        .notes-group {
          padding-left: 18px;
          border-left: 2px solid var(--color-line);
        }
      }

      .notes-load {
        align-self: center;
        margin: 8px;
      }
    }

    .notes-empty {
      display: flex;
      flex-direction: column;
      align-items: center;
      justify-content: center;
      min-height: 240px;
      gap: 12px;
      border: 1px dashed var(--color-line);
      border-radius: 12px;
      background: var(--color-panel);
      color: var(--color-text-muted);
      font-size: var(--font-size-base);
    }

    .notes-reminders {
      display: flex;
      flex-direction: column;
      gap: 10px;

      .notes-reminder-intro {
        display: flex;
        align-items: center;
        gap: 10px;
        padding: 12px 14px;
        border: 1px solid var(--color-info-line);
        border-radius: 10px;
        background: var(--color-primary-soft);
        color: var(--color-primary);
        font-size: var(--font-size-sm);
      }

      .notes-event {
        display: flex;
        align-items: center;
        gap: 12px;
        padding: 14px;
        border: 1px solid var(--color-line);
        border-radius: 10px;
        background: var(--color-panel);

        &.notes-event-unread {
          border-left: 3px solid var(--color-primary);
        }

        .notes-event-body {
          display: flex;
          flex-direction: column;
          flex: 1;
          min-width: 0;
          gap: 4px;
        }
      }
    }
  }

  .notes-organizer-modal {
    font-family:
      "Microsoft YaHei UI", "Microsoft YaHei", "PingFang SC", "Noto Sans SC",
      sans-serif;

    :deep(.base-modal__panel) {
      width: min(740px, calc(100vw - 48px));
      border-radius: 14px;
    }

    :deep(.base-modal__header) {
      padding: 18px 22px 14px;
      border-bottom: 1px solid var(--color-line);
    }

    :deep(.base-modal__header h2) {
      font-size: var(--font-size-lg);
    }

    :deep(.base-modal__header p) {
      margin-top: 4px;
      font-size: var(--font-size-xs);
    }

    :deep(.base-modal__content) {
      padding: 18px 22px 20px;
    }
  }

  .notes-organizer {
    display: flex;
    flex-direction: column;
    gap: 14px;

    .notes-organizer-columns {
      display: grid;
      grid-template-columns: minmax(0, 1.05fr) minmax(0, 1fr);
      gap: 16px;
      align-items: start;
    }

    .notes-organizer-list-pane {
      display: flex;
      flex-direction: column;
      gap: 10px;
      min-width: 0;

      .notes-organizer-pane-head {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 8px;

        .notes-organizer-tabs {
          display: inline-flex;
          align-items: center;
          gap: 2px;
          padding: 3px;
          border-radius: 8px;
          background: var(--color-panel-soft);

          .notes-organizer-tab {
            display: inline-flex;
            align-items: center;
            gap: 5px;
            height: 28px;
            padding: 0 9px;
            border: 0;
            border-radius: 6px;
            background: transparent;
            color: var(--color-text-muted);
            font: inherit;
            font-size: var(--font-size-xs);
            line-height: 1;
            cursor: pointer;
            white-space: nowrap;
            transition:
              background-color 0.15s ease,
              color 0.15s ease,
              box-shadow 0.15s ease;

            &:hover {
              color: var(--color-text);
            }

            &.is-active {
              background: var(--color-panel);
              color: var(--color-primary);
              box-shadow: 0 1px 2px rgba(15, 23, 42, 0.08);
            }

            .notes-organizer-tab-count {
              color: var(--color-text-soft);
              font-size: var(--font-size-xs);
            }
          }
        }

        .notes-organizer-new-btn {
          display: inline-flex;
          align-items: center;
          gap: 4px;
          height: 28px;
          padding: 0 9px;
          border: 1px solid var(--color-line);
          border-radius: 7px;
          background: var(--color-panel);
          color: var(--color-text-muted);
          font: inherit;
          font-size: var(--font-size-xs);
          line-height: 1;
          cursor: pointer;
          white-space: nowrap;
          transition:
            border-color 0.15s ease,
            background-color 0.15s ease,
            color 0.15s ease;

          :deep(.lucide) {
            display: block;
            flex: none;
          }

          &:hover {
            border-color: var(--color-primary);
            background: var(--color-primary-soft);
            color: var(--color-primary);
          }
        }
      }

      .notes-organizer-list {
        display: flex;
        flex-direction: column;
        gap: 6px;
        max-height: 360px;
        padding-right: 4px;
        overflow-y: auto;

        &::-webkit-scrollbar {
          width: 6px;
          height: 6px;
        }

        &::-webkit-scrollbar-track {
          background: transparent;
        }

        &::-webkit-scrollbar-thumb {
          border-radius: 999px;
          background: transparent;
        }

        &:hover::-webkit-scrollbar-thumb {
          background: color-mix(
            in srgb,
            var(--color-line-strong) 85%,
            transparent
          );
        }

        &::-webkit-scrollbar-thumb:hover {
          background: var(--color-text-soft);
        }

        .notes-folder-row {
          display: flex;
          align-items: center;
          gap: 10px;
          width: 100%;
          padding: 10px 12px;
          border: 1px solid var(--color-line);
          border-radius: 9px;
          background: var(--color-panel);
          color: var(--color-text);
          font: inherit;
          text-align: left;
          cursor: pointer;
          transition:
            border-color 0.15s ease,
            background-color 0.15s ease;

          &:hover {
            border-color: var(--color-line-strong);
            background: var(--color-panel-soft);
          }

          &.is-active {
            border-color: var(--color-primary);
            background: var(--color-primary-soft);

            .notes-folder-icon {
              color: var(--color-primary);
            }
          }

          &.is-archived {
            opacity: 0.72;
          }

          .notes-folder-icon {
            display: inline-grid;
            width: 28px;
            height: 28px;
            flex: none;
            place-items: center;
            border-radius: 7px;
            background: var(--color-panel-soft);
            color: var(--color-text-muted);

            :deep(.lucide) {
              display: block;
            }
          }

          .notes-folder-info {
            display: flex;
            flex: 1;
            min-width: 0;
            flex-direction: column;
            gap: 4px;

            .notes-folder-title-row {
              display: flex;
              align-items: center;
              gap: 6px;
              min-width: 0;

              .notes-folder-name {
                overflow: hidden;
                color: var(--color-text);
                font-size: var(--font-size-sm);
                text-overflow: ellipsis;
                white-space: nowrap;
              }

              .notes-folder-kind {
                flex: none;
                padding: 2px 7px;
                border-radius: 999px;
                background: var(--color-panel-soft);
                color: var(--color-text-muted);
                font-size: var(--font-size-xs);
                line-height: 1;

                &.is-group {
                  background: var(--color-primary-soft);
                  color: var(--color-primary);
                }
              }

              .notes-folder-archived {
                flex: none;
                padding: 2px 7px;
                border-radius: 999px;
                background: var(--color-warning-soft);
                color: var(--color-warning);
                font-size: var(--font-size-xs);
                line-height: 1;
              }
            }

            .notes-folder-aliases {
              overflow: hidden;
              color: var(--color-text-muted);
              font-size: var(--font-size-xs);
              text-overflow: ellipsis;
              white-space: nowrap;
            }
          }
        }

        .notes-organizer-empty {
          padding: 28px 16px;
          border: 1px dashed var(--color-line-strong);
          border-radius: 10px;
          background: var(--color-panel-soft);
          color: var(--color-text-muted);
          font-size: var(--font-size-xs);
          text-align: center;
        }
      }
    }

    .notes-folder-form {
      display: flex;
      min-width: 0;
      flex-direction: column;
      gap: 12px;
      padding: 16px;
      border: 1px solid var(--color-line);
      border-radius: 12px;
      background: var(--color-panel-soft);

      .notes-folder-form-head {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 8px;

        .notes-folder-form-title {
          color: var(--color-text);
          font-size: var(--font-size-sm);
        }
      }

      .notes-folder-field {
        display: flex;
        flex-direction: column;
        gap: 6px;

        .notes-folder-label {
          color: var(--color-text-muted);
          font-size: var(--font-size-xs);
          line-height: 1;
        }

        .notes-folder-input {
          width: 100%;
          min-width: 0;
          height: 36px;
          padding: 0 10px;
          border: 1px solid var(--color-line);
          border-radius: 8px;
          background: var(--color-panel);
          color: var(--color-text);
          font: inherit;
          font-size: var(--font-size-sm);
          transition: border-color 0.15s ease;

          &:hover:not(:disabled) {
            border-color: var(--color-line-strong);
          }

          &:focus {
            border-color: var(--color-primary);
            outline: none;
          }
        }

        .notes-folder-segments {
          display: grid;
          grid-template-columns: repeat(2, minmax(0, 1fr));
          gap: 4px;
          padding: 3px;
          border: 1px solid var(--color-line);
          border-radius: 9px;
          background: var(--color-panel);

          .notes-folder-segment {
            display: inline-flex;
            align-items: center;
            justify-content: center;
            gap: 6px;
            height: 30px;
            border: 0;
            border-radius: 6px;
            background: transparent;
            color: var(--color-text-muted);
            font: inherit;
            font-size: var(--font-size-xs);
            line-height: 1;
            cursor: pointer;
            transition:
              background-color 0.15s ease,
              color 0.15s ease;

            :deep(.lucide) {
              display: block;
              flex: none;
            }

            &:hover:not(:disabled) {
              color: var(--color-text);
            }

            &.is-active {
              background: var(--color-primary-soft);
              color: var(--color-primary);
            }

            &:disabled {
              opacity: 0.6;
              cursor: not-allowed;
            }
          }
        }
      }

      .notes-alias-pills {
        display: flex;
        flex-wrap: wrap;
        gap: 6px;

        .notes-alias-pill {
          padding: 2px 8px;
          border: 1px solid var(--color-info-line);
          border-radius: 999px;
          background: var(--color-primary-soft);
          color: var(--color-primary);
          font-size: var(--font-size-xs);
          line-height: 1.4;
        }
      }

      .notes-folder-check {
        display: inline-flex;
        align-items: center;
        gap: 8px;
        color: var(--color-text-muted);
        font-size: var(--font-size-xs);
        cursor: pointer;

        .notes-folder-checkbox {
          margin: 0;
          accent-color: var(--color-primary);
        }
      }

      .notes-organizer-error {
        margin: 0;
        padding: 8px 10px;
        border: 1px solid var(--color-danger-line);
        border-radius: 8px;
        background: var(--color-danger-soft);
        color: var(--color-danger);
        font-size: var(--font-size-xs);
      }

      .notes-folder-form-actions {
        display: flex;
        justify-content: flex-end;
        gap: 8px;
        padding-top: 6px;
        border-top: 1px solid var(--color-line);
      }
    }
  }
}
</style>

<style lang="less">
.notes-context-menu {
  position: fixed;
  z-index: 2600;
  min-width: 172px;
  padding: 6px;
  border-radius: 10px;
  border: 1px solid var(--color-line-strong, rgba(128, 128, 128, 0.28));
  background: var(--color-surface, #ffffff);
  box-shadow: 0 12px 32px rgba(15, 23, 42, 0.18);
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.notes-context-item {
  width: 100%;
  height: 32px;
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 0 10px;
  border: none;
  border-radius: 7px;
  background: transparent;
  color: var(--color-text, inherit);
  font-size: 13px;
  line-height: 1;
  text-align: left;
  cursor: pointer;

  svg {
    display: block;
    flex: none;
    transform: translateY(-1px);
  }

  span {
    display: inline-flex;
    align-items: center;
    line-height: 1;
  }

  &:hover {
    background: var(--color-surface-hover, rgba(99, 102, 241, 0.1));
  }

  &.is-danger {
    color: #ef4444;

    &:hover {
      background: rgba(239, 68, 68, 0.1);
    }
  }
}

.notes-context-divider {
  height: 1px;
  margin: 4px 6px;
  background: var(--color-line, rgba(128, 128, 128, 0.2));
}
</style>
