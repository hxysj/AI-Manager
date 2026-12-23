<template>
  <Teleport to="body">
    <div class="note-drawer">
      <div class="note-drawer-overlay" @click="$emit('close')"></div>
      <aside
        class="note-drawer-panel"
        :class="`note-color-${form.color || 'sand'}`"
        role="dialog"
        aria-modal="true"
        :aria-label="note.id ? '便签详情' : '新建便签'"
      >
        <div class="note-drawer-accent-bar" aria-hidden="true"></div>
        <form class="note-drawer-form" @submit.prevent="save">
          <header class="note-drawer-head">
            <div class="note-drawer-meta">
              <span class="note-drawer-type-pill">
                <span class="note-drawer-dot" aria-hidden="true"></span>
                <span>{{ currentTypeLabel }}</span>
              </span>
              <span class="note-drawer-location" :title="currentLocationLabel">
                <Folder :size="13" aria-hidden="true" />
                <span class="note-drawer-location-text">{{
                  currentLocationLabel
                }}</span>
              </span>
              <span
                v-if="!isEditing && form.encrypted"
                class="note-drawer-state-pill"
              >
                <Lock :size="12" aria-hidden="true" />
                <span>已加密</span>
              </span>
              <span
                v-if="note.lifecycle && note.lifecycle !== 'active'"
                class="note-drawer-state-pill"
              >
                {{ note.lifecycle === "archived" ? "已归档" : "回收站" }}
              </span>
            </div>
            <div class="note-drawer-head-actions">
              <button
                v-if="!isEditing"
                class="note-drawer-btn is-primary"
                type="button"
                @click="isEditing = true"
              >
                <Pencil :size="14" />
                <span>编辑</span>
              </button>
              <button
                v-if="isEditing && (vaultEnabled || form.encrypted)"
                class="note-drawer-btn"
                :class="{ 'is-accent': form.encrypted }"
                type="button"
                :title="
                  form.encrypted
                    ? '点击取消加密（保存后解密为普通便签）'
                    : '点击加密此便签'
                "
                @click="toggleEncrypted"
              >
                <Lock v-if="form.encrypted" :size="14" />
                <LockOpen v-else :size="14" />
                <span>{{ form.encrypted ? "已加密" : "加密此便签" }}</span>
              </button>
              <span class="note-head-divider" aria-hidden="true"></span>
              <button
                v-if="isEditing"
                class="note-drawer-ghost-icon"
                :class="{ 'is-active': form.pinned }"
                type="button"
                :title="form.pinned ? '取消置顶' : '置顶便签'"
                :aria-label="form.pinned ? '取消置顶' : '置顶便签'"
                @click="form.pinned = !form.pinned"
              >
                <Pin :size="15" :fill="form.pinned ? 'currentColor' : 'none'" />
              </button>
              <button
                v-if="note.id"
                class="note-drawer-ghost-icon"
                type="button"
                title="复制分享"
                aria-label="复制分享"
                @click="share"
              >
                <Share2 :size="15" />
              </button>
              <button
                v-if="note.id && note.lifecycle === 'active'"
                class="note-drawer-ghost-icon"
                type="button"
                title="归档便签"
                aria-label="归档便签"
                @click="archive"
              >
                <Archive :size="15" />
              </button>
              <button
                class="note-drawer-ghost-icon"
                type="button"
                title="关闭详情（Esc）"
                aria-label="关闭便签详情"
                @click="$emit('close')"
              >
                <X :size="16" />
              </button>
            </div>
          </header>

          <div v-if="note.id && isEditing" class="note-drawer-tabs-bar">
            <div
              class="note-drawer-tabs"
              role="tablist"
              aria-label="便签详情视图"
            >
              <button
                v-for="tab in tabs"
                :key="tab.id"
                class="note-drawer-tab"
                :class="{ 'is-active': activeTab === tab.id }"
                type="button"
                role="tab"
                :aria-selected="activeTab === tab.id"
                @click="activeTab = tab.id"
              >
                <span>{{ tab.label }}</span>
                <span v-if="tab.count > 0" class="note-drawer-tab-count">
                  {{ tab.count }}
                </span>
              </button>
            </div>
            <div class="note-drawer-quick-tools">
              <button
                class="note-ghost-mini"
                type="button"
                @click="quickAddTask"
              >
                <Plus :size="13" />
                <span>待办</span>
              </button>
              <button
                class="note-ghost-mini"
                type="button"
                @click="quickAddReminder"
              >
                <Bell :size="13" />
                <span>提醒</span>
              </button>
            </div>
          </div>

          <div class="note-drawer-body">
            <div v-if="!isEditing" class="note-detail-view">
              <div class="note-detail-head">
                <h2 class="note-detail-title">
                  {{ form.title || "未命名便签" }}
                </h2>
                <div class="note-doc-timestamps">
                  <Clock3 :size="12" aria-hidden="true" />
                  <span>创建于 {{ formatDateTime(note.createdAt) }}</span>
                  <template v-if="note.updatedAt">
                    <span>·</span>
                    <span>更新于 {{ formatDateTime(note.updatedAt) }}</span>
                  </template>
                  <template v-if="form.occurredOn">
                    <span>·</span>
                    <span>事项日期 {{ form.occurredOn }}</span>
                  </template>
                </div>
              </div>

              <div class="note-detail-content">
                <MarkdownContent v-if="form.content" :text="form.content" />
                <p v-else class="note-detail-empty">暂无正文内容</p>
              </div>

              <div v-if="parsedTags.length" class="note-detail-tags">
                <span
                  v-for="tag in parsedTags"
                  :key="tag"
                  class="note-detail-tag"
                >
                  #{{ tag }}
                </span>
              </div>

              <section v-if="form.tasks.length" class="note-detail-section">
                <div class="note-detail-section-title">
                  <ListTodo :size="14" />
                  <span>待办事项（{{ form.tasks.length }}）</span>
                </div>
                <ul class="note-detail-list">
                  <li
                    v-for="task in form.tasks"
                    :key="task.id"
                    class="note-detail-list-item"
                    :class="{ 'is-done': task.status === 'completed' }"
                  >
                    <span class="note-detail-bullet" aria-hidden="true"></span>
                    <span class="note-detail-item-text">
                      {{ task.title || "未命名待办" }}
                    </span>
                    <span v-if="task.dueDate" class="note-detail-item-meta">
                      {{ task.dueDate }}
                    </span>
                  </li>
                </ul>
              </section>

              <section v-if="form.reminders.length" class="note-detail-section">
                <div class="note-detail-section-title">
                  <Bell :size="14" />
                  <span>定时提醒（{{ form.reminders.length }}）</span>
                </div>
                <ul class="note-detail-list">
                  <li
                    v-for="(plan, index) in form.reminders"
                    :key="plan.id || index"
                    class="note-detail-list-item"
                  >
                    <span class="note-detail-bullet" aria-hidden="true"></span>
                    <span class="note-detail-item-text">
                      {{
                        plan.nextFireAt
                          ? formatDateTime(plan.nextFireAt)
                          : plan.localAt || "待设置时间"
                      }}
                    </span>
                  </li>
                </ul>
              </section>
            </div>

            <template v-else>
              <div
                v-show="!note.id || activeTab === 'content'"
                class="note-tab-stack"
              >
                <div class="note-doc-header">
                  <input
                    v-model="form.title"
                    class="note-title-input"
                    aria-label="便签标题"
                    placeholder="输入便签标题…"
                    maxlength="160"
                  />
                  <div class="note-doc-timestamps">
                    <Clock3 :size="12" aria-hidden="true" />
                    <span>{{
                      note.createdAt
                        ? `创建于 ${formatDateTime(note.createdAt)}`
                        : "新便签保存在本机"
                    }}</span>
                    <template v-if="note.updatedAt">
                      <span class="note-drawer-sep">·</span>
                      <span>更新于 {{ formatDateTime(note.updatedAt) }}</span>
                    </template>
                  </div>
                </div>

                <QuickNoteBodyEditor v-model="form.content">
                  <template #toolbar-right>
                    <button
                      v-if="!form.encrypted"
                      class="note-inline-ai-btn"
                      :class="{ 'is-busy': organizing }"
                      type="button"
                      :disabled="organizing"
                      title="根据当前输入内容选择模型并智能整理"
                      @click="openDirectOrganize"
                    >
                      <Sparkles :size="14" />
                      <span>{{ organizing ? "整理中…" : "智能整理" }}</span>
                    </button>
                  </template>
                </QuickNoteBodyEditor>

                <div v-if="!note.id" class="note-props-toggle-bar">
                  <div class="note-props-toggle-info">
                    <span class="note-props-toggle-title">类型与颜色</span>
                    <span class="note-props-toggle-summary">
                      {{ currentTypeLabel }} ·
                      {{ colors[form.color || "sand"] || "默认颜色" }}
                    </span>
                  </div>
                  <label
                    class="note-switch"
                    :title="showTypeColor ? '收起类型与颜色' : '展开类型与颜色'"
                  >
                    <input v-model="showTypeColor" type="checkbox" />
                    <span class="note-switch-track"></span>
                  </label>
                </div>

                <section
                  v-if="note.id || showTypeColor"
                  class="note-props-card"
                >
                  <div class="note-props-top-row">
                    <div class="note-prop-group">
                      <span class="note-field-label">记录类型</span>
                      <div
                        class="note-type-segments"
                        role="group"
                        aria-label="记录类型"
                      >
                        <button
                          v-for="type in noteTypes"
                          :key="type.id"
                          type="button"
                          class="note-type-segment"
                          :class="{ 'is-active': form.type === type.id }"
                          @click="form.type = type.id"
                        >
                          {{ type.label }}
                        </button>
                      </div>
                    </div>
                    <div class="note-prop-group">
                      <span class="note-field-label">便签颜色</span>
                      <div
                        class="note-color-swatches"
                        role="group"
                        aria-label="便签颜色"
                      >
                        <button
                          v-for="(label, color) in colors"
                          :key="color"
                          type="button"
                          class="note-color-swatch"
                          :class="[
                            `is-${color}`,
                            { 'is-active': (form.color || 'sand') === color }
                          ]"
                          :title="label"
                          :aria-label="label"
                          :aria-pressed="(form.color || 'sand') === color"
                          @click="form.color = color"
                        >
                          <span class="note-swatch-dot"></span>
                        </button>
                      </div>
                    </div>
                  </div>
                </section>

                <div v-if="!note.id" class="note-props-toggle-bar">
                  <div class="note-props-toggle-info">
                    <span class="note-props-toggle-title">归属与日期</span>
                    <span class="note-props-toggle-summary">
                      {{ currentLocationLabel }}
                      <template v-if="form.occurredOn">
                        · {{ form.occurredOn }}</template
                      >
                    </span>
                  </div>
                  <label
                    class="note-switch"
                    :title="
                      showLocationDate ? '收起归属与日期' : '展开归属与日期'
                    "
                  >
                    <input v-model="showLocationDate" type="checkbox" />
                    <span class="note-switch-track"></span>
                  </label>
                </div>

                <section
                  v-if="note.id || showLocationDate"
                  class="note-props-card"
                >
                  <div class="note-attr-grid">
                    <label class="note-field">
                      <span class="note-field-label">
                        <Folder :size="12" aria-hidden="true" />
                        项目分组
                      </span>
                      <select v-model="form.groupId" class="note-input">
                        <option
                          v-for="folder in groups"
                          :key="folder.id"
                          :value="folder.id"
                        >
                          {{ folder.name }}
                        </option>
                      </select>
                    </label>
                    <label class="note-field">
                      <span class="note-field-label">
                        <Layers :size="12" aria-hidden="true" />
                        分类
                      </span>
                      <select v-model="form.categoryId" class="note-input">
                        <option
                          v-for="folder in categories"
                          :key="folder.id"
                          :value="folder.id"
                        >
                          {{ folder.name }}
                        </option>
                      </select>
                    </label>
                    <label class="note-field">
                      <span class="note-field-label">
                        <CalendarDays :size="12" aria-hidden="true" />
                        事项日期
                      </span>
                      <input
                        v-model="form.occurredOn"
                        class="note-input"
                        type="date"
                      />
                    </label>
                  </div>
                </section>

                <div v-if="!note.id" class="note-props-toggle-bar">
                  <div class="note-props-toggle-info">
                    <span class="note-props-toggle-title">标签</span>
                    <span class="note-props-toggle-summary">
                      {{
                        parsedTags.length
                          ? parsedTags
                              .slice(0, 3)
                              .map((t) => `#${t}`)
                              .join(" ") +
                            (parsedTags.length > 3
                              ? ` 等 ${parsedTags.length} 个`
                              : "")
                          : "未添加标签"
                      }}
                    </span>
                  </div>
                  <label
                    class="note-switch"
                    :title="showTags ? '收起标签' : '展开标签'"
                  >
                    <input v-model="showTags" type="checkbox" />
                    <span class="note-switch-track"></span>
                  </label>
                </div>

                <section v-if="note.id || showTags" class="note-props-card">
                  <div class="note-tags-field">
                    <span class="note-field-label">
                      <Tag :size="12" aria-hidden="true" />
                      标签
                    </span>
                    <div class="note-tags-box" @click="tagInput?.focus()">
                      <span
                        v-for="tag in parsedTags"
                        :key="tag"
                        class="note-tag-pill"
                      >
                        <span>#{{ tag }}</span>
                        <button
                          type="button"
                          class="note-tag-remove"
                          :aria-label="`移除标签 ${tag}`"
                          @click.stop="removeTag(tag)"
                        >
                          <X :size="11" />
                        </button>
                      </span>
                      <input
                        ref="tagInput"
                        v-model="tagDraft"
                        class="note-tag-inline-input"
                        :placeholder="
                          parsedTags.length
                            ? '继续添加标签…'
                            : '输入标签按回车或逗号添加'
                        "
                        @keydown.enter.prevent="commitTagDraft"
                        @keydown="handleTagKeydown"
                        @blur="commitTagDraft"
                      />
                    </div>
                  </div>
                </section>

                <section v-if="form.type === 'worklog'" class="note-card">
                  <div class="note-card-head">
                    <span class="note-card-title">工作进度与留痕</span>
                    <button
                      v-if="note.id && note.type === 'worklog'"
                      class="note-mini-btn"
                      type="button"
                      :disabled="saving || !form.workTracking || !trackingDirty"
                      @click="saveTracking"
                    >
                      仅记录进度
                    </button>
                  </div>
                  <WorkTrackingFields
                    v-model="form.workTracking"
                    :allow-clear="!savedTracking"
                    :disabled="saving"
                  />
                  <label v-if="form.workTracking" class="note-field">
                    <span class="note-field-label">本次更新说明</span>
                    <textarea
                      v-model="form.progressNote"
                      class="note-textarea"
                      rows="2"
                      maxlength="500"
                      :disabled="saving"
                      placeholder="可补充本次变化、阻塞原因或下一步"
                    ></textarea>
                  </label>
                  <p
                    v-if="trackingFeedback"
                    class="note-inline-success"
                    role="status"
                  >
                    {{ trackingFeedback }}
                  </p>
                  <div class="note-two-col">
                    <label
                      v-for="(label, field) in workFields"
                      :key="field"
                      class="note-field"
                    >
                      <span class="note-field-label">{{ label }}</span>
                      <textarea
                        v-model="form.worklog[field]"
                        class="note-textarea"
                        rows="2"
                        :placeholder="`${label}尚未记录时可以留空`"
                      ></textarea>
                    </label>
                  </div>
                </section>
              </div>

              <div v-if="!note.id" class="note-props-toggle-bar">
                <div class="note-props-toggle-info">
                  <span class="note-props-toggle-title">待办与提醒</span>
                  <span class="note-props-toggle-summary">
                    {{
                      form.tasks.length || form.reminders.length
                        ? `${form.tasks.length} 项待办 · ${form.reminders.length} 条提醒`
                        : "按需添加待办事项或定时提醒"
                    }}
                  </span>
                </div>
                <label
                  class="note-switch"
                  :title="showCreateTasks ? '收起待办与提醒' : '展开待办与提醒'"
                >
                  <input v-model="showCreateTasks" type="checkbox" />
                  <span class="note-switch-track"></span>
                </label>
              </div>

              <div
                v-show="note.id ? activeTab === 'tasks' : showCreateTasks"
                class="note-tab-stack"
              >
                <section class="note-card">
                  <div class="note-card-head">
                    <span class="note-card-title">
                      <ListTodo :size="15" />
                      待办事项（{{ form.tasks.length }}）
                    </span>
                    <button
                      type="button"
                      class="note-mini-btn"
                      @click="addTask"
                    >
                      <Plus :size="13" />
                      添加待办
                    </button>
                  </div>
                  <div v-if="!form.tasks.length" class="note-empty-hint">
                    暂无待办事项，点击「添加待办」或使用「智能整理」自动提取。
                  </div>
                  <div
                    v-for="(task, index) in form.tasks"
                    :key="task.id"
                    class="note-sub-card"
                  >
                    <div class="note-task-row">
                      <input
                        v-model="task.title"
                        class="note-input"
                        aria-label="待办内容"
                        placeholder="需要完成什么？"
                      />
                      <select
                        v-model="task.status"
                        class="note-compact-select"
                        aria-label="待办状态"
                      >
                        <option
                          v-for="state in taskStates"
                          :key="state.id"
                          :value="state.id"
                        >
                          {{ state.label }}
                        </option>
                      </select>
                      <select
                        class="note-compact-select"
                        aria-label="待办优先级"
                        :value="task.priority || 'normal'"
                        @change="task.priority = $event.target.value"
                      >
                        <option value="normal">普通</option>
                        <option value="high">优先</option>
                        <option value="low">较低</option>
                      </select>
                      <button
                        type="button"
                        class="note-remove-btn"
                        aria-label="移除待办"
                        title="移除待办"
                        @click="removeTask(index)"
                      >
                        <Trash2 :size="14" />
                      </button>
                    </div>
                    <details class="note-deadline">
                      <summary class="note-deadline-toggle">
                        <CalendarDays :size="13" />
                        <span class="note-deadline-value">{{
                          task.localDueAt?.replace("T", " ") ||
                          task.dueDate ||
                          "设置截止时间"
                        }}</span>
                        <ChevronDown :size="13" class="note-deadline-arrow" />
                      </summary>
                      <div class="note-two-col">
                        <label class="note-field">
                          <span class="note-field-label">截止日期</span>
                          <input
                            v-model="task.dueDate"
                            class="note-input"
                            type="date"
                          />
                        </label>
                        <label class="note-field">
                          <span class="note-field-label">精确截止时间</span>
                          <input
                            v-model="task.localDueAt"
                            class="note-input"
                            type="datetime-local"
                          />
                        </label>
                      </div>
                    </details>
                  </div>
                </section>

                <section ref="reminderSection" class="note-card">
                  <div class="note-card-head">
                    <span class="note-card-title">
                      <Bell :size="15" />
                      定时提醒（{{ form.reminders.length }}）
                    </span>
                    <button
                      type="button"
                      class="note-mini-btn"
                      @click="addReminder"
                    >
                      <Plus :size="13" />
                      添加提醒
                    </button>
                  </div>
                  <div v-if="form.pendingTime" class="note-warning-bar">
                    <span>{{ form.pendingTime }}</span>
                    <button
                      type="button"
                      class="note-mini-btn"
                      @click="form.pendingTime = ''"
                    >
                      已确认
                    </button>
                  </div>
                  <div v-if="!form.reminders.length" class="note-empty-hint">
                    暂未设置提醒。按本机时区触发，托盘运行可准时通知。
                  </div>
                  <div
                    v-for="(plan, index) in form.reminders"
                    :key="plan.id || index"
                    class="note-sub-card"
                  >
                    <div class="note-attr-grid">
                      <label class="note-field">
                        <span class="note-field-label">提醒时间</span>
                        <input
                          v-model="plan.localAt"
                          class="note-input"
                          type="datetime-local"
                          step="1"
                          :min="
                            plan.enabled
                              ? localInput(Date.now() + 1000, true)
                              : undefined
                          "
                          :required="plan.enabled"
                        />
                      </label>
                      <label class="note-field">
                        <span class="note-field-label">关联事项</span>
                        <select v-model="plan.taskId" class="note-input">
                          <option value="">整条便签</option>
                          <option
                            v-for="task in form.tasks"
                            :key="task.id"
                            :value="task.id"
                          >
                            {{ task.title || "未命名待办" }}
                          </option>
                        </select>
                      </label>
                      <label class="note-field">
                        <span class="note-field-label">重复规则</span>
                        <select
                          v-model="plan.schedule.repeat"
                          class="note-input"
                        >
                          <option
                            v-for="option in repeatOptions"
                            :key="option.id"
                            :value="option.id"
                          >
                            {{ option.label }}
                          </option>
                        </select>
                      </label>
                      <label class="note-field">
                        <span class="note-field-label">结束日期</span>
                        <input
                          v-model="plan.localEnd"
                          class="note-input"
                          type="date"
                        />
                      </label>
                      <label class="note-field">
                        <span class="note-field-label">最多次数</span>
                        <input
                          v-model.number="plan.schedule.maxCount"
                          class="note-input"
                          type="number"
                          min="1"
                          placeholder="不限"
                        />
                      </label>
                      <label class="note-field">
                        <span class="note-field-label">提前提醒</span>
                        <select
                          v-model.number="plan.schedule.offsetMinutes"
                          class="note-input"
                          :disabled="
                            !form.tasks.find((task) => task.id === plan.taskId)
                              ?.localDueAt
                          "
                          @change="updateRelative(plan)"
                        >
                          <option :value="0">独立指定时间</option>
                          <option
                            v-for="minutes in [5, 15, 30, 60, 1440]"
                            :key="minutes"
                            :value="minutes"
                          >
                            截止前
                            {{ minutes === 1440 ? "1 天" : `${minutes} 分钟` }}
                          </option>
                        </select>
                      </label>
                    </div>
                    <div
                      v-if="plan.schedule.repeat === 'weekly'"
                      class="note-inline-checks"
                    >
                      <label
                        v-for="(day, weekday) in [
                          '一',
                          '二',
                          '三',
                          '四',
                          '五',
                          '六',
                          '日'
                        ]"
                        :key="weekday"
                        class="note-check-item"
                      >
                        <input
                          v-model="plan.schedule.weekdays"
                          type="checkbox"
                          :value="weekday"
                        />
                        <span>周{{ day }}</span>
                      </label>
                    </div>
                    <label
                      v-if="plan.schedule.repeat === 'monthly'"
                      class="note-field"
                    >
                      <span class="note-field-label">每月日期</span>
                      <input
                        v-model.number="plan.schedule.day"
                        class="note-input"
                        type="number"
                        min="1"
                        max="31"
                        placeholder="默认使用提醒时间的日期"
                      />
                    </label>
                    <div class="note-reminder-bar">
                      <div class="note-inline-checks">
                        <label class="note-check-item">
                          <input v-model="plan.enabled" type="checkbox" />
                          <span>启用</span>
                        </label>
                        <label class="note-check-item">
                          <input
                            v-model="plan.schedule.sound"
                            type="checkbox"
                          />
                          <span>声音</span>
                        </label>
                        <button
                          v-for="minutes in [10, 30, 60]"
                          :key="minutes"
                          type="button"
                          class="note-shortcut-btn"
                          @click="
                            plan.localAt = localInput(
                              Date.now() + minutes * 60000,
                              true
                            )
                          "
                        >
                          {{ minutes }} 分钟后
                        </button>
                        <button
                          type="button"
                          class="note-shortcut-btn"
                          :disabled="
                            !form.tasks.find((task) => task.id === plan.taskId)
                              ?.dueDate
                          "
                          @click="beforeDeadline(plan)"
                        >
                          截止前一天 09:00
                        </button>
                      </div>
                      <button
                        type="button"
                        class="note-remove-btn"
                        title="移除提醒"
                        aria-label="移除提醒"
                        @click="form.reminders.splice(index, 1)"
                      >
                        <Trash2 :size="14" />
                      </button>
                    </div>
                  </div>
                  <p class="note-caption">
                    提醒时间必须晚于当前时间。应用完全退出时暂停通知，下次启动自动补发；归档或删除会暂停提醒。
                  </p>
                </section>
              </div>

              <div
                v-if="note.id"
                v-show="activeTab === 'history'"
                class="note-tab-stack"
              >
                <section class="note-card">
                  <div class="note-card-head">
                    <span class="note-card-title">
                      <Clock3 :size="15" />
                      操作与修订记录（{{ history.length }}）
                    </span>
                  </div>
                  <div v-if="!history.length" class="note-empty-hint">
                    保存后将在这里记录每次修改与进度变化。
                  </div>
                  <div v-else class="note-history-list">
                    <article
                      v-for="entry in history"
                      :key="entry.id"
                      class="note-history-item"
                    >
                      <span class="note-history-dot" aria-hidden="true"></span>
                      <div class="note-history-card">
                        <div class="note-history-head">
                          <div class="note-history-title-wrap">
                            <span class="note-history-label">
                              {{ historyLabel(entry) }}
                            </span>
                            <span
                              class="note-history-actor"
                              :class="{ 'is-ai': entry.actor === 'ai' }"
                            >
                              {{ entry.actor === "ai" ? "AI 整理" : "我" }}
                            </span>
                          </div>
                          <time class="note-history-time">
                            {{ formatDateTime(entry.createdAt) }}
                          </time>
                        </div>
                        <p
                          v-if="entry.after?.progressNote"
                          class="note-history-note"
                        >
                          {{ entry.after.progressNote }}
                        </p>
                        <details
                          v-if="entry.after?.content"
                          class="note-snapshot"
                        >
                          <summary class="note-snapshot-toggle">
                            <ChevronRight
                              :size="13"
                              class="note-snapshot-arrow"
                            />
                            <span>查看当时正文快照</span>
                          </summary>
                          <pre class="note-source-pre">{{
                            entry.after.content
                          }}</pre>
                        </details>
                      </div>
                    </article>
                  </div>
                </section>

                <section v-if="captures.length" class="note-card">
                  <div class="note-card-head">
                    <span class="note-card-title">
                      <Sparkles :size="15" />
                      原始输入存档（{{ captures.length }}）
                    </span>
                  </div>
                  <div
                    v-for="capture in captures"
                    :key="capture.id"
                    class="note-sub-card"
                  >
                    <div class="note-history-meta">
                      <span>{{ formatDateTime(capture.capturedAt) }}</span>
                      <span>·</span>
                      <span>{{ capture.source?.type || "速记" }}</span>
                      <span>·</span>
                      <span>{{ capture.model?.model || "手动" }}</span>
                    </div>
                    <pre class="note-source-pre">{{ capture.sourceText }}</pre>
                    <div
                      v-if="capture.status === 'preview'"
                      class="note-history-meta"
                    >
                      <span>{{
                        appliedCaptureIds.includes(capture.id)
                          ? "已应用，等待保存修改"
                          : "AI 已整理，待确认"
                      }}</span>
                      <button
                        v-if="!appliedCaptureIds.includes(capture.id)"
                        type="button"
                        class="note-drawer-btn is-accent"
                        @click="openCapture(capture.id)"
                      >
                        查看草稿
                      </button>
                    </div>
                    <details
                      v-else-if="
                        capture.status === 'completed' &&
                        capture.result?.content
                      "
                      class="note-snapshot"
                    >
                      <summary class="note-snapshot-toggle">
                        <ChevronRight :size="13" class="note-snapshot-arrow" />
                        <span>查看 AI 整理结果</span>
                      </summary>
                      <pre class="note-source-pre">{{
                        capture.result.content
                      }}</pre>
                    </details>
                  </div>
                </section>
              </div>
            </template>
          </div>

          <footer class="note-drawer-footer">
            <span class="note-footer-status">
              {{
                feedback ||
                (!isEditing
                  ? "查看详情模式，点击右侧编辑修改内容"
                  : note.id
                    ? "修改后点击保存生效"
                    : "新便签尚未保存")
              }}
            </span>
            <div class="note-footer-actions">
              <template v-if="!isEditing">
                <button
                  type="button"
                  class="note-drawer-btn"
                  @click="$emit('close')"
                >
                  关闭
                </button>
                <button
                  type="button"
                  class="note-drawer-btn is-primary"
                  @click="isEditing = true"
                >
                  <Pencil :size="14" />
                  <span>编辑便签</span>
                </button>
              </template>
              <template v-else>
                <button
                  type="button"
                  class="note-drawer-btn"
                  @click="note.id ? (isEditing = false) : $emit('close')"
                >
                  取消
                </button>
                <button
                  v-if="!note.id"
                  type="button"
                  class="note-drawer-btn"
                  @click="saveDraft"
                >
                  存为草稿
                </button>
                <button
                  class="note-drawer-btn is-primary"
                  type="submit"
                  :disabled="saving"
                >
                  <Check :size="14" />
                  <span>{{
                    saving ? "保存中…" : note.id ? "保存修改" : "保存便签"
                  }}</span>
                </button>
              </template>
            </div>
          </footer>
        </form>
      </aside>
    </div>

    <BaseModal
      v-if="smartPickerOpen"
      title="智能整理 · 选择服务商与模型"
      @close="smartPickerOpen = false"
    >
      <div class="note-ai-picker">
        <p class="note-ai-picker-desc">
          将直接发送当前输入框中的内容给所选大模型，整理后的标题、正文、标签与待办会自动填充回当前便签。
        </p>
        <div class="note-ai-picker-preview">
          {{ organizeSourceText }}
        </div>
        <div class="note-ai-picker-model">
          <span class="note-ai-picker-label">服务商与模型</span>
          <AssistantModelSelect
            :settings="organizeModel"
            :providers="providers"
            :codex-accounts="codexAccounts"
            :runtime-models="runtimeModels"
            :persist="false"
            @change="organizeModel = $event"
            @error="error = $event"
          />
        </div>
        <div class="note-ai-picker-actions">
          <button
            class="note-ai-btn"
            type="button"
            @click="smartPickerOpen = false"
          >
            取消
          </button>
          <button
            class="note-ai-btn is-primary"
            type="button"
            :disabled="organizing"
            @click="runDirectOrganize"
          >
            <Sparkles :size="14" />
            <span>开始整理</span>
          </button>
        </div>
      </div>
    </BaseModal>

    <QuickNoteSmartCapture
      ref="smartCapture"
      :open="smartOpen"
      :initial-text="form.content"
      :editor-note-id="note.id || ''"
      apply-only
      :preserve-work-tracking="Boolean(form.workTracking)"
      :folders="folders"
      :providers="providers"
      :codex-accounts="codexAccounts"
      :runtime-models="runtimeModels"
      @close="closeSmartCapture"
      @apply="applyAnalysis"
    />
  </Teleport>
</template>

<script setup>
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue"
import {
  Archive,
  Bell,
  CalendarDays,
  Check,
  ChevronDown,
  ChevronRight,
  Clock3,
  Folder,
  Layers,
  ListTodo,
  Lock,
  LockOpen,
  Pencil,
  Pin,
  Plus,
  Share2,
  Sparkles,
  Tag,
  Trash2,
  X
} from "lucide-vue-next"
import BaseModal from "@/components/BaseModal.vue"
import MarkdownContent from "@/components/MarkdownContent.vue"
import AssistantModelSelect from "@/features/assistant/components/AssistantModelSelect.vue"
import QuickNoteBodyEditor from "@/features/quick-notes/components/QuickNoteBodyEditor.vue"
import QuickNoteSmartCapture from "@/features/quick-notes/components/QuickNoteSmartCapture.vue"
import WorkTrackingFields from "./WorkTrackingFields.vue"
import { quickNotesApi } from "@/api/modules/quick-notes"
import { formatDateTime } from "@/utils/formatters"
import { createMessage } from "@/utils/message"
import {
  emptyNote,
  localInput,
  noteTypes,
  reminderAt,
  repeatOptions,
  taskStates,
  workProgressError,
  workStateLabel
} from "@/features/quick-notes/constant"

const props = defineProps({
  note: { type: Object, default: () => ({}) },
  folders: { type: Array, default: () => [] },
  providers: { type: Array, default: () => [] },
  codexAccounts: { type: Array, default: () => [] },
  runtimeModels: { type: Array, default: () => [] },
  vaultEnabled: { type: Boolean, default: false },
  vaultUnlocked: { type: Boolean, default: false }
})
const emit = defineEmits(["close", "saved"])

// 编辑草稿与详情隔离，取消不会改动卡片，提醒保留原始规则与下一次时间。
const form = ref(JSON.parse(JSON.stringify({ ...emptyNote(), ...props.note })))
const history = ref(props.note.history || [])
const captures = ref(props.note.captures || [])
const appliedCaptureIds = ref([])
const smartCapture = ref(null)
const savedTracking = ref(props.note.workTracking || null)
const activeTab = ref("content")
const trackingFeedback = ref("")
const trackingDirty = computed(
  () =>
    form.value.workTracking?.status !== savedTracking.value?.status ||
    form.value.workTracking?.progress !== savedTracking.value?.progress ||
    Boolean(form.value.progressNote.trim())
)
// 新建草稿预先固定 ID，保存回包丢失后重试也不会新增重复记录。
if (!form.value.id) {
  form.value.id = crypto.randomUUID()
  form.value.revision = 0
}
form.value.worklog = {
  process: "",
  result: "",
  blockers: "",
  next: "",
  ...(form.value.worklog || {})
}
form.value.reminders = (form.value.reminders || []).map((plan) => ({
  ...plan,
  enabled: Boolean(plan.enabled),
  schedule: { weekdays: [], sound: true, ...plan.schedule },
  localAt: localInput(plan.nextFireAt, true),
  localEnd: plan.schedule.endAt
    ? localInput(plan.schedule.endAt).slice(0, 10)
    : ""
}))
form.value.tasks = form.value.tasks.map((task) => ({
  ...task,
  localDueAt: localInput(task.dueAt)
}))
form.value.encrypted = Boolean(form.value.encrypted)
const tags = ref((form.value.tags || []).join("，"))
const tagDraft = ref("")
const saving = ref(false)
const error = ref("")
watch(error, (message) => {
  if (!message) return
  createMessage.error(String(message).replace(/^系统调用失败[：:]\s*/, ""))
  error.value = ""
})
const reminderSection = ref(null)
const tagInput = ref(null)
const smartOpen = ref(false)
const smartPickerOpen = ref(false)
const organizing = ref(false)
const organizeModel = ref({
  targetId: "",
  model: "",
  protocol: "auto",
  reasoningEffort: ""
})
const isEditing = ref(!props.note.id)
watch(
  () => props.note?.id,
  (id) => {
    isEditing.value = !id
  }
)
const showTypeColor = ref(false)
const showLocationDate = ref(false)
const showTags = ref(false)
const showCreateTasks = ref(false)
const organizeSourceText = computed(() => {
  const title = form.value.title?.trim() || ""
  const content = form.value.content?.trim() || ""
  if (title && content && title !== content) return `${title}\n\n${content}`
  return content || title
})
let organizeTimer = null
let organizeDisposed = false
onMounted(async () => {
  try {
    const opts = await quickNotesApi.invoke("options", {})
    if (opts?.model) {
      organizeModel.value = { ...organizeModel.value, ...opts.model }
    }
  } catch {
    // 忽略默认模型读取失败，用户可在弹窗中手动选择
  }
})
onBeforeUnmount(() => {
  organizeDisposed = true
  clearTimeout(organizeTimer)
})
async function openDirectOrganize() {
  error.value = ""
  const sourceText = organizeSourceText.value
  if (!sourceText) {
    error.value = "请先在输入框中填写内容，再使用智能整理"
    return
  }
  if (!organizeModel.value.model) {
    try {
      const opts = await quickNotesApi.invoke("options", {})
      if (opts?.model) {
        organizeModel.value = { ...organizeModel.value, ...opts.model }
      }
    } catch {
      // 忽略默认模型读取失败，用户可在弹窗中手动选择
    }
  }
  smartPickerOpen.value = true
}
async function runDirectOrganize() {
  if (organizing.value) return
  const sourceText = organizeSourceText.value
  if (!sourceText) {
    error.value = "请先在输入框中填写内容，再使用智能整理"
    smartPickerOpen.value = false
    return
  }
  smartPickerOpen.value = false
  organizing.value = true
  error.value = ""
  try {
    const requestId = crypto.randomUUID()
    const capture = await quickNotesApi.invoke("capture", {
      requestId,
      text: sourceText,
      preview: true,
      model: organizeModel.value?.model ? organizeModel.value : undefined,
      source: {
        type: "tool-preview",
        ...(props.note.id ? { editorNoteId: props.note.id } : {}),
        timeZone: Intl.DateTimeFormat().resolvedOptions().timeZone
      }
    })
    const poll = async () => {
      if (organizeDisposed) return
      try {
        const state = await quickNotesApi.invoke("capture-state", {
          requestId: capture.requestId || requestId
        })
        if (organizeDisposed) return
        if (state.status === "running") {
          organizeTimer = window.setTimeout(poll, 1000)
          return
        }
        organizing.value = false
        if (state.status === "preview" && state.result) {
          applyAnalysis(state.result, state.id)
        } else {
          error.value = state.error || "智能整理未完成，原文已保留"
        }
      } catch (failure) {
        if (!organizeDisposed) {
          organizing.value = false
          error.value = failure.message || String(failure)
        }
      }
    }
    await poll()
  } catch (failure) {
    organizing.value = false
    error.value = failure.message || String(failure)
  }
}
const feedback = ref("")

// 草稿仅恢复未保存的新便签，正式便签继续通过 revision 校验保存。
if (!props.note.id && !props.note.content) {
  const draft = localStorage.getItem("quick-notes:new-draft")
  if (draft) {
    const savedDraft = JSON.parse(draft)
    Object.assign(form.value, savedDraft)
    tags.value = (form.value.tags || []).join("，")
    if (props.note.occurredOn) form.value.occurredOn = props.note.occurredOn
  }
}

const groups = computed(() =>
  props.folders.filter(
    (folder) =>
      folder.kind === "group" &&
      (!folder.archived || folder.id === form.value.groupId)
  )
)
const categories = computed(() =>
  props.folders.filter(
    (folder) =>
      folder.kind === "category" &&
      (!folder.archived || folder.id === form.value.categoryId)
  )
)
const parsedTags = computed(() => [
  ...new Set(
    tags.value
      .split(/[,，\n]+/)
      .map((value) => value.trim())
      .filter(Boolean)
  )
])
const currentTypeLabel = computed(
  () => noteTypes.find((item) => item.id === form.value.type)?.label || "便签"
)
const currentLocationLabel = computed(() => {
  const group =
    props.folders.find((folder) => folder.id === form.value.groupId)?.name ||
    "收件箱"
  const category =
    props.folders.find((folder) => folder.id === form.value.categoryId)?.name ||
    "未分类"
  return category && category !== "未分类" ? `${group} · ${category}` : group
})
const tabs = computed(() => [
  { id: "content", label: "正文与属性", count: 0 },
  {
    id: "tasks",
    label: "待办与提醒",
    count: form.value.tasks.length + form.value.reminders.length
  },
  {
    id: "history",
    label: "记录与来源",
    count: history.value.length + captures.value.length
  }
])
const colors = {
  sand: "麦黄",
  mint: "薄荷",
  sky: "天青",
  rose: "浅粉",
  lavender: "雾紫"
}
const workFields = {
  process: "处理过程",
  result: "实际结果",
  blockers: "问题与阻塞",
  next: "下一步计划"
}

function commitTagDraft() {
  const incoming = tagDraft.value
    .split(/[,，\n]+/)
    .map((value) => value.trim())
    .filter(Boolean)
  if (!incoming.length) return
  tags.value = [...new Set([...parsedTags.value, ...incoming])].join("，")
  tagDraft.value = ""
}

function removeTag(target) {
  tags.value = parsedTags.value.filter((item) => item !== target).join("，")
}

function handleTagKeydown(event) {
  if (event.key === "," || event.key === "，") {
    event.preventDefault()
    commitTagDraft()
  } else if (
    event.key === "Backspace" &&
    !tagDraft.value &&
    parsedTags.value.length
  ) {
    removeTag(parsedTags.value[parsedTags.value.length - 1])
  }
}

function toggleEncrypted() {
  if (!form.value.encrypted) {
    if (!props.vaultEnabled) {
      createMessage.warning("请先在左侧「加密便签」中开启并设置密码")
      return
    }
    form.value.encrypted = true
    createMessage.success("已标记为加密便签，保存后生效")
  } else {
    form.value.encrypted = false
    createMessage.success("已取消加密，保存后将还原为普通便签")
  }
}

function saveDraft() {
  commitTagDraft()
  localStorage.setItem(
    "quick-notes:new-draft",
    JSON.stringify({ ...form.value, tags: parsedTags.value })
  )
  feedback.value = "草稿已保存在本机"
}

async function refreshCaptures() {
  if (!props.note.id) return
  try {
    const detail = await quickNotesApi.invoke("detail", { id: props.note.id })
    captures.value = detail.captures || []
  } catch (failure) {
    error.value = failure.message || String(failure)
  }
}

async function closeSmartCapture() {
  smartOpen.value = false
  await refreshCaptures()
}

async function openCapture(id) {
  smartOpen.value = true
  await nextTick()
  await smartCapture.value?.resumeCapture(id)
}

function applyAnalysis(note, captureId) {
  for (const field of [
    "title",
    "content",
    "type",
    "occurredOn",
    "pendingTime"
  ]) {
    if (
      field === "type" &&
      form.value.type === "worklog" &&
      form.value.workTracking
    )
      continue
    if (note[field] !== undefined && note[field] !== null) {
      form.value[field] = note[field]
    }
  }
  // 逐字段合并工作留痕非空项，避免空串冲掉已有人工记录。
  if (note.worklog && typeof note.worklog === "object") {
    for (const key of Object.keys(workFields)) {
      const value = String(note.worklog[key] || "").trim()
      if (value) form.value.worklog[key] = value
    }
  }
  // 智能整理只补未设置的进度，不覆盖人工选择。
  if (
    form.value.type === "worklog" &&
    !form.value.workTracking &&
    note.workTracking
  ) {
    form.value.workTracking = note.workTracking
  }
  for (const [field, fallback] of [
    ["groupId", "inbox"],
    ["categoryId", "uncategorized"]
  ]) {
    if (
      note[field] &&
      (form.value[field] === fallback || note[field] !== fallback)
    ) {
      form.value[field] = note[field]
    }
  }
  // 应用建议时保留已有任务与提醒，重名任务复用原 ID。
  const taskIds = new Map()
  for (const task of note.tasks || []) {
    const existing = form.value.tasks.find(
      (item) => item.title.trim() === task.title.trim()
    )
    taskIds.set(task.id, existing?.id || task.id)
    if (!existing) {
      form.value.tasks.push({ ...task, localDueAt: localInput(task.dueAt) })
    }
  }
  tags.value = [
    ...new Set([
      ...parsedTags.value,
      ...(note.tags || []).map((tag) => tag.trim()).filter(Boolean)
    ])
  ].join("，")
  form.value.reminders.push(
    ...(note.reminders || []).map((plan) => ({
      ...plan,
      taskId: taskIds.get(plan.taskId) || plan.taskId,
      localAt: localInput(plan.nextFireAt, true),
      localEnd: ""
    }))
  )
  activeTab.value = "content"
  if (!props.note.id) {
    if (form.value.type && form.value.type !== "note") {
      showTypeColor.value = true
    }
    if (
      form.value.occurredOn ||
      (form.value.groupId && form.value.groupId !== "inbox") ||
      (form.value.categoryId && form.value.categoryId !== "uncategorized")
    ) {
      showLocationDate.value = true
    }
    if (parsedTags.value.length > 0) {
      showTags.value = true
    }
    if (form.value.tasks.length > 0 || form.value.reminders.length > 0) {
      showCreateTasks.value = true
    }
  }
  if (captureId && !appliedCaptureIds.value.includes(captureId)) {
    appliedCaptureIds.value.push(captureId)
  }
  createMessage.success("已应用 AI 优化结果，点击「保存修改」后生效。")
}

async function share() {
  try {
    await navigator.clipboard.writeText(
      `# ${form.value.title}\n\n${form.value.content}`
    )
    feedback.value = "已复制便签内容"
  } catch (failure) {
    error.value = failure.message || String(failure)
  }
}

async function archive() {
  try {
    const result = await quickNotesApi.invoke("archive", {
      id: props.note.id,
      revision: form.value.revision
    })
    emit("saved", result)
  } catch (failure) {
    error.value = failure.message || String(failure)
  }
}

function addTask() {
  form.value.tasks.push({
    id: crypto.randomUUID(),
    title: "",
    status: "pending",
    priority: "normal",
    dueDate: ""
  })
}

function quickAddTask() {
  activeTab.value = "tasks"
  addTask()
}

// 删除待办同时移除其提醒，避免保存一个失去关联的通知计划。
function removeTask(index) {
  const task = form.value.tasks[index]
  form.value.reminders = form.value.reminders.filter(
    (plan) => plan.taskId !== task.id
  )
  form.value.tasks.splice(index, 1)
}

function addReminder() {
  form.value.reminders.push({
    taskId: "",
    enabled: true,
    localAt: localInput(Date.now() + 600000, true),
    localEnd: "",
    schedule: {
      weekdays: [],
      sound: true,
      repeat: "once",
      timeZone: Intl.DateTimeFormat().resolvedOptions().timeZone
    }
  })
}

function quickAddReminder() {
  activeTab.value = "tasks"
  addReminder()
}

// 卡片提醒入口直接定位编辑器中的提醒；没有启用的计划时预填十分钟后的新提醒。
async function openReminders() {
  isEditing.value = true
  activeTab.value = "tasks"
  if (!form.value.reminders.some((plan) => plan.enabled)) addReminder()
  await nextTick()
  const index = form.value.reminders.findIndex((plan) => plan.enabled)
  const target = reminderSection.value?.querySelectorAll(
    'input[type="datetime-local"]'
  )[index]
  target?.scrollIntoView({ block: "center" })
  target?.focus({ preventScroll: true })
}
defineExpose({ openReminders, openCapture })

// 相对提醒同步展示实际时间，后端也按任务截止时间重新校验。
function updateRelative(plan) {
  const task = form.value.tasks.find((item) => item.id === plan.taskId)
  if (plan.schedule.offsetMinutes && task?.localDueAt) {
    plan.localAt = localInput(
      new Date(task.localDueAt).getTime() - plan.schedule.offsetMinutes * 60000,
      true
    )
  }
}

watch(
  () =>
    form.value.tasks.map((task) => `${task.id}:${task.localDueAt}`).join("|"),
  () => {
    for (const plan of form.value.reminders) updateRelative(plan)
  }
)

function beforeDeadline(plan) {
  const task = form.value.tasks.find((item) => item.id === plan.taskId)
  if (task?.dueDate) {
    const at = new Date(`${task.dueDate}T09:00`)
    at.setDate(at.getDate() - 1)
    plan.localAt = localInput(at.getTime(), true)
  }
}

async function save() {
  if (saving.value) return
  commitTagDraft()
  error.value =
    form.value.type === "worklog"
      ? workProgressError(form.value.workTracking)
      : ""
  if (error.value) {
    activeTab.value = "content"
    return
  }
  // 提交时重新核对当前时间，避免编辑期间时间已过或提前提醒落在过去。
  if (
    form.value.reminders.some(
      (plan) => plan.enabled && !(reminderAt(plan) > Date.now())
    )
  ) {
    activeTab.value = "tasks"
    error.value = "提醒时间必须晚于当前时间，请重新选择"
    return
  }
  saving.value = true
  try {
    const payload = {
      ...form.value,
      ...(appliedCaptureIds.value.length
        ? { appliedCaptureIds: appliedCaptureIds.value }
        : {}),
      tags: parsedTags.value,
      occurredOn: form.value.occurredOn || null,
      tasks: form.value.tasks
        .filter((task) => task.title?.trim())
        .map(({ localDueAt, ...task }) => ({
          ...task,
          dueAt: localDueAt ? new Date(localDueAt).getTime() : null
        })),
      reminders: form.value.reminders.map((plan) => ({
        id: plan.id,
        taskId: plan.taskId,
        enabled: plan.enabled,
        nextFireAt: reminderAt(plan),
        schedule: {
          ...plan.schedule,
          at: reminderAt(plan),
          endAt: plan.localEnd
            ? new Date(`${plan.localEnd}T23:59:59`).getTime()
            : null,
          maxCount: plan.schedule.maxCount || null
        }
      }))
    }
    const saved = await quickNotesApi.invoke("save", payload)
    if (!props.note.id) localStorage.removeItem("quick-notes:new-draft")
    emit("saved", saved)
  } catch (failure) {
    error.value = failure.message || String(failure)
  } finally {
    saving.value = false
  }
}

// 仅提交进度，正文、待办和提醒继续留在原编辑草稿中。
async function saveTracking() {
  if (saving.value || !trackingDirty.value || !form.value.workTracking) return
  trackingFeedback.value = ""
  error.value = workProgressError(form.value.workTracking)
  if (error.value) return
  saving.value = true
  try {
    const saved = await quickNotesApi.invoke("save", {
      id: form.value.id,
      revision: form.value.revision,
      workTracking: form.value.workTracking,
      progressNote: form.value.progressNote
    })
    form.value.revision = saved.revision
    savedTracking.value = saved.workTracking
    form.value.workTracking = saved.workTracking
    form.value.progressNote = ""
    trackingFeedback.value = "已记录进度"
    const detail = await quickNotesApi.invoke("detail", { id: saved.id })
    history.value = detail.history
  } catch (failure) {
    error.value = failure.message || String(failure)
  } finally {
    saving.value = false
  }
}

// 操作记录从修订快照中展示状态和完成度的变化。
function historyLabel(entry) {
  const before = entry.before?.workTracking
  const after = entry.after?.workTracking
  const description = (tracking) =>
    workStateLabel(tracking) +
    (tracking?.progress != null ? ` · ${tracking.progress}%` : "")
  if (entry.operation === "create") {
    return after ? `创建了便签 · ${description(after)}` : "创建了便签"
  }
  if (entry.operation !== "progress") return "更新了便签内容"
  return before?.status === after?.status &&
    before?.progress === after?.progress
    ? `补充进展 · ${description(after)}`
    : `${description(before)} → ${description(after)}`
}

function handleKeydown(event) {
  if (event.key === "Escape" && !smartOpen.value) emit("close")
}

let unsubscribeCaptures
let editorDisposed = false
onMounted(async () => {
  window.addEventListener("keydown", handleKeydown)
  if (!props.note.id) return
  try {
    const stop = await quickNotesApi.onChanged((event) => {
      if (event?.captureId && activeTab.value === "history") refreshCaptures()
    })
    if (editorDisposed) stop()
    else unsubscribeCaptures = stop
  } catch (failure) {
    if (!editorDisposed) error.value = failure.message || String(failure)
  }
})
watch(activeTab, (tab) => {
  if (tab === "history") refreshCaptures()
})
onBeforeUnmount(() => {
  editorDisposed = true
  unsubscribeCaptures?.()
  window.removeEventListener("keydown", handleKeydown)
})
</script>

<style scoped lang="less">
.note-detail-view {
  display: flex;
  flex-direction: column;
  gap: 16px;

  .note-detail-head {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding-bottom: 14px;
    border-bottom: 1px solid var(--color-line);

    .note-detail-title {
      margin: 0;
      color: var(--color-text);
      font-size: 20px;
      line-height: 1.4;
      word-break: break-word;
    }
  }

  .note-detail-content {
    min-height: 120px;
    color: var(--color-text);
    font-size: var(--font-size-sm);
    line-height: 1.75;
    word-break: break-word;

    .note-detail-empty {
      margin: 0;
      color: var(--color-text-muted);
    }
  }

  .note-detail-tags {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;

    .note-detail-tag {
      display: inline-flex;
      align-items: center;
      height: 24px;
      padding: 0 10px;
      border: 1px solid var(--color-line);
      border-radius: 999px;
      background: var(--color-panel-soft);
      color: var(--color-text-secondary);
      font-size: var(--font-size-xs);
    }
  }

  .note-detail-section {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 12px 14px;
    border: 1px solid var(--color-line);
    border-radius: 10px;
    background: var(--color-panel-soft);

    .note-detail-section-title {
      display: inline-flex;
      align-items: center;
      gap: 6px;
      color: var(--color-text);
      font-size: var(--font-size-sm);

      :deep(.lucide) {
        display: block;
        flex: none;
        transform: translateY(-1px);
      }
    }

    .note-detail-list {
      display: flex;
      flex-direction: column;
      gap: 6px;
      margin: 0;
      padding: 0;
      list-style: none;

      .note-detail-list-item {
        display: flex;
        align-items: center;
        gap: 8px;
        padding: 6px 10px;
        border: 1px solid var(--color-line);
        border-radius: 8px;
        background: var(--color-panel);
        color: var(--color-text);
        font-size: var(--font-size-sm);

        &.is-done {
          color: var(--color-text-muted);
          text-decoration: line-through;
        }

        .note-detail-bullet {
          width: 6px;
          height: 6px;
          flex: none;
          border-radius: 50%;
          background: var(--color-primary);
        }

        .note-detail-item-text {
          flex: 1;
          min-width: 0;
          word-break: break-word;
        }

        .note-detail-item-meta {
          flex: none;
          color: var(--color-text-muted);
          font-size: var(--font-size-xs);
        }
      }
    }
  }
}

.note-inline-ai-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 5px;
  height: 28px;
  padding: 0 10px;
  border: 1px solid var(--color-info-line);
  border-radius: 6px;
  background: var(--color-primary-soft);
  color: var(--color-primary);
  font: inherit;
  font-size: var(--font-size-xs);
  line-height: 1;
  white-space: nowrap;
  cursor: pointer;
  transition:
    background-color 0.15s ease,
    opacity 0.15s ease;

  :deep(.lucide) {
    display: block;
    flex: none;
    transform: translateY(-1px);
  }

  &:hover:not(:disabled) {
    filter: brightness(0.97);
  }

  &:disabled {
    opacity: 0.65;
    cursor: wait;
  }
}

.note-props-toggle-bar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  padding: 10px 14px;
  border: 1px solid var(--color-line);
  border-radius: 10px;
  background: var(--color-panel-soft);

  .note-props-toggle-info {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    overflow: hidden;

    .note-props-toggle-title {
      flex: none;
      font-size: var(--font-size-sm);
      color: var(--color-text);
    }

    .note-props-toggle-summary {
      font-size: var(--font-size-xs);
      color: var(--color-text-muted);
      overflow: hidden;
      text-overflow: ellipsis;
      white-space: nowrap;
    }
  }

  .note-switch {
    position: relative;
    display: inline-flex;
    align-items: center;
    flex: none;
    cursor: pointer;

    input {
      position: absolute;
      opacity: 0;
      width: 0;
      height: 0;
    }

    .note-switch-track {
      width: 34px;
      height: 20px;
      border-radius: 999px;
      background: var(--color-line-strong, #cbd5e1);
      position: relative;
      transition: background-color 0.18s ease;

      &::after {
        content: "";
        position: absolute;
        top: 2px;
        left: 2px;
        width: 16px;
        height: 16px;
        border-radius: 50%;
        background: #fff;
        box-shadow: 0 1px 3px rgba(0, 0, 0, 0.2);
        transition: transform 0.18s ease;
      }
    }

    input:checked + .note-switch-track {
      background: var(--color-primary);

      &::after {
        transform: translateX(14px);
      }
    }
  }
}

.note-ai-picker {
  display: flex;
  flex-direction: column;
  gap: 12px;

  .note-ai-picker-desc {
    margin: 0;
    font-size: var(--font-size-xs);
    line-height: 1.6;
    color: var(--color-text-muted);
  }

  .note-ai-picker-preview {
    max-height: 120px;
    overflow-y: auto;
    padding: 10px 12px;
    border-radius: 8px;
    border: 1px solid var(--color-line);
    background: var(--color-panel-soft);
    font-size: var(--font-size-xs);
    line-height: 1.55;
    white-space: pre-wrap;
    color: var(--color-text);
  }

  .note-ai-picker-model {
    display: flex;
    flex-direction: column;
    gap: 6px;

    .note-ai-picker-label {
      font-size: var(--font-size-xs);
      color: var(--color-text-secondary);
    }
  }

  .note-ai-picker-actions {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 4px;
    padding-top: 12px;
    border-top: 1px solid var(--color-line);

    .note-ai-btn {
      display: inline-flex;
      align-items: center;
      justify-content: center;
      gap: 6px;
      height: 34px;
      padding: 0 14px;
      border: 1px solid var(--color-line);
      border-radius: 8px;
      background: var(--color-panel);
      color: var(--color-text);
      font: inherit;
      font-size: var(--font-size-sm);
      line-height: 1;
      cursor: pointer;
      transition:
        background-color 0.15s ease,
        border-color 0.15s ease,
        opacity 0.15s ease;

      :deep(.lucide) {
        display: block;
        flex: none;
        transform: translateY(-1px);
      }

      &:hover:not(:disabled) {
        background: var(--color-panel-soft);
      }

      &.is-primary {
        border-color: var(--color-primary);
        background: var(--color-primary);
        color: #fff;

        &:hover:not(:disabled) {
          filter: brightness(0.96);
        }
      }

      &:disabled {
        opacity: 0.6;
        cursor: not-allowed;
      }
    }
  }
}
.note-drawer {
  position: fixed;
  inset: 0;
  z-index: 35;
  .note-drawer-overlay {
    position: absolute;
    inset: 0;
    background: rgba(15, 23, 42, 0.24);
  }
  .note-drawer-panel {
    --note-accent: #d97706;
    position: absolute;
    top: 0;
    right: 0;
    bottom: 0;
    display: flex;
    width: min(740px, 100%);
    flex-direction: column;
    overflow: hidden;
    border-left: 1px solid var(--color-line);
    background: var(--color-panel);
    box-shadow: -12px 0 36px -12px rgba(15, 23, 42, 0.16);
    &.note-color-mint {
      --note-accent: #0d9488;
    }
    &.note-color-sky {
      --note-accent: #2563eb;
    }
    &.note-color-rose {
      --note-accent: #e11d48;
    }
    &.note-color-lavender {
      --note-accent: #7c3aed;
    }
    .note-drawer-accent-bar {
      height: 3px;
      flex: none;
      background: linear-gradient(
        90deg,
        var(--note-accent),
        color-mix(in srgb, var(--note-accent) 35%, transparent)
      );
    }
    .note-drawer-form {
      display: flex;
      flex: 1;
      flex-direction: column;
      min-height: 0;
      color: var(--color-text);
      .note-drawer-head {
        display: flex;
        flex: none;
        align-items: center;
        justify-content: space-between;
        gap: 12px;
        padding: 12px 22px;
        border-bottom: 1px solid var(--color-line);
        .note-drawer-meta {
          display: flex;
          flex: 1;
          min-width: 0;
          align-items: center;
          gap: 10px;
          .note-drawer-type-pill {
            display: inline-flex;
            flex: none;
            align-items: center;
            gap: 6px;
            height: 24px;
            padding: 0 10px;
            border-radius: 999px;
            background: color-mix(
              in srgb,
              var(--note-accent) 12%,
              var(--color-panel)
            );
            color: var(--note-accent);
            font-size: var(--font-size-xs);
            line-height: 1;
            white-space: nowrap;
            .note-drawer-dot {
              width: 6px;
              height: 6px;
              border-radius: 50%;
              background: var(--note-accent);
            }
          }
          .note-drawer-location {
            display: inline-flex;
            min-width: 0;
            align-items: center;
            gap: 5px;
            color: var(--color-text-muted);
            font-size: var(--font-size-xs);
            line-height: 1;
            :deep(.lucide) {
              display: block;
              flex: none;
            }
            .note-drawer-location-text {
              overflow: hidden;
              text-overflow: ellipsis;
              white-space: nowrap;
            }
          }
          .note-drawer-state-pill {
            display: inline-flex;
            flex: none;
            align-items: center;
            height: 22px;
            padding: 0 8px;
            border-radius: 999px;
            background: var(--color-warning-soft);
            color: var(--color-warning);
            font-size: var(--font-size-xs);
            line-height: 1;
            white-space: nowrap;
          }
        }
        .note-drawer-head-actions {
          display: flex;
          flex: none;
          align-items: center;
          gap: 4px;
          .note-head-divider {
            width: 1px;
            height: 16px;
            margin: 0 4px;
            background: var(--color-line);
          }
          .note-drawer-ghost-icon {
            display: inline-grid;
            width: 32px;
            height: 32px;
            place-items: center;
            padding: 0;
            border: 1px solid transparent;
            border-radius: 8px;
            background: transparent;
            color: var(--color-text-muted);
            cursor: pointer;
            transition:
              background-color 0.15s ease,
              border-color 0.15s ease,
              color 0.15s ease;
            :deep(.lucide) {
              display: block;
            }
            &:hover {
              background: var(--color-panel-soft);
              color: var(--color-text);
            }
            &.is-active {
              border-color: var(--color-info-line);
              background: var(--color-primary-soft);
              color: var(--color-primary);
            }
          }
        }
      }
      .note-drawer-tabs-bar {
        display: flex;
        flex: none;
        align-items: center;
        justify-content: space-between;
        gap: 12px;
        padding: 10px 22px;
        border-bottom: 1px solid var(--color-line);
        background: var(--color-panel);
        .note-drawer-tabs {
          display: inline-flex;
          align-items: center;
          gap: 2px;
          padding: 3px;
          border-radius: 9px;
          background: var(--color-panel-soft);
          .note-drawer-tab {
            display: inline-flex;
            align-items: center;
            gap: 6px;
            height: 30px;
            padding: 0 12px;
            border: 0;
            border-radius: 7px;
            background: transparent;
            color: var(--color-text-muted);
            font: inherit;
            font-size: var(--font-size-sm);
            line-height: 1;
            cursor: pointer;
            white-space: nowrap;
            transition:
              color 0.15s ease,
              background-color 0.15s ease,
              box-shadow 0.15s ease;
            &:hover {
              color: var(--color-text);
            }
            &.is-active {
              background: var(--color-panel);
              color: var(--color-primary);
              box-shadow: 0 1px 3px rgba(15, 23, 42, 0.08);
            }
            .note-drawer-tab-count {
              display: inline-flex;
              align-items: center;
              justify-content: center;
              min-width: 17px;
              height: 17px;
              padding: 0 5px;
              border-radius: 999px;
              background: var(--color-primary-soft);
              color: var(--color-primary);
              font-size: var(--font-size-xs);
              line-height: 1;
            }
          }
        }
        .note-drawer-quick-tools {
          display: flex;
          align-items: center;
          gap: 4px;
          .note-ghost-mini {
            display: inline-flex;
            align-items: center;
            gap: 5px;
            height: 30px;
            padding: 0 10px;
            border: 1px solid transparent;
            border-radius: 7px;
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
            &:hover {
              background: var(--color-primary-soft);
              color: var(--color-primary);
            }
          }
        }
      }
      .note-drawer-body {
        display: flex;
        flex: 1;
        min-height: 0;
        flex-direction: column;
        gap: 16px;
        padding: 20px 24px 24px;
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
        .note-banner {
          display: flex;
          align-items: center;
          gap: 8px;
          margin: 0;
          padding: 9px 12px;
          border-radius: 8px;
          font-size: var(--font-size-sm);
          line-height: 1.4;
          :deep(.lucide) {
            display: block;
            flex: none;
          }
          &.is-success {
            border: 1px solid var(--color-success-line);
            background: var(--color-success-soft);
            color: var(--color-success);
          }
          &.is-error {
            border: 1px solid var(--color-danger-line);
            background: var(--color-danger-soft);
            color: var(--color-danger);
          }
        }
        .note-tab-stack {
          display: flex;
          flex-direction: column;
          gap: 16px;
          .note-doc-header {
            display: flex;
            flex-direction: column;
            gap: 6px;
            .note-title-input {
              width: 100%;
              padding: 4px 2px;
              border: 0;
              border-bottom: 1px solid transparent;
              border-radius: 0;
              background: transparent;
              color: var(--color-text);
              font: inherit;
              font-size: var(--font-size-xl);
              line-height: 1.35;
              transition: border-color 0.15s ease;
              &::placeholder {
                color: var(--color-text-soft);
              }
              &:hover {
                border-bottom-color: var(--color-line);
              }
              &:focus {
                border-bottom-color: var(--color-primary);
                outline: none;
              }
            }
            .note-doc-timestamps {
              display: flex;
              flex-wrap: wrap;
              align-items: center;
              gap: 6px;
              color: var(--color-text-soft);
              font-size: var(--font-size-xs);
              line-height: 1;
              font-variant-numeric: tabular-nums;
              :deep(.lucide) {
                display: block;
                flex: none;
              }
              .note-drawer-sep {
                opacity: 0.6;
              }
            }
          }
          .note-props-card {
            display: flex;
            flex-direction: column;
            gap: 14px;
            padding: 16px 18px;
            border: 1px solid var(--color-line);
            border-radius: 12px;
            background: var(--color-panel);
            .note-props-top-row {
              display: flex;
              flex-wrap: wrap;
              align-items: center;
              justify-content: space-between;
              gap: 12px 18px;
              padding-bottom: 12px;
              border-bottom: 1px solid var(--color-line);
              .note-prop-group {
                display: flex;
                align-items: center;
                gap: 10px;
              }
              .note-type-segments {
                display: inline-flex;
                align-items: center;
                gap: 2px;
                padding: 3px;
                border-radius: 8px;
                background: var(--color-panel-soft);
                .note-type-segment {
                  height: 26px;
                  padding: 0 10px;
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
                }
              }
              .note-color-swatches {
                display: inline-flex;
                align-items: center;
                gap: 6px;
                .note-color-swatch {
                  display: inline-grid;
                  width: 24px;
                  height: 24px;
                  place-items: center;
                  padding: 0;
                  border: 1.5px solid transparent;
                  border-radius: 50%;
                  background: transparent;
                  cursor: pointer;
                  transition:
                    transform 0.15s ease,
                    border-color 0.15s ease;
                  &:hover {
                    transform: scale(1.1);
                  }
                  &.is-active {
                    border-color: var(--swatch-color);
                  }
                  &.is-sand {
                    --swatch-color: #d97706;
                  }
                  &.is-mint {
                    --swatch-color: #0d9488;
                  }
                  &.is-sky {
                    --swatch-color: #2563eb;
                  }
                  &.is-rose {
                    --swatch-color: #e11d48;
                  }
                  &.is-lavender {
                    --swatch-color: #7c3aed;
                  }
                  .note-swatch-dot {
                    width: 14px;
                    height: 14px;
                    border-radius: 50%;
                    background: var(--swatch-color);
                  }
                }
              }
            }
            .note-attr-grid {
              display: grid;
              grid-template-columns: repeat(3, minmax(0, 1fr));
              gap: 12px;
            }
            .note-tags-field {
              display: flex;
              flex-direction: column;
              gap: 6px;
              .note-tags-box {
                display: flex;
                flex-wrap: wrap;
                align-items: center;
                gap: 6px;
                min-height: 36px;
                padding: 5px 9px;
                border: 1px solid var(--color-line);
                border-radius: 8px;
                background: var(--color-panel-soft);
                cursor: text;
                transition:
                  border-color 0.15s ease,
                  background-color 0.15s ease;
                &:hover {
                  border-color: var(--color-line-strong);
                }
                &:focus-within {
                  border-color: var(--color-primary);
                  background: var(--color-panel);
                }
                .note-tag-pill {
                  display: inline-flex;
                  align-items: center;
                  gap: 4px;
                  height: 24px;
                  padding: 0 6px 0 9px;
                  border: 1px solid var(--color-info-line);
                  border-radius: 999px;
                  background: var(--color-primary-soft);
                  color: var(--color-primary);
                  font-size: var(--font-size-xs);
                  line-height: 1;
                  .note-tag-remove {
                    display: inline-grid;
                    width: 16px;
                    height: 16px;
                    place-items: center;
                    padding: 0;
                    border: 0;
                    border-radius: 50%;
                    background: transparent;
                    color: inherit;
                    cursor: pointer;
                    &:hover {
                      background: color-mix(
                        in srgb,
                        var(--color-primary) 18%,
                        transparent
                      );
                    }
                    :deep(.lucide) {
                      display: block;
                    }
                  }
                }
                .note-tag-inline-input {
                  flex: 1;
                  min-width: 120px;
                  height: 24px;
                  padding: 0 2px;
                  border: 0;
                  outline: none;
                  background: transparent;
                  color: var(--color-text);
                  font: inherit;
                  font-size: var(--font-size-sm);
                }
              }
            }
          }
          .note-card {
            display: flex;
            flex-direction: column;
            gap: 12px;
            padding: 14px 16px;
            border: 1px solid var(--color-line);
            border-radius: 10px;
            background: var(--color-panel-soft);
            .note-card-head {
              display: flex;
              align-items: center;
              justify-content: space-between;
              gap: 10px;
            }
            .note-card-title {
              display: inline-flex;
              align-items: center;
              gap: 6px;
              color: var(--color-text);
              font-size: var(--font-size-sm);
              line-height: 1;
              :deep(.lucide) {
                display: block;
                flex: none;
                color: var(--color-text-muted);
              }
            }
            .note-attr-grid {
              display: grid;
              grid-template-columns: repeat(3, minmax(0, 1fr));
              gap: 10px;
            }
            .note-two-col {
              display: grid;
              grid-template-columns: repeat(2, minmax(0, 1fr));
              gap: 10px;
            }
            .note-inline-success {
              margin: 0;
              color: var(--color-success);
              font-size: var(--font-size-xs);
            }
            .note-empty-hint {
              padding: 10px 12px;
              border: 1px dashed var(--color-line-strong);
              border-radius: 8px;
              background: var(--color-panel);
              color: var(--color-text-muted);
              font-size: var(--font-size-sm);
            }
            .note-warning-bar {
              display: flex;
              align-items: center;
              justify-content: space-between;
              gap: 10px;
              padding: 8px 12px;
              border: 1px solid var(--color-warning-line);
              border-radius: 8px;
              background: var(--color-warning-soft);
              color: var(--color-warning);
              font-size: var(--font-size-xs);
            }
            .note-sub-card {
              display: flex;
              flex-direction: column;
              gap: 10px;
              padding: 12px;
              border: 1px solid var(--color-line);
              border-radius: 8px;
              background: var(--color-panel);
              .note-task-row {
                display: flex;
                align-items: center;
                gap: 8px;
                .note-input {
                  flex: 1;
                }
                .note-compact-select {
                  width: 92px;
                  flex: none;
                  height: 34px;
                  padding: 0 8px;
                  border: 1px solid var(--color-line);
                  border-radius: 8px;
                  background: var(--color-panel);
                  color: var(--color-text);
                  font: inherit;
                  font-size: var(--font-size-xs);
                }
              }
              .note-deadline {
                padding-top: 6px;
                border-top: 1px dashed var(--color-line);
                &[open] {
                  .note-deadline-toggle {
                    .note-deadline-arrow {
                      transform: rotate(180deg);
                    }
                  }
                }
                .note-deadline-toggle {
                  display: flex;
                  align-items: center;
                  gap: 6px;
                  padding: 4px 6px;
                  border-radius: 6px;
                  color: var(--color-primary);
                  font-size: var(--font-size-xs);
                  line-height: 1;
                  list-style: none;
                  cursor: pointer;
                  transition: background-color 0.15s ease;
                  &::-webkit-details-marker {
                    display: none;
                  }
                  :deep(.lucide) {
                    display: block;
                    flex: none;
                    transition: transform 0.15s ease;
                  }
                  &:hover {
                    background: var(--color-primary-soft);
                  }
                  .note-deadline-value {
                    flex: 1;
                    min-width: 0;
                    overflow: hidden;
                    text-overflow: ellipsis;
                    white-space: nowrap;
                  }
                }
                .note-two-col {
                  margin-top: 8px;
                }
              }
              .note-reminder-bar {
                display: flex;
                align-items: center;
                justify-content: space-between;
                gap: 8px;
                padding-top: 8px;
                border-top: 1px solid var(--color-line);
              }
              .note-inline-checks {
                display: flex;
                flex-wrap: wrap;
                align-items: center;
                gap: 8px;
                .note-check-item {
                  display: inline-flex;
                  align-items: center;
                  gap: 5px;
                  padding: 2px 4px;
                  border-radius: 5px;
                  color: var(--color-text-muted);
                  font-size: var(--font-size-xs);
                  line-height: 1;
                  cursor: pointer;
                  transition:
                    background-color 0.15s ease,
                    color 0.15s ease;
                  &:hover {
                    background: var(--color-panel-soft);
                    color: var(--color-text);
                  }
                }
                .note-shortcut-btn {
                  display: inline-flex;
                  align-items: center;
                  height: 24px;
                  padding: 0 8px;
                  border: 1px solid var(--color-line);
                  border-radius: 6px;
                  background: var(--color-panel-soft);
                  color: var(--color-primary);
                  font: inherit;
                  font-size: var(--font-size-xs);
                  line-height: 1;
                  cursor: pointer;
                  transition:
                    border-color 0.15s ease,
                    background-color 0.15s ease;
                  &:hover:not(:disabled) {
                    border-color: var(--color-primary);
                    background: var(--color-primary-soft);
                  }
                  &:disabled {
                    opacity: 0.45;
                    cursor: not-allowed;
                  }
                }
              }
            }
            .note-history-list {
              display: flex;
              flex-direction: column;
              gap: 12px;
              padding-left: 18px;
              .note-history-item {
                position: relative;
                display: flex;
                align-items: stretch;
                &:not(:last-child)::before {
                  content: "";
                  position: absolute;
                  left: -13px;
                  top: 22px;
                  bottom: -18px;
                  width: 1.5px;
                  background: var(--color-line);
                }
                .note-history-dot {
                  position: absolute;
                  left: -16px;
                  top: 15px;
                  width: 8px;
                  height: 8px;
                  border-radius: 50%;
                  background: var(--color-primary);
                  box-shadow: 0 0 0 3px var(--color-primary-soft);
                }
                .note-history-card {
                  display: flex;
                  flex: 1;
                  min-width: 0;
                  flex-direction: column;
                  gap: 8px;
                  padding: 12px 14px;
                  border: 1px solid var(--color-line);
                  border-radius: 10px;
                  background: var(--color-panel);
                  transition: border-color 0.15s ease;
                  &:hover {
                    border-color: var(--color-line-strong, #cbd5e1);
                  }
                  .note-history-head {
                    display: flex;
                    align-items: center;
                    justify-content: space-between;
                    gap: 10px;
                    flex-wrap: wrap;
                  }
                  .note-history-title-wrap {
                    display: inline-flex;
                    align-items: center;
                    gap: 8px;
                    min-width: 0;
                  }
                  .note-history-label {
                    margin: 0;
                    color: var(--color-text);
                    font-size: var(--font-size-sm);
                    line-height: 1.4;
                  }
                  .note-history-actor {
                    display: inline-flex;
                    align-items: center;
                    height: 20px;
                    padding: 0 7px;
                    border-radius: 999px;
                    background: var(--color-panel-soft);
                    border: 1px solid var(--color-line);
                    color: var(--color-text-secondary);
                    font-size: 11px;
                    line-height: 1;
                    white-space: nowrap;
                    &.is-ai {
                      border-color: var(--color-info-line);
                      background: var(--color-primary-soft);
                      color: var(--color-primary);
                    }
                  }
                  .note-history-time {
                    color: var(--color-text-muted);
                    font-size: var(--font-size-xs);
                    font-variant-numeric: tabular-nums;
                    white-space: nowrap;
                  }
                  .note-history-note {
                    margin: 0;
                    padding: 6px 10px;
                    border-left: 2px solid var(--color-primary);
                    border-radius: 0 6px 6px 0;
                    background: var(--color-panel-soft);
                    color: var(--color-text-secondary);
                    font-size: var(--font-size-xs);
                    line-height: 1.55;
                  }
                  .note-snapshot {
                    margin-top: 2px;
                    &[open] {
                      .note-snapshot-toggle {
                        border-color: var(--color-info-line);
                        background: var(--color-primary-soft);
                        color: var(--color-primary);
                        .note-snapshot-arrow {
                          transform: rotate(90deg);
                        }
                      }
                    }
                    .note-snapshot-toggle {
                      display: inline-flex;
                      align-items: center;
                      gap: 5px;
                      height: 26px;
                      padding: 0 10px;
                      border: 1px solid var(--color-line);
                      border-radius: 6px;
                      background: var(--color-panel-soft);
                      color: var(--color-text-secondary);
                      font-size: var(--font-size-xs);
                      line-height: 1;
                      text-decoration: none;
                      list-style: none;
                      user-select: none;
                      cursor: pointer;
                      transition:
                        background-color 0.15s ease,
                        border-color 0.15s ease,
                        color 0.15s ease;
                      &::-webkit-details-marker {
                        display: none;
                      }
                      &:hover {
                        border-color: var(--color-info-line);
                        background: var(--color-primary-soft);
                        color: var(--color-primary);
                      }
                      .note-snapshot-arrow {
                        display: block;
                        flex: none;
                        transition: transform 0.15s ease;
                      }
                    }
                  }
                }
              }
            }
            .note-history-meta {
              display: flex;
              flex-wrap: wrap;
              align-items: center;
              gap: 6px;
              color: var(--color-text-muted);
              font-size: var(--font-size-xs);
            }
            .note-source-pre {
              margin: 8px 0 0;
              padding: 10px 12px;
              max-height: 220px;
              overflow-y: auto;
              border: 1px solid var(--color-line);
              border-radius: 8px;
              background: var(--color-panel-soft);
              color: var(--color-text-secondary);
              font: inherit;
              font-size: var(--font-size-xs);
              line-height: 1.65;
              white-space: pre-wrap;
              word-break: break-word;
            }
            .note-caption {
              margin: 0;
              color: var(--color-text-muted);
              font-size: var(--font-size-xs);
              line-height: 1.6;
            }
          }
        }
        .note-field {
          display: flex;
          min-width: 0;
          flex-direction: column;
          gap: 5px;
          .note-field-label {
            display: inline-flex;
            align-items: center;
            gap: 5px;
            color: var(--color-text-muted);
            font-size: var(--font-size-xs);
            line-height: 1;
            :deep(.lucide) {
              display: block;
              flex: none;
            }
          }
          .note-input,
          .note-textarea {
            width: 100%;
            min-width: 0;
            padding: 7px 10px;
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
          .note-textarea {
            line-height: 1.6;
            resize: vertical;
          }
        }
      }
      .note-drawer-footer {
        display: flex;
        flex: none;
        align-items: center;
        justify-content: space-between;
        gap: 12px;
        padding: 12px 20px;
        border-top: 1px solid var(--color-line);
        background: var(--color-panel);
        .note-footer-status {
          color: var(--color-text-muted);
          font-size: var(--font-size-xs);
        }
        .note-footer-actions {
          display: flex;
          align-items: center;
          gap: 8px;
        }
      }
      .note-drawer-btn,
      .note-mini-btn,
      .note-remove-btn {
        display: inline-flex;
        align-items: center;
        justify-content: center;
        gap: 6px;
        height: 34px;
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
          border-color 0.15s ease,
          background-color 0.15s ease,
          color 0.15s ease;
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
      .note-mini-btn {
        height: 28px;
        padding: 0 9px;
        font-size: var(--font-size-xs);
        color: var(--color-text-muted);
      }
      .note-remove-btn {
        width: 30px;
        height: 30px;
        flex: none;
        padding: 0;
        color: var(--color-text-muted);
        &:hover:not(:disabled) {
          border-color: var(--color-danger-line);
          background: var(--color-danger-soft);
          color: var(--color-danger);
        }
      }
      .note-drawer-btn {
        &.is-accent {
          border-color: var(--color-info-line);
          background: var(--color-primary-soft);
          color: var(--color-primary);
        }
        &.is-primary {
          border-color: var(--color-primary-solid);
          background: var(--color-primary-solid);
          color: #ffffff;
          &:hover:not(:disabled) {
            border-color: var(--color-primary);
            background: var(--color-primary);
            color: #ffffff;
          }
        }
      }
    }
  }
}
</style>
