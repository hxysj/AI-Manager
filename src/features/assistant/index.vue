<template>
  <section
    ref="assistantRoot"
    class="application-assistant"
    :class="{
      'assistant-narrow': narrow,
      'assistant-resizing-sidebar': sidebarDrag
    }"
    :style="{
      '--assistant-sidebar-width': `${sidebarOpen ? visibleSidebarWidth : 0}px`
    }"
    @paste="pasteImages"
  >
    <aside v-if="sidebarOpen" class="assistant-workspace-sidebar">
      <div class="assistant-sidebar-top">
        <button
          class="assistant-button assistant-sidebar-back"
          type="button"
          @click="leaveAssistant"
        >
          <ArrowLeft :size="16" />{{ standalone ? "打开主面板" : "返回主界面" }}
        </button>
        <button
          class="assistant-icon-button"
          type="button"
          title="收起侧栏"
          aria-label="收起侧栏"
          @click="sidebarOpen = false"
        >
          <PanelLeftClose :size="17" />
        </button>
      </div>
      <button
        class="assistant-button assistant-draft-button"
        type="button"
        :disabled="!initialized || settings.enabled === false"
        @click="newThread(conversationWorkspaceId)"
      >
        <Plus :size="16" />新建对话
      </button>
      <div class="assistant-sidebar-tabs" role="group" aria-label="助手侧栏">
        <button
          class="assistant-button"
          type="button"
          :aria-pressed="!workspaceOpen"
          @click="workspaceOpen = false"
        >
          <History :size="15" />历史对话
        </button>
        <button
          class="assistant-button"
          type="button"
          :aria-pressed="workspaceOpen"
          @click="!workspaceOpen && toggleWorkspace()"
        >
          <FolderOpen :size="15" />工作区
        </button>
      </div>
      <div v-show="!workspaceOpen" class="assistant-history">
        <div class="assistant-thread-list">
          <details
            v-for="group in threadGroups"
            :key="group.id || 'general'"
            class="assistant-thread-group"
            :class="{ 'assistant-thread-general': !group.id }"
            open
          >
            <summary
              class="assistant-thread-group-head"
              @click="group.id && enterWorkspace(group.id)"
            >
              <ChevronRight
                :size="14"
                class="assistant-group-chevron"
              /><span>{{ group.name }}</span>
              <button
                class="assistant-icon-button"
                type="button"
                :title="`在${group.name}中新建对话`"
                :aria-label="`在${group.name}中新建对话`"
                :disabled="
                  !initialized ||
                  settings.enabled === false ||
                  (group.id && group.name === '已移除的工作区')
                "
                @click.stop.prevent="newThread(group.id)"
              >
                <Plus :size="16" />
              </button>
            </summary>
            <div
              v-for="thread in group.threads"
              :key="thread.id"
              class="assistant-thread"
              :class="{ 'assistant-thread-active': thread.id === threadId }"
            >
              <button
                class="assistant-thread-select"
                type="button"
                :aria-current="thread.id === threadId ? 'true' : undefined"
                @click="selectThread(thread.id)"
              >
                <span class="assistant-thread-title">{{ thread.title }}</span>
                <span class="assistant-thread-date">{{
                  formatDateTime(thread.updatedAt)
                }}</span>
              </button>
              <details class="assistant-thread-menu">
                <summary
                  class="assistant-thread-menu-trigger"
                  aria-label="对话操作"
                  title="对话操作"
                >
                  <EllipsisVertical :size="19" />
                </summary>
                <button
                  class="assistant-thread-delete"
                  type="button"
                  :disabled="busy && task.threadId === thread.id"
                  @click="removeThread(thread.id)"
                >
                  <Trash2 :size="14" />删除对话
                </button>
              </details>
            </div>
            <p v-if="!group.threads.length" class="assistant-thread-empty">
              暂无对话
            </p>
          </details>
          <button
            v-if="hasMoreThreads"
            class="assistant-button"
            type="button"
            :disabled="loading"
            @click="loadMoreThreads"
          >
            加载更多
          </button>
        </div>
      </div>
      <AssistantWorkspace
        v-show="workspaceOpen"
        ref="workspaceTree"
        :catalog="workspaceCatalog"
        :busy="busy"
        :revision="`${task.runId || ''}:${task.status || ''}`"
        @change-catalog="updateWorkspaceCatalog"
        @select-workspace="enterWorkspace"
        @navigate="workspaceLocation = $event"
        @preview="workspacePreview = $event"
      />
      <div class="assistant-sidebar-footer">
        <AssistantMemory
          v-if="initialized && settings.enabled !== false"
          :thread-id="threadId || ''"
          :settings="settings"
          :busy="busy"
          v-model:open="memoryOpen"
          @change="settings = $event"
          :compressing="
            task.contextPhase === 'compressing' ||
            (busy && task.operation === 'compress')
          "
          :refresh-key="`${task.runId || ''}:${task.status || ''}`"
          @compress="compressContext"
        />
        <button
          class="assistant-button assistant-footer-button"
          type="button"
          @click="capabilitiesOpen = true"
        >
          <Wrench :size="16" />技能与工具
          <span class="assistant-footer-badge">{{
            enabledCapabilityCount
          }}</span>
        </button>
      </div>
    </aside>
    <div
      v-if="sidebarOpen"
      class="assistant-sidebar-divider"
      role="separator"
      aria-label="调整侧栏宽度"
      aria-orientation="vertical"
      :aria-valuemin="minimumSidebarWidth"
      :aria-valuemax="maximumSidebarWidth"
      :aria-valuenow="visibleSidebarWidth"
      tabindex="0"
      @pointerdown="startSidebarResize"
      @pointermove="moveSidebarResize"
      @pointerup="stopSidebarResize"
      @pointercancel="stopSidebarResize"
      @lostpointercapture="stopSidebarResize"
      @keydown="resizeSidebarByKeyboard"
    ></div>
    <main class="assistant-stage">
      <header class="assistant-header">
        <div class="assistant-heading">
          <template v-if="!sidebarOpen">
            <button
              class="assistant-icon-button"
              type="button"
              :title="standalone ? '打开主面板' : '返回主界面'"
              :aria-label="standalone ? '打开主面板' : '返回主界面'"
              @click="leaveAssistant"
            >
              <ArrowLeft :size="16" />
            </button>
            <button
              class="assistant-icon-button"
              type="button"
              title="展开侧栏"
              aria-label="展开侧栏"
              @click="sidebarOpen = true"
            >
              <PanelLeftOpen :size="17" />
            </button>
          </template>
          <AssistantModelSelect
            class="assistant-model-select"
            chat-menu
            :settings="composerSettings"
            :providers="providers"
            :codex-accounts="codexAccounts"
            :runtime-models="runtimeModels"
            :disabled="!initialized"
            :persist="false"
            @change="selectComposerModel"
            @error="errorMessage = $event"
          />
        </div>
        <div class="assistant-header-actions">
          <span
            class="assistant-connection"
            :class="{
              'assistant-connection-ready':
                initialized && settings.enabled !== false
            }"
            role="status"
          >
            <span class="assistant-connection-dot"></span
            >{{
              loading
                ? "连接中"
                : settings.enabled === false
                  ? "已关闭"
                  : initialized
                    ? "已连接"
                    : "未连接"
            }}
          </span>
          <button
            v-if="workspacePreview"
            class="assistant-icon-button"
            type="button"
            title="关闭预览"
            aria-label="关闭预览"
            @click="closeFilePreview"
          >
            <PanelRightClose :size="16" aria-hidden="true" />
          </button>
          <button
            v-if="!standalone"
            class="assistant-icon-button"
            type="button"
            title="独立窗口"
            aria-label="独立窗口"
            @click="openWindow"
          >
            <ExternalLink :size="16" />
          </button>
          <button
            class="assistant-icon-button"
            type="button"
            title="应用配置"
            aria-label="应用配置"
            @click="openSettings"
          >
            <Settings :size="16" />
          </button>
        </div>
      </header>
      <div
        class="assistant-layout"
        :class="{ 'assistant-with-preview': workspacePreview }"
      >
        <div class="assistant-workspace">
          <div
            ref="messageList"
            class="assistant-messages"
            aria-live="polite"
            @scroll="trackMessageScroll($event.currentTarget)"
          >
            <button
              v-if="hasMoreMessages"
              class="assistant-button assistant-earlier"
              type="button"
              :disabled="historyLoading"
              @click="loadMessages(true)"
            >
              查看更早消息
            </button>
            <div
              v-if="!threadId && !currentTask && !loading"
              class="assistant-welcome"
            >
              <img class="assistant-welcome-icon" :src="novaAvatarUrl" alt="" />
              <h2 class="assistant-welcome-title">你好，我是 NOVA</h2>
              <p class="assistant-welcome-description">
                {{
                  associatedWorkspace
                    ? `当前工作区 · ${associatedWorkspace.name}`
                    : "通用对话"
                }}
              </p>
              <div class="assistant-examples">
                <button
                  v-for="example in examples"
                  :key="example"
                  class="assistant-example"
                  type="button"
                  @click="draft = example"
                >
                  {{ example }}<ArrowUpRight :size="15" />
                </button>
              </div>
            </div>
            <article
              v-for="message in displayMessages"
              :key="message.id"
              class="assistant-message"
              :class="{ 'assistant-message-user': message.role === 'user' }"
            >
              <div v-if="message.modelSwitch" class="assistant-model-switch">
                <span class="assistant-model-switch-text">{{
                  formatModelSwitch(message.modelSwitch)
                }}</span>
              </div>
              <img
                v-if="message.role === 'assistant'"
                class="assistant-message-avatar"
                :src="novaAvatarUrl"
                alt=""
              />
              <div class="assistant-message-main">
                <header class="assistant-message-header">
                  <span class="assistant-message-label">{{
                    message.role === "user" ? "你" : "NOVA"
                  }}</span>
                  <span
                    v-if="
                      message.role !== 'user' &&
                      message.status !== 'completed' &&
                      !(
                        message.pending &&
                        !message.text &&
                        !message.tools.length
                      )
                    "
                    class="assistant-message-status"
                    :class="{
                      'assistant-message-status-failed':
                        message.status === 'failed'
                    }"
                  >
                    <LoaderCircle
                      v-if="message.pending"
                      class="assistant-loading-icon"
                      :size="13"
                    />
                    <CircleAlert v-else :size="13" />
                    {{ message.statusLabel }}
                  </span>
                  <time
                    v-if="message.createdAt"
                    class="assistant-message-date"
                    >{{ formatDateTime(message.createdAt) }}</time
                  >
                </header>
                <div class="assistant-message-body">
                  <AssistantImages :images="message.images || []" />
                  <MarkdownContent
                    v-if="message.text && message.role !== 'user'"
                    class="assistant-message-text"
                    :text="message.text"
                  />
                  <div v-else-if="message.text" class="assistant-message-text">
                    {{ message.text }}
                  </div>
                  <AssistantChoices
                    v-if="message.status === 'completed'"
                    :tools="message.tools"
                    :disabled="
                      busy || message.id !== displayMessages.at(-1)?.id
                    "
                    @choose="submitChat"
                  />
                  <details
                    v-if="message.executionTools.length"
                    class="assistant-execution"
                    :open="message.pending === true"
                  >
                    <summary class="assistant-execution-summary">
                      <ChevronRight
                        class="assistant-execution-chevron"
                        :size="13"
                        aria-hidden="true"
                      />
                      <Wrench :size="14" />执行过程
                      <span
                        >{{ message.executionTools.length }} 项工具调用</span
                      >
                    </summary>
                    <details
                      v-for="tool in message.executionTools"
                      :key="tool.id"
                      class="assistant-tool"
                    >
                      <summary class="assistant-tool-summary">
                        {{ toolNames[tool.name] || tool.name }}
                        <span>{{
                          tool.status === "running"
                            ? "执行中"
                            : tool.status === "failed"
                              ? "失败"
                              : "已完成"
                        }}</span>
                      </summary>
                      <pre class="assistant-tool-detail">{{
                        tool.error || formatTool(tool.output ?? tool.input)
                      }}</pre>
                    </details>
                  </details>
                  <span
                    v-if="
                      message.pending && !message.text && !message.tools?.length
                    "
                    class="assistant-pending"
                    role="status"
                  >
                    <span class="assistant-pending-dots" aria-hidden="true"
                      ><i /><i /><i
                    /></span>
                    {{ message.statusLabel }}
                  </span>
                  <p v-if="message.error" class="assistant-error">
                    {{ message.error }}
                  </p>
                </div>
                <div
                  v-if="message.text || message.error"
                  class="assistant-message-actions"
                >
                  <button
                    v-if="message.text"
                    class="assistant-icon-button assistant-message-copy"
                    :class="{
                      'assistant-message-copied': copiedMessageId === message.id
                    }"
                    type="button"
                    :title="
                      copiedMessageId === message.id ? '已复制' : '复制消息'
                    "
                    :aria-label="
                      copiedMessageId === message.id ? '已复制' : '复制消息'
                    "
                    @click="copyMessage(message)"
                  >
                    <Check
                      v-if="copiedMessageId === message.id"
                      :size="15"
                    /><Copy v-else :size="15" />
                  </button>
                  <button
                    v-if="
                      message.role === 'assistant' &&
                      message.text &&
                      !message.pending
                    "
                    class="assistant-icon-button"
                    type="button"
                    aria-label="存入速记"
                    title="存入速记"
                    :disabled="noteMessageId === message.id"
                    @click="saveMessageNote(message)"
                  >
                    <Check
                      v-if="noteMessageId === message.id"
                      :size="15"
                    /><BookOpen v-else :size="15" />
                  </button>
                  <button
                    v-if="
                      message.role === 'assistant' &&
                      !message.pending &&
                      message.id === displayMessages.at(-1)?.id
                    "
                    class="assistant-icon-button"
                    type="button"
                    aria-label="重新生成"
                    title="重新生成"
                    :disabled="busy"
                    @click="regenerateMessage"
                  >
                    <RefreshCw :size="15" />
                  </button>
                </div>
              </div>
            </article>
          </div>

          <div class="assistant-composer-wrap">
            <div v-if="errorMessage" class="assistant-error" role="alert">
              {{ errorMessage
              }}<button
                v-if="!initialized"
                class="assistant-sidebar-link"
                type="button"
                :disabled="loading"
                @click="initialize"
              >
                重新连接
              </button>
            </div>
            <p v-if="settings.enabled === false" class="assistant-hint">
              NOVA 已关闭，请在设置 → 功能扩展中启用。
            </p>
            <p v-if="invalidTarget && !local" class="assistant-error">
              模型来源已删除或停用，请重新选择。
            </p>
            <p
              v-if="running && task.threadId !== threadId"
              class="assistant-hint"
            >
              另一个会话正在执行任务
            </p>
            <p
              v-if="task.threadId === threadId && task.workspaceNotice"
              class="assistant-hint"
            >
              本地索引读取失败：{{ task.workspaceNotice }}
            </p>
            <div class="assistant-context-bar">
              <button
                v-if="associatedWorkspace"
                class="assistant-workspace-context"
                type="button"
                :title="`退出工作区 ${associatedWorkspace.name}`"
                @click="exitWorkspace"
              >
                <FolderOpen :size="14" aria-hidden="true" />
                <span class="assistant-workspace-context-name">{{
                  associatedWorkspace.name
                }}</span>
                <X
                  class="assistant-workspace-context-close"
                  :size="13"
                  aria-hidden="true"
                />
              </button>
              <span v-else>通用对话</span>
              <span class="assistant-context-skill"
                >输入 @ 可快速调用 Skill</span
              >
            </div>
            <div
              class="assistant-composer"
              :class="{ 'assistant-composer-note': quickNoteMode }"
            >
              <AssistantImages
                :images="images"
                editable
                @remove="images = images.filter((image) => image.id !== $event)"
              />
              <div
                v-if="activeAttachments.length"
                class="assistant-attachments"
                aria-label="消息附件"
              >
                <button
                  v-for="file in activeAttachments"
                  :key="file.path"
                  class="assistant-button assistant-attachment"
                  type="button"
                  :title="`移除附件 ${file.name}`"
                  @click="
                    attachments = attachments.filter((item) => item !== file)
                  "
                >
                  <Paperclip :size="13" />
                  <span class="assistant-attachment-name">{{ file.name }}</span>
                  <X :size="13" />
                </button>
              </div>
              <div class="assistant-input-area">
                <div
                  v-if="highlightSkill"
                  ref="composerMirror"
                  class="assistant-input assistant-input-mirror"
                  aria-hidden="true"
                >
                  <template v-for="(part, index) in composerParts" :key="index">
                    <span v-if="part.skill" class="assistant-skill-tag">{{
                      part.text
                    }}</span
                    ><template v-else>{{ part.text }}</template> </template
                  >{{ draft.endsWith("\n") ? "\u200b" : "" }}
                </div>
                <textarea
                  ref="composerInput"
                  v-model="draft"
                  class="assistant-input"
                  :class="{ 'assistant-input-highlighted': highlightSkill }"
                  aria-label="给 NOVA 的指令"
                  :aria-autocomplete="quickNoteMode ? undefined : 'list'"
                  :aria-controls="activeMention ? skillOptionsId : undefined"
                  :aria-activedescendant="
                    activeMention && matchingSkills[activeSkillIndex]
                      ? `${skillOptionsId}-${activeSkillIndex}`
                      : undefined
                  "
                  :placeholder="
                    quickNoteMode
                      ? '记下要做的事、工作进展或想法…'
                      : '描述你想做的事…'
                  "
                  rows="2"
                  maxlength="30000"
                  :disabled="
                    !initialized ||
                    (!quickNoteMode && settings.enabled === false)
                  "
                  @input="updateSkillMention"
                  @beforeinput="handleComposerEdit"
                  @cut="expandComposerSelection"
                  @compositionstart="startComposerComposition"
                  @compositionend="finishComposerComposition"
                  @click="moveComposerCaret"
                  @keyup.left.right.home.end="updateSkillMention"
                  @blur="skillMention = null"
                  @scroll="syncComposerScroll"
                  @keydown="handleKeydown"
                />
                <div v-if="activeMention" class="assistant-skill-menu">
                  <ul
                    :id="skillOptionsId"
                    ref="skillOptions"
                    class="assistant-skill-options"
                    role="listbox"
                    aria-label="选择助手 Skill"
                  >
                    <li
                      v-for="(skill, index) in matchingSkills"
                      :id="`${skillOptionsId}-${index}`"
                      :key="skill.key"
                      class="assistant-skill-option"
                      role="option"
                      :aria-selected="activeSkillIndex === index"
                      @pointerdown.prevent
                      @pointerenter="activeSkillIndex = index"
                      @click="selectSkill(skill)"
                    >
                      <div class="assistant-skill-option-heading">
                        <span class="assistant-skill-option-name">{{
                          skill.name
                        }}</span>
                        <span class="assistant-skill-option-source">{{
                          skill.builtin
                            ? "内置"
                            : skill.source === "software"
                              ? "软件"
                              : "助手"
                        }}</span>
                      </div>
                      <span
                        v-if="skill.description"
                        class="assistant-skill-option-description"
                      >
                        {{ skill.description }}
                      </span>
                    </li>
                  </ul>
                  <p
                    v-if="!matchingSkills.length"
                    class="assistant-skill-empty"
                    role="status"
                  >
                    {{
                      enabledSkills.length
                        ? "没有匹配的 Skill"
                        : "请先启用软件或助手 Skill"
                    }}
                  </p>
                </div>
              </div>
              <div class="assistant-composer-foot">
                <div class="assistant-composer-tools">
                  <button
                    class="assistant-icon-button"
                    type="button"
                    title="添加文件"
                    aria-label="添加文件"
                    :disabled="!initialized || attaching || quickNoteMode"
                    @click="attachFiles"
                  >
                    <Paperclip :size="16" />
                  </button>
                  <button
                    class="assistant-icon-button"
                    type="button"
                    title="打开 JSON 编辑器"
                    aria-label="打开 JSON 编辑器"
                    @click="openJsonEditor"
                  >
                    <Braces :size="16" />
                  </button>
                </div>
                <div class="assistant-composer-actions">
                  <QuickNoteCapture
                    ref="noteCapture"
                    class="assistant-note-mode"
                    v-model="quickNoteMode"
                    mode-toggle
                    :draft="draftMessage"
                    :messages="displayMessages"
                    :thread-id="threadId || ''"
                    :model="composerSettings"
                    @busy="noteSaving = $event"
                    @captured="clearNoteDraft"
                  />
                  <details
                    v-if="reasoningLevels.length"
                    :class="{ 'assistant-reasoning-disabled': quickNoteMode }"
                    ref="reasoningMenu"
                    class="assistant-reasoning"
                    @keydown.esc.stop="reasoningMenu.open = false"
                    @focusout="closeReasoningMenu"
                  >
                    <summary
                      class="assistant-button assistant-reasoning-trigger"
                      aria-label="思考程度"
                      :aria-disabled="quickNoteMode"
                      @click="quickNoteMode && $event.preventDefault()"
                    >
                      <Brain :size="16" aria-hidden="true" />思考：{{
                        reasoningLabels[reasoningIndex]
                      }}<ChevronDown :size="13" aria-hidden="true" />
                    </summary>
                    <div
                      class="assistant-reasoning-panel"
                      role="group"
                      aria-label="选择思考程度"
                    >
                      <input
                        class="assistant-reasoning-range"
                        type="range"
                        min="0"
                        :max="reasoningLevels.length - 1"
                        :value="reasoningIndex"
                        :style="{
                          '--assistant-reasoning-ratio':
                            reasoningIndex /
                            Math.max(1, reasoningLevels.length - 1)
                        }"
                        :disabled="quickNoteMode"
                        aria-label="思考程度"
                        :aria-valuetext="reasoningLabels[reasoningIndex]"
                        @input="selectReasoning(Number($event.target.value))"
                      />
                    </div>
                  </details>
                  <button
                    v-if="busy && !quickNoteMode"
                    class="assistant-button assistant-stop"
                    type="button"
                    :disabled="!running || task.status === 'cancelling'"
                    aria-label="停止"
                    title="停止"
                    @click="stop"
                  >
                    <Square :size="16" />
                  </button>
                  <button
                    v-else
                    class="assistant-button assistant-send"
                    type="button"
                    :disabled="!canSend"
                    :aria-label="quickNoteMode ? '记录' : '发送'"
                    :title="quickNoteMode ? '记录' : '发送'"
                    @click="sendMessage"
                  >
                    <Send :size="16" />
                  </button>
                </div>
              </div>
            </div>
            <p class="assistant-keyboard-hint">
              {{
                quickNoteMode
                  ? "Enter 记录便签 · Shift + Enter 换行"
                  : busy
                    ? "回复中，可准备下一条消息"
                    : "Enter 发送 · Shift + Enter 换行 · 支持粘贴图片"
              }}
            </p>
          </div>
        </div>
        <section
          v-if="workspacePreview"
          class="assistant-workspace assistant-preview"
          aria-label="文件预览"
        >
          <header class="assistant-path-bar">
            <nav class="assistant-path" aria-label="工作区路径">
              <ol
                v-if="workspaceBreadcrumbs.length"
                class="assistant-path-list"
              >
                <li
                  v-for="(part, index) in workspaceBreadcrumbs"
                  :key="part.path"
                  class="assistant-path-item"
                >
                  <ChevronRight v-if="index" :size="13" aria-hidden="true" />
                  <span
                    v-if="index === workspaceBreadcrumbs.length - 1"
                    :title="part.label"
                    aria-current="location"
                  >
                    {{ part.label }}
                  </span>
                  <button
                    v-else
                    class="assistant-path-link"
                    type="button"
                    :title="part.label"
                    @click="workspaceTree?.openFolder(part.path)"
                  >
                    {{ part.label }}
                  </button>
                </li>
              </ol>
            </nav>
            <div class="assistant-path-actions">
              <button
                class="assistant-icon-button"
                type="button"
                title="刷新当前位置"
                aria-label="刷新当前位置"
                @click="workspaceTree?.refresh()"
              >
                <RefreshCw :size="15" aria-hidden="true" />
              </button>
              <button
                class="assistant-icon-button"
                type="button"
                title="在资源管理器打开目录"
                aria-label="在资源管理器打开目录"
                @click="workspaceTree?.openDirectory()"
              >
                <ExternalLink :size="15" aria-hidden="true" />
              </button>
            </div>
          </header>
          <AssistantWorkspacePreview
            v-if="workspacePreview.kind === 'text'"
            :key="`${workspaceLocation.workspaceId}:${workspacePreview.path}`"
            :file="workspacePreview"
            :workspace-id="workspaceLocation.workspaceId"
            @saved="workspacePreview = $event"
          />
          <img
            v-else-if="workspacePreview.kind === 'image'"
            class="assistant-preview-image"
            :src="workspacePreview.url"
            :alt="workspacePreview.path"
          />
          <p
            v-else
            class="assistant-preview-status"
            :role="workspacePreview.kind === 'error' ? 'alert' : 'status'"
          >
            {{
              workspacePreview.kind === "loading"
                ? "正在读取文件…"
                : workspacePreview.message || "此文件暂不支持内置预览。"
            }}
          </p>
        </section>
      </div>
    </main>
    <el-drawer
      v-model="capabilitiesOpen"
      title="技能与工具"
      size="520px"
      :lock-scroll="false"
      class="assistant-history-drawer"
      ><AssistantCapabilities
        :settings="settings"
        :busy="busy"
        @change="settings = $event"
    /></el-drawer>
  </section>
</template>

<script setup>
import {
  computed,
  nextTick,
  onBeforeUnmount,
  onMounted,
  ref,
  useId,
  watch
} from "vue"
import {
  ArrowUpRight,
  ArrowLeft,
  Brain,
  BookOpen,
  ChevronDown,
  ChevronRight,
  Braces,
  Check,
  CircleAlert,
  Copy,
  EllipsisVertical,
  ExternalLink,
  FolderOpen,
  History,
  LoaderCircle,
  PanelLeftClose,
  PanelLeftOpen,
  PanelRightClose,
  Paperclip,
  Plus,
  RefreshCw,
  Send,
  Square,
  Settings,
  Trash2,
  Wrench,
  X
} from "lucide-vue-next"
import { ElDrawer } from "element-plus"
import AssistantChoices from "./components/AssistantChoices.vue"
import "element-plus/es/components/drawer/style/css"
import { appApi, assistantApi, settingsApi, systemApi } from "@/api"
import { formatDateTime } from "@/utils/formatters"
import MarkdownContent from "@/components/MarkdownContent.vue"
import novaAvatarUrl from "@/assets/nova-avatar.webp?url"
import AssistantImages from "@/features/assistant/components/AssistantImages.vue"
import { readAssistantImages } from "@/features/assistant/attachments"
import AssistantModelSelect from "@/features/assistant/components/AssistantModelSelect.vue"
import QuickNoteCapture from "@/features/quick-notes/components/QuickNoteCapture.vue"
import AssistantCapabilities from "@/features/assistant/components/AssistantCapabilities.vue"
import AssistantMemory from "@/features/assistant/components/AssistantMemory.vue"
import AssistantWorkspace from "@/features/assistant/components/AssistantWorkspace.vue"
import AssistantWorkspacePreview from "@/features/assistant/components/AssistantWorkspacePreview.vue"
import { reasoningEffortLabels } from "@/constants/reasoning-efforts"
import { quickNotesApi } from "@/api/modules/quick-notes"

const props = defineProps({
  providers: { type: Array, default: () => [] },
  codexAccounts: { type: Array, default: () => [] },
  runtimeModels: { type: Array, default: () => [] },
  standalone: { type: Boolean, default: false }
})
const threads = ref([])
const emit = defineEmits(["back"])
const threadId = ref(null)
const draftWorkspaceId = ref(null)
const messages = ref([])
const task = ref({})
const settings = ref({
  enabled: true,
  targetId: "",
  model: "",
  protocol: "auto"
})
// 输入区先保存本窗口的选择，等发送时再应用到助手配置。
const pendingModel = ref(null)
const composerSettings = computed(() => ({
  ...settings.value,
  ...pendingModel.value
}))
const local = computed(() => composerSettings.value.targetId === "local")
const draft = ref("")
const quickNoteMode = ref(false)
const noteSaving = ref(false)
const noteCapture = ref(null)
// 仅清理本次速记捕获的输入，保存期间继续输入的内容保持不变。
function clearNoteDraft(snapshot) {
  if (snapshot && draftMessage.value === snapshot) draft.value = ""
}
const images = ref([])
const loading = ref(false)
const initialized = ref(false)
const historyLoading = ref(false)
const submitting = ref(false)
const errorMessage = ref("")
const messageList = ref(null)
let followMessages = true
const attachments = ref([])
const attaching = ref(false)
const reasoning = ref(null)
const reasoningMenu = ref(null)
const reasoningLevels = computed(() =>
  (reasoning.value?.levels || []).filter(
    (level) => !["none", "off"].includes(level)
  )
)
const reasoningIndex = computed(() =>
  Math.max(
    0,
    reasoningLevels.value.indexOf(
      composerSettings.value.reasoningEffort || reasoning.value?.defaultEffort
    )
  )
)
const reasoningLabels = computed(() =>
  reasoningLevels.value.map((level) => reasoningEffortLabels[level] || level)
)
const copiedMessageId = ref("")
const sidebarOpen = ref(true)
const capabilitiesOpen = ref(false)
const memoryOpen = ref(false)
const assistantRoot = ref(null)
const assistantWidth = ref(0)
const assistantLayoutWidth = ref(0)
const sidebarWidth = ref(320)
const sidebarDrag = ref(null)
const minimumSidebarWidth = 224
const maximumSidebarWidth = computed(() => {
  if (!assistantLayoutWidth.value) return 480
  const windowLimit = Math.floor(assistantLayoutWidth.value * 0.45)
  return Math.max(minimumSidebarWidth, Math.min(480, windowLimit))
})
const visibleSidebarWidth = computed(() =>
  Math.min(sidebarWidth.value, maximumSidebarWidth.value)
)
const narrow = computed(() => {
  if (!assistantLayoutWidth.value) return true
  const scale = assistantWidth.value / assistantLayoutWidth.value
  const sidebar = sidebarOpen.value ? visibleSidebarWidth.value : 0
  return assistantWidth.value - sidebar * scale < 660
})
watch(assistantRoot, (element, _, onCleanup) => {
  if (!element) return
  const observer = new ResizeObserver(() => {
    // 分屏以窗口实际显示的宽度切换，包含主应用的缩放比例。
    assistantWidth.value = element.getBoundingClientRect().width
    assistantLayoutWidth.value = element.clientWidth
  })
  observer.observe(element)
  onCleanup(() => observer.disconnect())
})
watch(sidebarOpen, (open) => {
  if (!open) sidebarDrag.value = null
})

function setSidebarWidth(width) {
  sidebarWidth.value = Math.min(
    maximumSidebarWidth.value,
    Math.max(minimumSidebarWidth, Math.round(width))
  )
}

function startSidebarResize(event) {
  if (event.button !== 0 || sidebarDrag.value || !assistantWidth.value) return
  event.preventDefault()
  sidebarDrag.value = {
    pointerId: event.pointerId,
    x: event.clientX,
    width: visibleSidebarWidth.value
  }
  event.currentTarget.setPointerCapture(event.pointerId)
}

function moveSidebarResize(event) {
  const drag = sidebarDrag.value
  if (drag?.pointerId !== event.pointerId || !assistantWidth.value) return
  // 鼠标坐标是显示像素，按窗口缩放换算成侧栏的布局宽度。
  setSidebarWidth(
    drag.width +
      ((event.clientX - drag.x) * assistantLayoutWidth.value) /
        assistantWidth.value
  )
}

function stopSidebarResize(event) {
  if (sidebarDrag.value?.pointerId === event.pointerId) sidebarDrag.value = null
}

function resizeSidebarByKeyboard(event) {
  const widths = {
    ArrowLeft: visibleSidebarWidth.value - 16,
    ArrowRight: visibleSidebarWidth.value + 16,
    Home: minimumSidebarWidth,
    End: maximumSidebarWidth.value
  }
  if (!Object.hasOwn(widths, event.key)) return
  event.preventDefault()
  setSidebarWidth(widths[event.key])
}
// 工作区供全部对话使用，显式指定的 Skill 随本次消息发送。
const workspaceOpen = ref(false)
const workspaceTree = ref(null)
const workspacePreview = ref(null)
const workspaceLocation = ref(null)
const workspaceCatalog = ref(null)
const activeWorkspace = computed(() =>
  workspaceCatalog.value?.workspaces.find(
    (item) => item.id === workspaceCatalog.value.activeId
  )
)
// 会话工作区与目录浏览状态独立，切换标签不会改变请求归属。
const conversationWorkspaceId = computed(() =>
  threadId.value
    ? (threads.value.find((item) => item.id === threadId.value)?.metadata
        ?.workspaceId ?? null)
    : draftWorkspaceId.value
)
const associatedWorkspace = computed(() =>
  workspaceCatalog.value?.workspaces.find(
    (item) => item.id === conversationWorkspaceId.value
  )
)
const threadGroups = computed(() => {
  const groups = new Map(
    (workspaceCatalog.value?.workspaces || []).map(({ id, name }) => [
      id,
      { id, name, threads: [] }
    ])
  )
  const general = { id: null, name: "通用对话", threads: [] }
  for (const thread of threads.value) {
    const id = thread.metadata?.workspaceId
    if (id && !groups.has(id))
      groups.set(id, { id, name: "已移除的工作区", threads: [] })
    const group = id ? groups.get(id) : general
    group.threads.push(thread)
  }
  return [...groups.values(), general]
})
// 右侧路径以当前工作区为根，每一段保留可跳转的相对路径。
const workspaceBreadcrumbs = computed(() => {
  const location = workspaceLocation.value
  const workspace = activeWorkspace.value
  if (
    !workspaceOpen.value ||
    !location ||
    workspace?.id !== location.workspaceId
  )
    return []
  const parts = location.path ? location.path.split("/") : []
  return [
    { label: workspace.name, path: "" },
    ...parts.map((label, index) => ({
      label,
      path: parts.slice(0, index + 1).join("/")
    }))
  ]
})
const activeAttachments = computed(() =>
  attachments.value.filter(
    (file) => file.workspaceId === (associatedWorkspace.value?.id || "default")
  )
)
let workspaceVersion = 0

// 工作区选择由后端持久化，主面板与独立窗口共用同一份清单。
function updateWorkspaceCatalog(catalog) {
  workspaceVersion += 1
  workspaceCatalog.value = catalog
}

function toggleWorkspace() {
  workspaceOpen.value = !workspaceOpen.value
  if (workspaceOpen.value && activeWorkspace.value)
    enterWorkspace(activeWorkspace.value.id)
}
const softwareSkills = ref([])
const builtinSkills = ref([])
// 按来源区分同名 Skill，发送时使用各自的原始标识。
const enabledSkills = computed(() => [
  ...softwareSkills.value
    .filter((skill) => skill.id)
    .map((skill) => ({
      ...skill,
      source: "software",
      key: `software:${skill.id}`
    })),
  ...[...builtinSkills.value, ...(settings.value.skills || [])]
    .filter((skill) => skill.enabled !== false)
    .map((skill) => ({
      ...skill,
      source: "assistant",
      key: `assistant:${skill.id}`
    }))
])
const skillTokens = ref([])
const composerParts = computed(() => {
  const parts = []
  let end = 0
  for (const token of skillTokens.value) {
    parts.push({ text: draft.value.slice(end, token.start) })
    parts.push({ text: token.text, skill: token.key })
    end = token.start + token.text.length
  }
  parts.push({ text: draft.value.slice(end) })
  return parts
})
const draftMessage = computed(() =>
  composerParts.value
    .filter((part) => !part.skill)
    .map((part) => part.text)
    .join("")
)
const composerInput = ref(null)
const composerMirror = ref(null)
const composerComposing = ref(false)
const highlightSkill = computed(
  () => skillTokens.value.length > 0 && !composerComposing.value
)
const skillOptions = ref(null)
const skillOptionsId = `assistant-skill-options-${useId()}`
const skillMention = ref(null)
const activeSkillIndex = ref(0)
const activeMention = computed(() => !quickNoteMode.value && skillMention.value)
const matchingSkills = computed(() => {
  const query = activeMention.value?.query
  if (query === undefined) return []
  return enabledSkills.value.filter((skill) =>
    skill.name.normalize("NFKC").toLocaleLowerCase().includes(query)
  )
})
let copyTimer
const hasMoreThreads = ref(false)
const hasMoreMessages = ref(false)
let threadPage = 0
let messagePage = 0
let historySequence = 0
let eventVersion = 0
let settingsVersion = 0
let softwareSkillsVersion = 0
let disposed = false
let unsubscribe
let unsubscribeSettings
const examples = [
  "查看当前桌宠和应用设置",
  "打开 JSON 工具，读取当前内容",
  "让桌宠读书，并告诉我现在的状态",
  "帮我整理今天的工作安排"
]
const toolCatalog = ref([])
const enabledCapabilityCount = computed(
  () =>
    enabledSkills.value.length +
    toolCatalog.value.filter(
      (tool) => !settings.value.disabledTools?.includes(tool.id || tool.name)
    ).length
)
const toolNames = {
  assistant_workspace_files: "工作区文件",
  read_app_config: "读取应用配置",
  update_app_settings: "修改应用设置",
  open_app_window: "打开窗口",
  set_pet_action: "控制桌宠",
  read_json_editor: "读取 JSON 编辑器",
  write_json_editor: "写入 JSON 编辑器"
}
const running = computed(() =>
  ["thinking", "working", "replying", "cancelling"].includes(task.value.status)
)
const busy = computed(() => submitting.value || running.value)
const currentTask = computed(
  () =>
    task.value.threadId === threadId.value &&
    Boolean(task.value.runId) &&
    task.value.operation !== "compress"
)
const statusText = computed(() =>
  settings.value.enabled === false
    ? "已关闭"
    : {
        thinking: "思考中",
        working: "调用工具中",
        replying: "正在回复",
        cancelling: "正在停止",
        completed: "已完成",
        failed: "执行失败",
        cancelled: "已停止"
      }[task.value.status] || "就绪"
)
const invalidTarget = computed(() => {
  const { targetId } = composerSettings.value
  return (
    targetId &&
    !local.value &&
    !props.providers.some(
      (item) => item.id === targetId && item.enabled !== false
    ) &&
    !props.codexAccounts.some(
      (item) => `account:${item.id}` === targetId && item.disabled !== true
    )
  )
})
const canSend = computed(() =>
  quickNoteMode.value
    ? Boolean(
        draftMessage.value.trim() &&
        composerSettings.value.targetId &&
        composerSettings.value.model &&
        initialized.value &&
        !noteSaving.value &&
        !invalidTarget.value
      )
    : initialized.value &&
      settings.value.enabled !== false &&
      !busy.value &&
      !historyLoading.value &&
      Boolean(
        (!conversationWorkspaceId.value || associatedWorkspace.value) &&
        (draftMessage.value.trim() ||
          images.value.length ||
          activeAttachments.value.length) &&
        composerSettings.value.targetId &&
        composerSettings.value.model
      ) &&
      !invalidTarget.value
)

// 活动任务由快照显示，历史中只隐藏本轮消息，避免重进窗口时重复渲染。
const visibleMessages = computed(() => {
  if (!currentTask.value) return messages.value
  const index = messages.value.findLastIndex(
    (message) => message.id === task.value.runId
  )
  const saved = messages.value[index]
  const history = index < 0 ? messages.value : messages.value.slice(0, index)
  return [
    ...history,
    {
      id: `user-${task.value.runId}`,
      role: "user",
      text: task.value.message,
      images: task.value.images || [],
      createdAt: saved?.createdAt,
      modelSwitch: saved?.modelSwitch ?? task.value.modelSwitch,
      tools: []
    }
  ]
})
// 历史和当前流式消息共用卡片，保留本轮去重与工具进度的既有规则。
const displayMessages = computed(() =>
  [
    ...visibleMessages.value.map((message) => ({
      ...message,
      status: message.error ? "failed" : "completed",
      statusLabel: message.error ? "执行失败" : "已完成"
    })),
    ...(currentTask.value
      ? [
          {
            id: `task-${task.value.runId}`,
            role: "assistant",
            text: task.value.text,
            tools: task.value.tools || [],
            error: task.value.error,
            status: task.value.status,
            statusLabel: statusText.value,
            pending: running.value
          }
        ]
      : [])
  ].map((message) => ({
    ...message,
    executionTools: message.tools.filter(
      (tool) => tool.name !== "ask_user_choice"
    )
  }))
)

// 使用发送时的来源名称，旧记录按来源 ID 查询现有配置。
function formatModelSwitch({ from, to }) {
  const models = [from, to].map(({ model, targetId, providerName }) => {
    if (providerName) return `${providerName} / ${model}`
    if (targetId === "local") return `本地模型 / ${model}`
    const account = props.codexAccounts.find(
      (item) => `account:${item.id}` === targetId
    )
    const source =
      props.providers.find((item) => item.id === targetId)?.name ||
      account?.email ||
      account?.accountId ||
      targetId
    return `${source} / ${model}`
  })
  return `模型已切换 · ${models.join(" → ")}`
}

// 只拦截图片粘贴，普通文字继续由输入框处理。
async function pasteImages(event) {
  const files = Array.from(event.clipboardData?.files || [])
  if (!files.some((file) => file.type.startsWith("image/"))) return
  event.preventDefault()
  try {
    images.value = await readAssistantImages(files, images.value)
  } catch (error) {
    errorMessage.value = error.message || String(error)
  }
}

async function copyMessage(message) {
  try {
    await navigator.clipboard.writeText(message.text)
    if (disposed) return
    copiedMessageId.value = message.id
    clearTimeout(copyTimer)
    copyTimer = window.setTimeout(() => {
      copiedMessageId.value = ""
    }, 2000)
  } catch (error) {
    errorMessage.value = `复制失败：${error.message || error}`
  }
}

// 速记直接保存当前回答，重试沿用最近一轮输入和附件。
async function saveMessageNote(message) {
  try {
    await quickNotesApi.invoke("new", { content: message.text })
    noteMessageId.value = message.id
  } catch (error) {
    errorMessage.value = error.message || String(error)
  }
}
const noteMessageId = ref("")
function regenerateMessage() {
  const last = displayMessages.value.findLast(
    (message) => message.role === "user"
  )
  if (last) submitChat(last.text, last.images, false, true)
}

function leaveAssistant() {
  if (props.standalone) openMainPanel()
  else emit("back")
}

function closeFilePreview() {
  workspaceTree.value?.closePreview()
  workspacePreview.value = null
}

function exitWorkspace() {
  closeFilePreview()
  enterWorkspace(null)
}

// 将原文件保存到当前工作区，文件符号和聊天正文分别维护。
async function attachFiles() {
  if (attaching.value) return
  const id = associatedWorkspace.value?.id || "default"
  attaching.value = true
  errorMessage.value = ""
  try {
    const paths = await systemApi.selectFiles({ title: "选择要添加的文件" })
    if (!paths.length || disposed) return
    const result = await assistantApi.attachWorkspaceFiles(paths, id)
    if (disposed) return
    attachments.value.push(
      ...result.files.map((file) => ({ ...file, workspaceId: id }))
    )
    if (result.error) errorMessage.value = result.error
  } catch (error) {
    if (!disposed) errorMessage.value = error.message || String(error)
  } finally {
    attaching.value = false
  }
}

// 档位按当前模型查询，模型切换时忽略上一组查询的结果。
watch(
  [
    () => composerSettings.value.targetId,
    () => composerSettings.value.model,
    () => props.providers,
    () => props.runtimeModels
  ],
  async ([targetId, model], _, onCleanup) => {
    reasoning.value = null
    if (!targetId || targetId === "local" || !model) return
    let expired = false
    onCleanup(() => (expired = true))
    try {
      const limits = await assistantApi.reasoningOptions(targetId, model)
      if (!expired) reasoning.value = limits
    } catch (cause) {
      if (!expired) errorMessage.value = cause.message || String(cause)
    }
  },
  { immediate: true }
)

function selectComposerModel({
  targetId,
  model,
  protocol,
  reasoningEffort,
  contextWindow
}) {
  const next = {
    targetId,
    model,
    protocol,
    reasoningEffort: reasoningEffort || "",
    ...(contextWindow !== settings.value.contextWindow ? { contextWindow } : {})
  }
  const saved = {
    ...settings.value,
    reasoningEffort: settings.value.reasoningEffort || ""
  }
  const changed = Object.entries(next).some(
    ([key, value]) => value !== saved[key]
  )
  // 发送过程中保存的配置即将改变，保留此时重新选回旧值的操作。
  pendingModel.value = changed || submitting.value ? next : null
}

function selectReasoning(index) {
  if (quickNoteMode.value || !reasoningLevels.value[index]) return
  selectComposerModel({
    ...composerSettings.value,
    reasoningEffort: reasoningLevels.value[index]
  })
}

// 点击输入框或移出焦点时收起思考程度浮层。
function closeReasoningMenu(event) {
  if (!event.currentTarget.contains(event.relatedTarget))
    event.currentTarget.open = false
}

async function openMainPanel() {
  try {
    await appApi.showMainPanel({ toolId: "assistant" })
  } catch (error) {
    errorMessage.value = error.message || String(error)
  }
}

async function openJsonEditor() {
  try {
    await appApi.openToolWindow({ toolId: "json-agent" })
  } catch (error) {
    errorMessage.value = error.message || String(error)
  }
}

function normalizeMessage(message) {
  const content = message.content
  const parts = content?.parts || []
  return {
    id: message.id,
    role: message.role,
    createdAt: message.createdAt,
    error: message.error,
    modelSwitch: content?.metadata?.modelSwitch,
    // Mastra 将多模态图片持久化为 file part，刷新历史时恢复为图片附件。
    images: parts
      .filter(
        (part) => part.type === "file" && part.mimeType?.startsWith("image/")
      )
      .map((part) => ({
        dataUrl: part.data.startsWith("data:")
          ? part.data
          : `data:${part.mimeType};base64,${part.data}`,
        mimeType: part.mimeType,
        name: part.filename
      })),
    text:
      typeof content === "string"
        ? content
        : parts
            .filter((part) => part.type === "text")
            .map((part) => part.text)
            .join("") ||
          content?.content ||
          parts.find(
            (part) => part.toolInvocation?.toolName === "ask_user_choice"
          )?.toolInvocation.result?.question ||
          "",
    tools: parts
      .filter((part) => part.type === "tool-invocation")
      .map((part) => {
        const tool = part.toolInvocation
        return {
          id: tool.toolCallId,
          name: tool.toolName,
          input: tool.args,
          output: tool.result,
          status: tool.state === "result" ? "completed" : "running"
        }
      })
  }
}
function formatTool(value) {
  return typeof value === "string" ? value : JSON.stringify(value, null, 2)
}
async function loadMessages(older = false) {
  const sequence = ++historySequence
  const id = threadId.value
  const page = older ? messagePage + 1 : 0
  historyLoading.value = true
  try {
    const result = await assistantApi.messages(id, page)
    if (disposed || sequence !== historySequence || id !== threadId.value)
      return
    const list = older ? messageList.value : null
    const previousHeight = list?.scrollHeight
    const previousTop = list?.scrollTop
    if (list) followMessages = false
    const items = (result.messages || []).map(normalizeMessage)
    messages.value = older ? [...items, ...messages.value] : items
    messagePage = page
    hasMoreMessages.value = result.hasMore || false
    if (list) {
      // 向上分页时补偿新增内容的高度，保留正在阅读的位置。
      await nextTick()
      if (disposed || sequence !== historySequence || id !== threadId.value)
        return
      list.scrollTop = previousTop + list.scrollHeight - previousHeight
      trackMessageScroll(list)
    }
  } catch (error) {
    if (!disposed && sequence === historySequence)
      errorMessage.value = error.message || String(error)
  } finally {
    if (!disposed && sequence === historySequence) historyLoading.value = false
  }
}
async function selectThread(id) {
  workspaceSelection += 1
  if (threadId.value === id) return
  followMessages = true
  threadId.value = id
  messages.value = []
  errorMessage.value = ""
  await loadMessages()
}
let workspaceSelection = 0
async function enterWorkspace(id) {
  const selection = ++workspaceSelection
  try {
    const result = await assistantApi.listThreads(0, id)
    if (disposed || selection !== workspaceSelection) return
    const latest = result.threads[0]
    if (!latest) return newThread(id)
    if (!threads.value.some((thread) => thread.id === latest.id))
      threads.value = [latest, ...threads.value]
    await selectThread(latest.id)
  } catch (error) {
    if (selection === workspaceSelection)
      errorMessage.value = error.message || String(error)
  }
}
async function refreshThreads() {
  const result = await assistantApi.listThreads(0)
  if (disposed) return
  const selected = threads.value.find((thread) => thread.id === threadId.value)
  threads.value =
    selected && !result.threads.some((thread) => thread.id === selected.id)
      ? [...result.threads, selected]
      : result.threads
  hasMoreThreads.value = result.hasMore
  threadPage = 0
}
async function loadMoreThreads() {
  try {
    const result = await assistantApi.listThreads(threadPage + 1)
    if (disposed) return
    threads.value = [
      ...new Map(
        [...threads.value, ...result.threads].map((thread) => [
          thread.id,
          thread
        ])
      ).values()
    ]
    hasMoreThreads.value = result.hasMore
    threadPage += 1
  } catch (error) {
    errorMessage.value = error.message || String(error)
  }
}
function newThread(workspaceId = null) {
  workspaceSelection += 1
  historySequence += 1
  historyLoading.value = false
  hasMoreMessages.value = false
  threadId.value = null
  draftWorkspaceId.value = workspaceId
  messages.value = []
  errorMessage.value = ""
}
async function removeThread(id) {
  try {
    await assistantApi.deleteThread(id)
    if (disposed) return
    const workspaceId = conversationWorkspaceId.value
    threads.value = threads.value.filter((thread) => thread.id !== id)
    if (threadId.value === id) {
      newThread(workspaceId)
    }
  } catch (error) {
    errorMessage.value = error.message || String(error)
  }
}
async function sendMessage() {
  if (!canSend.value) return
  // 选中速记后，发送和 Enter 共用保存入口，不写入聊天会话。
  if (quickNoteMode.value) {
    await noteCapture.value?.capture()
    return
  }
  skillMention.value = null
  const files = [...activeAttachments.value]
  const message = [
    draftMessage.value.trim(),
    files.length
      ? `工作区附件\n${files.map((file) => `- ${file.name}（${file.path}）`).join("\n")}`
      : ""
  ]
    .filter(Boolean)
    .join("\n\n")
  if (await submitChat(message, images.value, true))
    attachments.value = attachments.value.filter(
      (file) => !files.includes(file)
    )
}

// 选项是新的聊天指令，保留编辑中的草稿和附件。
async function submitChat(
  message,
  sentImages = [],
  clearDraft = false,
  regenerate = false
) {
  if (
    busy.value ||
    invalidTarget.value ||
    (!message.trim() && !sentImages.length)
  )
    return
  const workspace = associatedWorkspace.value
  if (conversationWorkspaceId.value && !workspace) return
  const id = threadId.value
  const selection = workspaceSelection
  const pending = pendingModel.value
  const sentDraft = draft.value
  const filesWorkspace =
    workspace?.id || (workspaceCatalog.value ? "default" : undefined)
  submitting.value = true
  errorMessage.value = ""
  try {
    // 重复的引用保留在输入框中，同一个 Skill 在本轮只加载一次。
    const skills = clearDraft
      ? [...new Set(skillTokens.value.map((token) => token.key))].map((key) => {
          const skill = enabledSkills.value.find((item) => item.key === key)
          if (!skill) throw new Error("有 Skill 已不可用，请移除该引用后重试")
          return { source: skill.source, id: skill.id }
        })
      : []
    if (pending) {
      const version = settingsVersion
      await settingsApi.saveSettings({ agents: { assistant: pending } })
      if (disposed) return
      if (version === settingsVersion)
        settings.value = { ...settings.value, ...pending }
      if (pending === pendingModel.value) pendingModel.value = null
    }
    if (selection === workspaceSelection) followMessages = true
    const snapshot = await assistantApi.send({
      threadId: id,
      message,
      images: sentImages,
      ...(regenerate ? { regenerate: true } : {}),
      ...(workspace ? { workspaceMode: true } : {}),
      ...(filesWorkspace ? { workspaceId: filesWorkspace } : {}),
      ...(skills.length ? { skills } : {})
    })
    if (disposed) return
    if (snapshot.createdThread) {
      const thread = snapshot.createdThread
      threads.value = [
        thread,
        ...threads.value.filter((item) => item.id !== thread.id)
      ]
      if (selection === workspaceSelection) threadId.value = thread.id
    }
    // 事件可能先于 IPC 回包到达，已有进度不能被最初的 thinking 快照覆盖。
    if (task.value.runId !== snapshot.runId) task.value = snapshot
    if (clearDraft) {
      if (draft.value === sentDraft) draft.value = ""
      images.value = images.value.filter((image) => !sentImages.includes(image))
    }
    return true
  } catch (error) {
    errorMessage.value = error.message || String(error)
  } finally {
    submitting.value = false
  }
}
async function stop() {
  try {
    await assistantApi.cancel(task.value.runId)
  } catch (error) {
    errorMessage.value = error.message || String(error)
  }
}
async function compressContext() {
  if (busy.value || !threadId.value) return
  submitting.value = true
  errorMessage.value = ""
  try {
    const snapshot = await assistantApi.compress(threadId.value)
    if (!disposed && task.value.runId !== snapshot.runId) task.value = snapshot
  } catch (error) {
    if (!disposed) errorMessage.value = error.message || String(error)
  } finally {
    submitting.value = false
  }
}
// 按光标左侧的输入匹配 Skill，避开邮箱地址和输入法未确认的文字。
function updateSkillMention(event) {
  const input = event.currentTarget
  if (event.isComposing || (event.type !== "compositionend" && input.composing))
    return
  const end = input.selectionStart
  const match =
    !quickNoteMode.value && end === input.selectionEnd
      ? input.value
          .slice(0, end)
          .match(/(?<![\w.+-])[@＠]([^@＠\s，。！？；、]*)$/u)
      : null
  if (!match) {
    skillMention.value = null
    return
  }
  const query = match[1].normalize("NFKC").toLocaleLowerCase()
  const start = end - match[0].length
  if (
    skillTokens.value.some(
      (token) => start < token.start + token.text.length && end > token.start
    )
  ) {
    skillMention.value = null
    return
  }
  if (
    skillMention.value?.start === start &&
    skillMention.value?.query === query
  )
    return
  skillMention.value = { start, end, query }
  activeSkillIndex.value = 0
}

function selectSkill(skill) {
  const mention = activeMention.value
  if (!mention || !skill) return
  const { start, end } = mention
  const text = `「@${skill.name}」`
  if (draft.value.length - (end - start) + text.length > 30000) return
  return replaceComposerText(start, end, text, skill.key)
}

// 替换明确的区间时，同时移除其中的旧标签并更新后续标签的位置。
async function replaceComposerText(start, end, text = "", key) {
  const shift = text.length - (end - start)
  const tokens = skillTokens.value
  skillTokens.value = []
  draft.value = draft.value.slice(0, start) + text + draft.value.slice(end)
  skillTokens.value = [
    ...tokens.filter((token) => token.start + token.text.length <= start),
    ...(key ? [{ key, start, text }] : []),
    ...tokens
      .filter((token) => token.start >= end)
      .map((token) => ({
        ...token,
        start: token.start + shift
      }))
  ]
  skillMention.value = null
  await nextTick()
  composerInput.value?.focus()
  composerInput.value?.setSelectionRange(
    start + text.length,
    start + text.length
  )
  syncComposerScroll()
}

function wholeSkillRange(start, end) {
  for (const token of skillTokens.value) {
    const tokenEnd = token.start + token.text.length
    if (start < tokenEnd && end > token.start) {
      start = Math.min(start, token.start)
      end = Math.max(end, tokenEnd)
    }
  }
  return [start, end]
}

function expandComposerSelection(event) {
  const input = event.currentTarget
  const [start, end] = wholeSkillRange(input.selectionStart, input.selectionEnd)
  if (start !== input.selectionStart || end !== input.selectionEnd)
    input.setSelectionRange(start, end, input.selectionDirection)
}

// 光标落在引用内部时移到附近的边界，避免把光标停在 Skill 名称中间。
function moveComposerCaret(event) {
  const input = event.currentTarget
  if (!input.composing && input.selectionStart === input.selectionEnd) {
    const cursor = input.selectionStart
    const [start, end] = wholeSkillRange(cursor, cursor)
    const edge = cursor - start < end - cursor ? start : end
    if (start !== end) input.setSelectionRange(edge, edge)
  }
  updateSkillMention(event)
}

// 退格、向前删除及选区删改均按整块处理，beforeinput 也覆盖触屏输入。
function deleteComposerSkills(event, backward, forward) {
  const input = event.currentTarget
  let { selectionStart: start, selectionEnd: end } = input
  if (start === end) {
    if (backward) start = Math.max(0, start - 1)
    if (forward) end = Math.min(draft.value.length, end + 1)
  }
  const [first, last] = wholeSkillRange(start, end)
  if (
    !skillTokens.value.some(
      (token) => first < token.start + token.text.length && last > token.start
    )
  )
    return false
  event.preventDefault()
  replaceComposerText(first, last)
  return true
}

function handleComposerEdit(event) {
  if (event.isComposing || !skillTokens.value.length) return
  if (event.inputType.startsWith("delete")) {
    if (event.cancelable) {
      deleteComposerSkills(
        event,
        event.inputType.endsWith("Backward"),
        event.inputType.endsWith("Forward")
      )
    }
  } else if (event.inputType.startsWith("insert")) {
    expandComposerSelection(event)
  }
}

// 高亮层与原生输入框使用同一排版和滚动位置，保留输入法和原生文本选区。
function syncComposerScroll() {
  if (composerInput.value && composerMirror.value)
    composerMirror.value.scrollTop = composerInput.value.scrollTop
}

async function finishComposerComposition(event) {
  composerComposing.value = false
  updateSkillMention(event)
  await nextTick()
  syncComposerScroll()
}

function startComposerComposition(event) {
  composerComposing.value = true
  const input = event.currentTarget
  const [start, end] = wholeSkillRange(input.selectionStart, input.selectionEnd)
  if (start === input.selectionStart && end === input.selectionEnd) return
  input.setSelectionRange(start, end, input.selectionDirection)
}

// 原生正文编辑发生在标签前时移动标签，整段草稿替换时清理旧引用。
watch(
  draft,
  (text, previous) => {
    if (!skillTokens.value.length) return
    let start = 0
    let end = previous.length
    let nextEnd = text.length
    while (start < end && start < nextEnd && previous[start] === text[start])
      start += 1
    while (
      end > start &&
      nextEnd > start &&
      previous[end - 1] === text[nextEnd - 1]
    ) {
      end -= 1
      nextEnd -= 1
    }
    skillTokens.value = skillTokens.value.flatMap((token) => {
      if (end <= token.start)
        return [{ ...token, start: token.start + nextEnd - end }]
      return start >= token.start + token.text.length ? [token] : []
    })
  },
  { flush: "sync" }
)
watch(draft, syncComposerScroll, { flush: "post" })
watch(quickNoteMode, () => {
  skillMention.value = null
})

function handleKeydown(event) {
  if (event.isComposing || event.currentTarget.composing) return
  if (
    skillTokens.value.length &&
    ["Backspace", "Delete"].includes(event.key) &&
    deleteComposerSkills(
      event,
      event.key === "Backspace",
      event.key === "Delete"
    )
  )
    return
  const input = event.currentTarget
  if (
    !event.shiftKey &&
    !event.ctrlKey &&
    !event.altKey &&
    !event.metaKey &&
    input.selectionStart === input.selectionEnd &&
    ["ArrowLeft", "ArrowRight"].includes(event.key)
  ) {
    const cursor = input.selectionStart
    const left = event.key === "ArrowLeft"
    const [start, end] = wholeSkillRange(
      left ? cursor - 1 : cursor,
      left ? cursor : cursor + 1
    )
    const edge = left ? start : end
    if (Math.abs(cursor - edge) > 1) {
      event.preventDefault()
      input.setSelectionRange(edge, edge)
      skillMention.value = null
      return
    }
  }
  if (activeMention.value) {
    if (event.key === "Escape") {
      event.preventDefault()
      skillMention.value = null
      return
    }
    const count = matchingSkills.value.length
    if (count && ["ArrowDown", "ArrowUp"].includes(event.key)) {
      event.preventDefault()
      const step = event.key === "ArrowDown" ? 1 : -1
      activeSkillIndex.value = (activeSkillIndex.value + step + count) % count
      skillOptions.value?.children[activeSkillIndex.value]?.scrollIntoView({
        block: "nearest"
      })
      return
    }
    if (count && event.key === "Enter" && !event.shiftKey) {
      event.preventDefault()
      selectSkill(
        matchingSkills.value[activeSkillIndex.value] || matchingSkills.value[0]
      )
      return
    }
  }
  if (event.key === "Enter" && !event.shiftKey) {
    event.preventDefault()
    sendMessage()
  }
}
async function openWindow() {
  try {
    await appApi.openToolWindow({ toolId: "assistant" })
  } catch (error) {
    errorMessage.value = error.message || String(error)
  }
}
async function openSettings() {
  try {
    await appApi.showMainPanel({ toolId: "assistant-settings" })
  } catch (error) {
    errorMessage.value = error.message || String(error)
  }
}
// 用户停在历史消息时暂停跟随，回到末尾附近后继续跟随回复。
function trackMessageScroll(list) {
  followMessages = list.scrollHeight - list.clientHeight - list.scrollTop <= 24
}
function scrollToEnd() {
  if (!followMessages) return
  const id = threadId.value
  nextTick(() => {
    const list = messageList.value
    if (followMessages && id === threadId.value && list)
      list.scrollTop = list.scrollHeight
  })
}
function applyEvent(event) {
  if (disposed) return
  if (event.type === "state") {
    eventVersion += 1
    const previous = task.value
    task.value = event.state
    if (
      previous.status !== task.value.status &&
      ["completed", "failed", "cancelled"].includes(task.value.status)
    ) {
      eventVersion += 1
      refreshThreads().catch((error) => {
        errorMessage.value = error.message || String(error)
      })
      if (threadId.value === task.value.threadId) loadMessages()
      if (task.value.operation === "compress" && task.value.error)
        errorMessage.value = task.value.error
    }
  } else if (event.type === "text-delta" && event.runId === task.value.runId) {
    task.value.text = (task.value.text || "") + (event.text || "")
    if (task.value.status !== "cancelling") task.value.status = "replying"
  }
}
async function initialize() {
  if (loading.value) return
  loading.value = true
  errorMessage.value = ""
  try {
    // 先监听再取快照，后台正在运行时也能恢复文本和工具进度。
    if (!unsubscribe) {
      const listener = await assistantApi.onEvent(applyEvent)
      if (disposed) {
        listener()
        return
      }
      unsubscribe = listener
    }
    if (!unsubscribeSettings) {
      const listener = await appApi.onStateChangedReady((snapshot) => {
        if (disposed) return
        if (snapshot.assistantWorkspaces)
          updateWorkspaceCatalog(snapshot.assistantWorkspaces)
        if (Array.isArray(snapshot.skills)) {
          softwareSkillsVersion += 1
          softwareSkills.value = snapshot.skills
        }
        if (!snapshot.appSettings?.agents?.assistant) return
        settingsVersion += 1
        const wasDisabled = settings.value.enabled === false
        settings.value = {
          protocol: "auto",
          ...snapshot.appSettings.agents.assistant
        }
        if (wasDisabled && settings.value.enabled !== false) initialize()
      })
      if (disposed) {
        listener()
        return
      }
      unsubscribeSettings = listener
    }
    const version = eventVersion
    const configVersion = settingsVersion
    const skillsVersion = softwareSkillsVersion
    const catalogVersion = workspaceVersion
    const result = await assistantApi.bootstrap()
    if (disposed) return
    if (configVersion === settingsVersion)
      settings.value = { protocol: "auto", ...result.settings }
    if (skillsVersion === softwareSkillsVersion)
      softwareSkills.value = result.softwareSkills || []
    if (catalogVersion === workspaceVersion && result.assistantWorkspaces)
      updateWorkspaceCatalog(result.assistantWorkspaces)
    builtinSkills.value = result.builtinSkills || []
    toolCatalog.value = result.tools || []
    if (version === eventVersion) task.value = result.state
    threads.value = result.threads.threads
    hasMoreThreads.value = result.threads.hasMore
    initialized.value = true
    const id =
      threads.value.find((item) => item.id === task.value.threadId)?.id ||
      threads.value[0]?.id
    if (id) await selectThread(id)
    else newThread()
  } catch (error) {
    if (!disposed) errorMessage.value = error.message || String(error)
  } finally {
    if (!disposed) loading.value = false
  }
}
watch(displayMessages, scrollToEnd)
// 点击浮层外部，即使焦点未发生变化也能收起思考面板。
function dismissReasoning(event) {
  const menu = reasoningMenu.value
  if (menu?.open && !menu.contains(event.target)) menu.open = false
}
onMounted(() => {
  document.addEventListener("pointerdown", dismissReasoning)
  initialize()
})
onBeforeUnmount(() => {
  disposed = true
  historySequence += 1
  unsubscribe?.()
  unsubscribeSettings?.()
  document.removeEventListener("pointerdown", dismissReasoning)
  clearTimeout(copyTimer)
})
</script>

<style scoped lang="less">
.application-assistant {
  position: relative;
  display: flex;
  height: 100%;
  min-width: 0;
  min-height: 0;
  --color-panel: light-dark(#ffffff, #191c1f);
  --color-panel-soft: light-dark(#fafafa, #22262a);
  --color-primary-soft: light-dark(#f4f4f5, #263746);
  --color-line: light-dark(#e5e5e7, #343a40);
  --color-line-strong: light-dark(#d4d4d8, #4a535c);
  --assistant-header-height: 54px;
  background: light-dark(#ffffff, #101214);
  overflow: hidden;
  color: var(--color-text);
  font-size: var(--font-size-base);
  &.assistant-resizing-sidebar {
    cursor: col-resize;
    user-select: none;
    .assistant-sidebar-divider::after {
      background: var(--color-primary);
    }
  }
  .assistant-sidebar-divider {
    position: absolute;
    z-index: 3;
    inset: var(--assistant-header-height) auto 0
      calc(var(--assistant-sidebar-width) - 2px);
    width: 10px;
    touch-action: none;
    cursor: col-resize;
    &::after {
      position: absolute;
      inset: 0 auto 0 1px;
      width: 2px;
      content: "";
    }
    &:hover::after,
    &:focus-visible::after {
      background: var(--color-primary);
    }
  }
  .assistant-button,
  .assistant-icon-button {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex: none;
    gap: 6px;
    min-height: 36px;
    padding: 7px 12px;
    border: 1px solid var(--color-line);
    border-radius: 7px;
    background: var(--color-panel);
    color: var(--color-text);
    font: inherit;
    font-size: var(--font-size-sm);
    cursor: pointer;
    transition:
      background-color 150ms,
      border-color 150ms;
    &:hover {
      border-color: var(--color-line-strong);
      background: var(--color-panel-soft);
    }
    &:focus-visible {
      outline: 2px solid var(--color-primary);
      outline-offset: 2px;
    }
    &:disabled {
      opacity: 0.45;
      cursor: default;
    }
  }
  .assistant-icon-button {
    width: 36px;
    height: 36px;
    padding: 0;
  }
  .assistant-sidebar-link {
    border: 0;
    padding: 0 4px;
    background: transparent;
    color: var(--color-primary);
    font: inherit;
    font-size: var(--font-size-sm);
    cursor: pointer;
  }
  .assistant-workspace-sidebar {
    display: flex;
    width: var(--assistant-sidebar-width);
    min-height: 0;
    flex: none;
    flex-direction: column;
    border-right: 1px solid var(--color-line);
    background: var(--color-panel);
    .assistant-sidebar-top,
    .assistant-sidebar-tabs {
      display: flex;
      gap: 4px;
      align-items: center;
      padding: 8px 10px;
      .assistant-button {
        flex: 1;
        border-color: transparent;
        &[aria-pressed="true"] {
          background: var(--color-primary-soft);
        }
      }
    }
    .assistant-sidebar-top {
      height: var(--assistant-header-height);
      flex: none;
      padding-block: 0;
      .assistant-sidebar-back {
        justify-content: flex-start;
        line-height: 1;
      }
    }
    .assistant-draft-button {
      justify-content: flex-start;
      margin: 0 12px;
      border-radius: 10px;
    }
    .assistant-sidebar-footer {
      display: flex;
      flex-direction: column;
      padding: 7px 10px;
      gap: 4px;
      border-top: 1px solid var(--color-line);
      .assistant-footer-button {
        justify-content: flex-start;
        border-color: transparent;
        .assistant-footer-badge {
          margin-left: auto;
          padding: 1px 7px;
          border-radius: 12px;
          background: var(--color-primary-soft);
          color: var(--color-text-muted);
        }
      }
    }
  }
  .assistant-stage {
    display: flex;
    min-width: 0;
    min-height: 0;
    flex: 1;
    flex-direction: column;
    .assistant-header {
      display: flex;
      height: var(--assistant-header-height);
      flex: none;
      align-items: center;
      justify-content: space-between;
      gap: 10px;
      padding: 0 16px;
      border-bottom: 1px solid var(--color-line);
      background: var(--color-panel);
      .assistant-heading,
      .assistant-header-actions {
        display: flex;
        align-items: center;
        gap: 6px;
      }
      .assistant-heading {
        min-width: 0;
      }
      .assistant-header-actions {
        flex: none;
        .assistant-connection {
          display: inline-flex;
          align-items: center;
          gap: 6px;
          padding: 4px 8px;
          border-radius: 12px;
          background: var(--color-primary-soft);
          color: var(--color-text-muted);
          font-size: var(--font-size-xs);
          .assistant-connection-dot {
            width: 6px;
            height: 6px;
            border-radius: 50%;
            background: var(--color-text-soft);
          }
          &.assistant-connection-ready .assistant-connection-dot {
            background: var(--color-success);
          }
        }
      }
    }
  }
  .assistant-layout {
    position: relative;
    display: flex;
    flex: 1;
    min-height: 0;
    .assistant-path-bar {
      display: flex;
      min-width: 0;
      align-items: center;
      justify-content: space-between;
      gap: 10px;
      padding: 6px 10px;
      border-bottom: 1px solid var(--color-line);
      background: var(--color-panel);

      .assistant-path {
        min-width: 0;
        max-height: 76px;
        overflow: auto;

        .assistant-path-list {
          display: flex;
          flex-wrap: wrap;
          align-items: center;
          gap: 3px;
          margin: 0;
          padding: 0;
          list-style: none;

          .assistant-path-item {
            display: flex;
            min-width: 0;
            max-width: 100%;
            align-items: center;
            gap: 3px;
            font-size: var(--font-size-sm);
            overflow-wrap: anywhere;

            .assistant-path-link {
              padding: 4px 3px;
              border: 0;
              border-radius: 4px;
              background: transparent;
              color: var(--color-text-muted);
              text-align: start;
              font: inherit;
              overflow-wrap: anywhere;
              cursor: pointer;

              &:hover {
                background: var(--color-panel-soft);
                color: var(--color-primary);
              }
            }
          }
        }
      }

      .assistant-path-actions {
        display: flex;
        flex: none;
        align-items: center;
        gap: 5px;
      }
    }

    > .assistant-preview {
      display: flex;
      flex-direction: column;
      overflow: auto;
      background: var(--color-panel);
      flex: 0 0 44%;
      min-width: 340px;
      border-left: 1px solid var(--color-line);
      .assistant-preview-image {
        min-height: 0;
        width: 100%;
        padding: 12px;
        object-fit: contain;
      }

      .assistant-preview-status {
        margin: 16px;
        color: var(--color-text-muted);
      }
    }

    > .assistant-workspace:not(.assistant-preview) {
      // 消息和输入舱共用留白，给宽窗口更多正文空间，超宽时限制行长。
      --assistant-content-inset: max(
        20px,
        min(7%, calc((100% - 760px) / 2)),
        calc((100% - 1120px) / 2)
      );
      display: flex;
      min-width: 0;
      min-height: 0;
      flex: 1;
      flex-direction: column;
      overflow: hidden;
      .assistant-messages {
        flex: 1;
        min-height: 0;
        overflow-y: auto;
        padding: 22px var(--assistant-content-inset) 48px;
        scrollbar-gutter: stable;
        .assistant-earlier {
          display: flex;
          margin: 0 auto 24px;
        }
        .assistant-welcome {
          display: flex;
          max-width: 600px;
          flex-direction: column;
          align-items: center;
          margin: clamp(32px, 12vh, 120px) auto 28px;
          text-align: center;
          .assistant-welcome-icon {
            width: 64px;
            height: 64px;
            object-fit: contain;
          }
          .assistant-welcome-title {
            margin: 18px 0 8px;
            font-size: var(--font-size-lg);
          }
          .assistant-welcome-description {
            margin: 0;
            color: var(--color-text-muted);
            font-size: var(--font-size-sm);
            line-height: 1.7;
          }
          .assistant-examples {
            display: grid;
            width: 100%;
            grid-template-columns: repeat(2, minmax(0, 1fr));
            gap: 8px;
            margin-top: 20px;
            .assistant-example {
              display: flex;
              align-items: center;
              justify-content: space-between;
              gap: 16px;
              padding: 10px 14px;
              border: 1px solid var(--color-line);
              border-radius: 8px;
              background: var(--color-panel);
              color: var(--color-text);
              font: inherit;
              font-size: var(--font-size-sm);
              text-align: left;
              cursor: pointer;
              &:hover {
                background: var(--color-panel-soft);
                border-color: var(--color-line-strong);
              }
            }
          }
        }
        .assistant-message {
          display: flex;
          align-items: flex-start;
          width: 100%;
          margin: 0 auto 22px;
          gap: 10px;
          .assistant-message-avatar {
            flex: none;
            width: 22px;
            height: 22px;
            object-fit: contain;
          }
          .assistant-message-main {
            width: fit-content;
            max-width: 100%;
            min-width: 0;
            .assistant-message-header {
              display: flex;
              align-items: center;
              flex-wrap: wrap;
              gap: 8px;
              margin-bottom: 8px;
              .assistant-message-label {
                font-size: var(--font-size-sm);
              }
              .assistant-message-date {
                color: var(--color-text-soft);
                font-size: var(--font-size-xs);
              }
              .assistant-message-status {
                display: inline-flex;
                align-items: center;
                gap: 4px;
                color: var(--color-text-muted);
                font-size: var(--font-size-xs);
                &.assistant-message-status-failed {
                  color: var(--color-danger);
                }
                .assistant-loading-icon {
                  animation: assistant-spin 1s linear infinite;
                }
              }
            }
            .assistant-message-body {
              position: relative;
              min-width: 0;
              .assistant-message-text {
                overflow-wrap: anywhere;
                font-size: var(--font-size-base);
                line-height: 1.75;
              }
              .assistant-execution {
                margin-top: 8px;
                border: 1px solid var(--color-line);
                border-radius: 6px;
                &[open] {
                  .assistant-execution-summary {
                    .assistant-execution-chevron {
                      transform: rotate(90deg);
                    }
                  }
                }
                .assistant-execution-summary {
                  display: flex;
                  align-items: center;
                  gap: 8px;
                  padding: 6px 9px;
                  color: var(--color-text-muted);
                  font-size: var(--font-size-xs);
                  list-style: none;
                  cursor: pointer;
                }
                .assistant-tool {
                  border-top: 1px solid var(--color-line);
                  .assistant-tool-summary {
                    padding: 6px 9px 6px 26px;
                    color: var(--color-text-muted);
                    font-size: var(--font-size-xs);
                    cursor: pointer;
                  }
                  .assistant-tool-detail {
                    max-height: 240px;
                    margin: 0;
                    overflow: auto;
                    padding: 8px 12px;
                    border-top: 1px solid var(--color-line);
                    white-space: pre-wrap;
                    overflow-wrap: anywhere;
                    font-size: var(--font-size-xs);
                  }
                }
              }
              .assistant-pending {
                display: inline-flex;
                align-items: center;
                gap: 9px;
                padding: 5px 10px;
                border: 1px solid var(--color-line);
                border-radius: 7px;
                background: var(--color-panel-soft);
                color: var(--color-text-muted);
                font-size: var(--font-size-xs);

                .assistant-pending-dots {
                  display: inline-flex;
                  gap: 3px;

                  > i {
                    width: 4px;
                    height: 4px;
                    border-radius: 50%;
                    background: var(--color-primary);
                    animation: assistant-think-dot 1.3s ease-in-out infinite;

                    &:nth-child(2) {
                      animation-delay: 130ms;
                    }
                    &:nth-child(3) {
                      animation-delay: 260ms;
                    }
                  }
                }
              }
            }
            .assistant-message-actions {
              display: flex;
              align-items: center;
              gap: 3px;
              margin-top: 6px;
              .assistant-icon-button {
                min-height: 26px;
                width: 26px;
                height: 26px;
                padding: 0;
                border-color: transparent;
                color: var(--color-text-muted);
                &.assistant-message-copied {
                  color: var(--color-success);
                }
              }
            }
          }
          &.assistant-message-user {
            flex-wrap: wrap;
            justify-content: flex-end;
            .assistant-model-switch {
              display: flex;
              width: 100%;
              align-items: center;
              gap: 12px;
              margin: -6px 0 16px;
              color: var(--color-text-muted);
              font-size: var(--font-size-xs);
              line-height: 1.6;
              text-align: center;
              &::before,
              &::after {
                flex: 1;
                height: 1px;
                background: var(--color-line);
                content: "";
              }
              .assistant-model-switch-text {
                max-width: 80%;
                overflow-wrap: anywhere;
              }
            }
            .assistant-message-main {
              .assistant-message-actions {
                justify-content: flex-end;
              }
              .assistant-message-header {
                justify-content: flex-end;
              }
              .assistant-message-body {
                padding: 10px 14px;
                border-radius: 18px 18px 4px 18px;
                background: light-dark(#ececee, #22262a);
                .assistant-message-text {
                  white-space: pre-wrap;
                }
              }
            }
          }
        }
      }
      .assistant-composer-wrap {
        flex: none;
        padding: 4px var(--assistant-content-inset) 9px;
        .assistant-context-bar {
          display: flex;
          min-height: 24px;
          align-items: center;
          justify-content: space-between;
          gap: 10px;
          margin-bottom: 6px;
          padding-inline: 11px;
          color: var(--color-text-muted);
          font-size: var(--font-size-xs);
          .assistant-workspace-context {
            display: inline-flex;
            min-width: 0;
            min-height: 24px;
            align-items: center;
            gap: 6px;
            padding: 0 4px;
            margin-inline-start: -4px;
            border: 0;
            border-radius: 5px;
            background: transparent;
            color: inherit;
            font: inherit;
            cursor: pointer;
            &:hover {
              background: var(--color-panel-soft);
              color: var(--color-text);
            }
            .assistant-workspace-context-name {
              min-width: 0;
              overflow: hidden;
              text-overflow: ellipsis;
              white-space: nowrap;
            }
            .assistant-workspace-context-close {
              flex: none;
              color: var(--color-text-soft);
            }
          }
          .assistant-context-skill {
            flex: 0 0 auto;
          }
        }
        .assistant-hint {
          margin: 0 0 8px;
          color: var(--color-text-muted);
          font-size: var(--font-size-xs);
          line-height: 1.6;
        }
        .assistant-composer {
          border-radius: 20px;
          box-shadow: 0 4px 18px #0000000d;
          &.assistant-composer-note {
            border-color: var(--color-warning);
          }
          padding: 7px 8px;
          border: 1px solid var(--color-line-strong);
          border-radius: 20px;
          background: var(--color-panel);
          &:focus-within {
            border-color: var(--color-primary);
          }
          &.assistant-composer-note:focus-within {
            border-color: var(--color-warning);
          }
          .assistant-attachments {
            display: flex;
            flex-wrap: wrap;
            gap: 6px;
            margin-bottom: 8px;

            .assistant-attachment {
              min-width: 0;
              max-width: 100%;

              .assistant-attachment-name {
                overflow: hidden;
                text-overflow: ellipsis;
                white-space: nowrap;
              }
            }
          }
          .assistant-input-area {
            position: relative;
            margin: 0 0 6px;

            .assistant-input {
              field-sizing: content;
              display: block;
              box-sizing: border-box;
              width: 100%;
              height: 54px;
              margin: 0;
              padding: 0 2px;
              resize: none;
              border: 0;
              outline: none;
              background: transparent;
              color: var(--color-text);
              font: inherit;
              font-size: var(--font-size-base);
              line-height: 1.6;
              white-space: pre-wrap;
              overflow: auto;
              overflow-wrap: break-word;
              scrollbar-gutter: stable;

              &::placeholder {
                color: var(--color-text-soft);
              }

              &.assistant-input-highlighted {
                position: relative;
                color: transparent;
                caret-color: var(--color-text);

                &::selection {
                  color: transparent;
                  background: color-mix(
                    in srgb,
                    var(--color-primary) 24%,
                    transparent
                  );
                }
              }
            }

            .assistant-input-mirror {
              position: absolute;
              inset: 0;
              overflow: hidden;
              pointer-events: none;

              .assistant-skill-tag {
                border-radius: 4px;
                background: var(--color-primary-soft);
                color: var(--color-primary);
                box-decoration-break: clone;
              }
            }

            .assistant-skill-menu {
              position: absolute;
              bottom: calc(100% + 8px);
              left: 0;
              z-index: 5;
              width: min(340px, 100%);
              max-height: 226px;
              padding: 5px;
              overflow: auto;
              border: 1px solid var(--color-line-strong);
              border-radius: 8px;
              background: var(--color-panel);
              box-shadow: var(--shadow-panel);

              .assistant-skill-options {
                margin: 0;
                padding: 0;
                list-style: none;

                .assistant-skill-option {
                  display: flex;
                  min-width: 0;
                  flex-direction: column;
                  gap: 3px;
                  padding: 7px 9px;
                  border-radius: 5px;
                  cursor: pointer;

                  &[aria-selected="true"] {
                    background: var(--color-panel-soft);
                    color: var(--color-primary);
                  }

                  .assistant-skill-option-heading {
                    display: flex;
                    align-items: center;
                    justify-content: space-between;
                    gap: 8px;

                    .assistant-skill-option-name {
                      overflow: hidden;
                      text-overflow: ellipsis;
                      white-space: nowrap;
                    }

                    .assistant-skill-option-source {
                      flex: none;
                      color: var(--color-text-muted);
                      font-size: var(--font-size-xs);
                    }
                  }

                  .assistant-skill-option-description {
                    overflow: hidden;
                    text-overflow: ellipsis;
                    white-space: nowrap;
                  }

                  .assistant-skill-option-description {
                    color: var(--color-text-muted);
                    font-size: var(--font-size-xs);
                  }
                }
              }

              .assistant-skill-empty {
                margin: 0;
                padding: 8px;
                color: var(--color-text-muted);
                font-size: var(--font-size-xs);
              }
            }
          }
          .assistant-composer-foot {
            display: flex;
            flex-wrap: wrap;
            align-items: center;
            justify-content: flex-end;
            gap: 6px;
            .assistant-composer-tools {
              display: flex;
              flex: none;
              gap: 4px;
              margin-inline-end: auto;
              .assistant-icon-button {
                border-color: transparent;
                color: var(--color-text-muted);
              }
            }
            .assistant-composer-actions {
              display: flex;
              flex: none;
              align-items: center;
              justify-content: flex-end;
              gap: 6px;

              .assistant-note-mode {
                flex: none;
              }
              .assistant-reasoning {
                &.assistant-reasoning-disabled {
                  opacity: 0.55;
                }
                position: relative;
                flex: none;

                .assistant-reasoning-trigger {
                  white-space: nowrap;
                  list-style: none;

                  &::-webkit-details-marker {
                    display: none;
                  }
                }

                .assistant-reasoning-panel {
                  position: absolute;
                  right: 0;
                  bottom: calc(100% + 8px);
                  z-index: 6;
                  display: flex;
                  width: 176px;
                  padding: 9px 12px;
                  border: 1px solid var(--color-line-strong);
                  border-radius: 8px;
                  background: var(--color-panel);
                  box-shadow: var(--shadow-panel);
                  .assistant-reasoning-range {
                    --assistant-reasoning-progress: calc(
                      6px + (100% - 12px) * var(--assistant-reasoning-ratio)
                    );
                    width: 100%;
                    height: 16px;
                    margin: 0;
                    appearance: none;
                    border: 0;
                    background: linear-gradient(
                        to right,
                        var(--color-primary) var(--assistant-reasoning-progress),
                        var(--color-line) 0
                      )
                      center / 100% 5px no-repeat;
                    cursor: pointer;
                    &::-webkit-slider-thumb {
                      width: 12px;
                      height: 12px;
                      appearance: none;
                      border: 0;
                      border-radius: 50%;
                      background: var(--color-primary);
                    }
                  }
                }
              }
              .assistant-send,
              .assistant-stop {
                width: 36px;
                height: 36px;
                min-width: 0;
                padding: 0;
                border-radius: 50%;
              }
              .assistant-send {
                border-color: var(--color-primary-solid);
                background: var(--color-primary-solid);
                color: #fff;
              }
              .assistant-stop {
                border-color: var(--color-danger-line);
                background: var(--color-danger-soft);
                color: var(--color-danger);
              }
            }
          }
        }
        .assistant-keyboard-hint {
          margin: 6px 0 0;
          text-align: center;
          color: var(--color-text-soft);
          font-size: var(--font-size-xs);
        }
      }
      .assistant-error {
        margin: 8px 0;
        color: var(--color-danger);
        overflow-wrap: anywhere;
        font-size: var(--font-size-sm);
        line-height: 1.6;
      }
    }
  }
  &.assistant-narrow {
    .assistant-layout {
      .assistant-preview {
        position: absolute;
        inset: 0 0 0 auto;
        z-index: 4;
        width: min(100%, 540px);
        min-width: 0;
        box-shadow: var(--shadow-panel);
      }
    }
  }
  :deep(.el-overlay) {
    position: absolute;
  }
  :deep(.assistant-history-drawer) {
    max-width: 100%;
    background: var(--color-panel);
    .el-drawer__header {
      margin-bottom: 0;
      padding: 18px;
      border-bottom: 1px solid var(--color-line);
      color: var(--color-text);
    }
    .el-drawer__title {
      font-size: var(--font-size-lg);
    }
    .el-drawer__body {
      min-height: 0;
      padding: 0;
      display: flex;
      flex-direction: column;
    }
  }
  .assistant-workspace-sidebar {
    .assistant-history {
      display: flex;
      flex: 1;
      min-height: 0;
      flex-direction: column;
      .assistant-thread-list {
        flex: 1;
        min-height: 0;
        overflow: auto;
        padding: 0 10px 16px;
        .assistant-thread-group {
          padding-block: 4px;
          &.assistant-thread-general {
            border-top: 1px solid var(--color-line);
          }
          &[open] {
            .assistant-thread-group-head {
              .assistant-group-chevron {
                transform: rotate(90deg);
              }
            }
          }
          .assistant-thread-group-head {
            display: flex;
            align-items: center;
            gap: 5px;
            min-height: 32px;
            padding: 0 3px;
            cursor: pointer;
            list-style: none;
            color: var(--color-text-muted);
            font-size: var(--font-size-sm);
            .assistant-icon-button {
              margin-left: auto;
              height: 28px;
              min-height: 28px;
            }
          }
          .assistant-thread {
            position: relative;
            display: flex;
            align-items: center;
            margin-bottom: 4px;
            border-radius: 7px;
            &.assistant-thread-active {
              background: var(--color-primary-soft);
            }
            &:hover {
              background: var(--color-panel-soft);
            }
            .assistant-thread-select {
              display: flex;
              flex: 1;
              min-width: 0;
              flex-direction: column;
              gap: 5px;
              padding: 12px;
              border: 0;
              border-radius: inherit;
              background: transparent;
              color: var(--color-text);
              text-align: left;
              font: inherit;
              cursor: pointer;
              .assistant-thread-title {
                overflow: hidden;
                text-overflow: ellipsis;
                white-space: nowrap;
                font-size: var(--font-size-base);
              }
              .assistant-thread-date {
                color: var(--color-text-muted);
                font-size: var(--font-size-xs);
              }
            }
            .assistant-thread-menu {
              flex: none;
              margin-right: 8px;
              .assistant-thread-menu-trigger {
                display: flex;
                align-items: center;
                justify-content: center;
                width: 28px;
                height: 30px;
                border-radius: 6px;
                color: var(--color-text-muted);
                cursor: pointer;
                list-style: none;
                &::-webkit-details-marker {
                  display: none;
                }
                &:hover {
                  background: var(--color-panel);
                }
              }
              .assistant-thread-delete {
                position: absolute;
                top: 48px;
                right: 8px;
                z-index: 2;
                display: flex;
                align-items: center;
                gap: 6px;
                padding: 9px 12px;
                border: 1px solid var(--color-line);
                border-radius: 6px;
                background: var(--color-panel);
                box-shadow: var(--shadow-panel);
                color: var(--color-danger);
                font: inherit;
                font-size: var(--font-size-sm);
                cursor: pointer;
                &:disabled {
                  opacity: 0.45;
                  cursor: default;
                }
              }
            }
          }
          .assistant-thread-empty {
            margin: 5px 8px;
            color: var(--color-text-muted);
            font-size: var(--font-size-sm);
          }
        }
      }
    }
  }
}
@keyframes assistant-think-dot {
  0%,
  65%,
  100% {
    opacity: 0.35;
    transform: translateY(0);
  }
  30% {
    opacity: 1;
    transform: translateY(-3px);
  }
}

@keyframes assistant-spin {
  to {
    transform: rotate(360deg);
  }
}
</style>
